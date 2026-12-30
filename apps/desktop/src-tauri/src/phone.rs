//! The phone page: the main session's chat and what waits for a yes, on the
//! user's own phone. Off by default, and nothing of it runs while it's off.
//!
//! This is a door into a computer, so it's built as one:
//!
//! - It listens on loopback only. [`crate::phone_net`] brings the user's own
//!   private network to it; nothing on the local network or the internet can.
//! - Every request, for the page's files too, has to name the right host, come
//!   from the login this computer belongs to, and not from the open internet
//!   ([`gate`]).
//! - The login alone isn't enough, because a program on this computer could
//!   write that header itself. Anything that reads or does something also
//!   needs a key that one phone got when it was connected with a code shown on
//!   this computer. Only the key's hash is kept.
//! - A page in any browser can't use the door: writes need this page's own
//!   Origin and a JSON body, and no other site can read an answer.
//! - Clicks and typing on this computer can't be allowed from here, whatever
//!   the settings ([`crate::phone_card`]).
//! - Work set going from here asks before every change, unless the user turned
//!   that off on this computer ([`Led`]).
//!
//! The tools server in `mcp.rs` stays as it is: this door is another one, on
//! another port, with none of its tools.

use crate::phone_card::{card, hex, reveal, Ask, Card};
use crate::phone_net::{where_am_i, who, Now, Trouble, Way};
use crate::usage::{self, Kind, Part};
use crate::{chat, mcp, Core};
use agent_store::Task;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Listener, Manager};
use tiny_http::{Header, Method, Request, Response, Server};

/// How long a code to connect a phone works, and how many wrong ones end it.
const CODE_FOR: Duration = Duration::from_secs(5 * 60);
const CODE_TRIES: u32 = 5;
/// A phone that hasn't been used this long is forgotten.
const FORGET_AFTER: u64 = 30 * 24 * 60 * 60 * 1000;
/// How often its last use is written down.
const SEEN_EVERY: u64 = 10 * 60 * 1000;
const MAX_BODY: usize = 64 * 1024;
/// The longest message from a phone.
const MAX_TEXT: usize = 8_000;
/// Requests answered at once. A phone uses two.
const AT_ONCE: usize = 24;
/// How long a request for news waits for some.
const WAIT: Duration = Duration::from_secs(25);

/// Goes to the main session ahead of the first message from the phone.
const AWAY: &str = "[from the phone] The user is away from the computer and reads this on a phone: keep replies short. Your screen tools are off until they're back, and most changes wait for their yes.";
/// What a session hears when it tries the screen meanwhile.
pub const NO_SCREEN: &str = "The user is away from the computer and working from a phone, so screen actions are off until they write in the app on the computer again. Use another way, or tell them what's left for later.";

/// What's kept between runs, in a file only this user can read.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    on: bool,
    /// Ask before every change while the work was set going from the phone.
    strict: bool,
    phones: Vec<Paired>,
    led: Option<Led>,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            on: false,
            strict: true,
            phones: Vec::new(),
            led: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Paired {
    id: String,
    name: String,
    /// The login it was connected under. Another one can't use its key.
    login: String,
    added: u64,
    seen: u64,
    /// When `seen` was last written down.
    #[serde(skip)]
    wrote: u64,
    /// SHA-256 of its key.
    key: String,
}

/// The user is away and leads from the phone: since when, and which sessions
/// have work that began there. It ends when they write in the app here.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Led {
    since: u64,
    tasks: BTreeSet<String>,
}

struct Code {
    code: String,
    until: Instant,
    wrong: u32,
}

/// Where the page is, and who may come in.
#[derive(Debug, Clone, Default)]
struct Door {
    address: Option<String>,
    host: String,
    login: String,
    trouble: Option<Trouble>,
}

/// Wakes requests that wait for news.
#[derive(Default)]
struct Bell {
    n: Mutex<u64>,
    rung: Condvar,
}

impl Bell {
    fn ring(&self) {
        *lock(&self.n) += 1;
        self.rung.notify_all();
    }
    fn now(&self) -> u64 {
        *lock(&self.n)
    }
    /// The number once it isn't `seen` any more, or after `wait`.
    fn after(&self, seen: u64, wait: Duration) -> u64 {
        *self
            .rung
            .wait_timeout_while(lock(&self.n), wait, |n| *n == seen)
            .unwrap_or_else(|e| e.into_inner())
            .0
    }
}

/// What the main session is writing right now.
#[derive(Default)]
struct Writing {
    task: String,
    text: String,
}

pub struct Phone {
    file: PathBuf,
    kept: Mutex<Kept>,
    code: Mutex<Option<Code>>,
    door: Mutex<Door>,
    bell: Bell,
    /// Goes up when something is added to the main session's log.
    log: AtomicU64,
    writing: Mutex<Writing>,
    /// Which time it was turned on. Whatever runs for an earlier one ends.
    turn: AtomicU64,
    busy: AtomicUsize,
    /// Messages that arrived already, so one sent twice counts once.
    came: Mutex<VecDeque<String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Phone {
    pub fn open(dir: &std::path::Path) -> Self {
        let file = dir.join("phone.json");
        // A file that can't be read means off, and no phone gets in.
        let mut kept: Kept = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let now = agent_store::now_ms();
        kept.phones.retain(|p| !forgotten(p, now));
        let bell = Bell::default();
        // So a page from before a restart never takes the numbers for old news.
        *lock(&bell.n) = now;
        Self {
            file,
            kept: Mutex::new(kept),
            code: Mutex::default(),
            door: Mutex::default(),
            bell,
            log: AtomicU64::new(now),
            writing: Mutex::default(),
            turn: AtomicU64::new(0),
            busy: AtomicUsize::new(0),
            came: Mutex::default(),
        }
    }

    fn save(&self, kept: &Kept) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(kept).map_err(|e| e.to_string())?;
        agent_store::write_private(&self.file, &bytes)
            .map_err(|e| format!("Couldn't save the phone settings: {e}"))
    }

    fn running(&self, turn: u64) -> bool {
        self.turn.load(Ordering::SeqCst) == turn
    }

    /// The phone this key belongs to.
    fn knows(&self, key: &str, login: &str) -> Option<String> {
        let hash = hex(&Sha256::digest(key.as_bytes()));
        let now = agent_store::now_ms();
        let mut kept = lock(&self.kept);
        let at = kept
            .phones
            .iter()
            .position(|p| mcp::same(&p.key, &hash) && p.login == login && !forgotten(p, now))?;
        let p = &mut kept.phones[at];
        let id = p.id.clone();
        // Written now and then, not on every request.
        p.seen = now;
        if now.saturating_sub(p.wrote) > SEEN_EVERY {
            p.wrote = now;
            let _ = self.save(&kept);
        }
        Some(id)
    }

    fn new_code(&self) -> Result<String, String> {
        const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).map_err(|e| format!("no random source: {e}"))?;
        let code: String = b
            .iter()
            .map(|b| LETTERS[usize::from(b & 31)] as char)
            .collect();
        *lock(&self.code) = Some(Code {
            code: code.clone(),
            until: Instant::now() + CODE_FOR,
            wrong: 0,
        });
        Ok(code)
    }

    /// Connect a phone that gives the code on screen. Its new key.
    fn pair(&self, given: &str, name: &str, login: &str) -> Result<String, String> {
        const NO: &str = "That code doesn't work. Show a new one on the computer.";
        {
            let mut at = lock(&self.code);
            let c = at.as_mut().ok_or(NO)?;
            if Instant::now() > c.until {
                *at = None;
                return Err(NO.into());
            }
            if !mcp::same(&c.code, &typed(given)) {
                c.wrong += 1;
                if c.wrong >= CODE_TRIES {
                    *at = None;
                    return Err(NO.into());
                }
                return Err("That isn't the code on the computer. Try again.".into());
            }
            // Works once.
            *at = None;
        }
        let key = mcp::new_key()?;
        let now = agent_store::now_ms();
        let mut kept = lock(&self.kept);
        kept.phones.push(Paired {
            id: mcp::new_key()?[..12].to_string(),
            name: clip(reveal(name.trim()).trim(), 40, "Phone"),
            login: login.to_string(),
            added: now,
            seen: now,
            wrote: now,
            key: hex(&Sha256::digest(key.as_bytes())),
        });
        self.save(&kept)?;
        Ok(key)
    }
}

fn forgotten(p: &Paired, now: u64) -> bool {
    now.saturating_sub(p.seen) > FORGET_AFTER
}

/// A code as someone types it: small letters, spaces, a dash, O for 0.
fn typed(code: &str) -> String {
    code.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect()
}

fn clip(text: &str, most: usize, empty: &str) -> String {
    let t: String = text.chars().take(most).collect();
    if t.is_empty() {
        empty.into()
    } else {
        t
    }
}

fn phone(app: &AppHandle) -> Option<Arc<Phone>> {
    app.try_state::<Arc<Phone>>().map(|p| p.inner().clone())
}

// ---------------------------------------------------------------- away or not

/// Was this session's work set going from the phone, with the user still
/// away? The answer is whether every change asks first.
pub fn led(app: &AppHandle, task_id: &str) -> Option<bool> {
    let p = phone(app)?;
    let kept = lock(&p.kept);
    let on = kept.led.as_ref().is_some_and(|l| l.tasks.contains(task_id));
    on.then_some(kept.strict)
}

/// The user is at the computer: they wrote or approved something in the app.
pub fn back(app: &AppHandle) {
    let Some(p) = phone(app) else { return };
    let mut kept = lock(&p.kept);
    if kept.led.take().is_some() {
        let _ = p.save(&kept);
    }
}

/// A session is about to hear something. What the main session passes on while
/// the user leads from the phone began there too, and so did a method run it
/// started since.
pub fn heard(app: &AppHandle, core: &Core, task_id: &str, entry: &Value) {
    let Some(p) = phone(app) else { return };
    let Some(led) = lock(&p.kept).led.clone() else {
        return;
    };
    let from_led = match entry["from"].as_str() {
        Some("main") => true,
        Some("method") => entry["run"]
            .as_str()
            .and_then(|r| crate::methods::get(core, r).ok())
            .is_some_and(|r| {
                r.created >= led.since && r.main.is_some_and(|m| led.tasks.contains(&m))
            }),
        _ => false,
    };
    if from_led && !led.tasks.contains(task_id) {
        let mut kept = lock(&p.kept);
        if let Some(l) = kept.led.as_mut() {
            l.tasks.insert(task_id.to_string());
            let _ = p.save(&kept);
        }
    }
}

// ------------------------------------------------------------------- the door

/// What a request says about itself, header names in lower case.
struct Head<'a> {
    post: bool,
    path: &'a str,
    list: &'a [(String, String)],
}

impl Head<'_> {
    /// A header that must be there exactly once to count.
    fn one(&self, name: &str) -> Option<&str> {
        let mut all = self.list.iter().filter(|(k, _)| k == name);
        let first = all.next()?;
        all.next().is_none().then_some(first.1.as_str())
    }
    fn has(&self, name: &str) -> bool {
        self.list.iter().any(|(k, _)| k == name)
    }
}

/// May this request go any further? Before the key is even looked at.
fn gate(host: &str, login: &str, h: &Head) -> Result<(), u16> {
    if host.is_empty() || login.is_empty() {
        return Err(503);
    }
    // A site that points its own name at this computer arrives under that name.
    if !h.one("host").is_some_and(|x| x.eq_ignore_ascii_case(host)) {
        return Err(421);
    }
    if !who(h.list).is_some_and(|x| x.eq_ignore_ascii_case(login)) {
        return Err(403);
    }
    if h.path.starts_with("/api/") {
        // Only this page may call these. Browsers write both headers
        // themselves; a script on another site can't change them.
        if h.has("sec-fetch-site") && h.one("sec-fetch-site") != Some("same-origin") {
            return Err(403);
        }
        let own = format!("https://{host}");
        if h.has("origin") && h.one("origin") != Some(own.as_str()) {
            return Err(403);
        }
        if h.post {
            if !h.has("origin") {
                return Err(403);
            }
            let json = h
                .one("content-type")
                .is_some_and(|t| t.split(';').next().unwrap_or("").trim() == "application/json");
            if !json {
                return Err(415);
            }
        }
    } else if h.post {
        return Err(405);
    }
    Ok(())
}

/// The page may load its own files and talk to its own address, nothing else.
const RULES: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; font-src 'self'; connect-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

type Reply = Response<std::io::Cursor<Vec<u8>>>;

fn reply(status: u16, kind: &str, body: Vec<u8>, keep: bool) -> Reply {
    let mut r = Response::from_data(body).with_status_code(status);
    for (k, v) in [
        ("Content-Type", kind),
        ("Content-Security-Policy", RULES),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Cross-Origin-Opener-Policy", "same-origin"),
        ("Cross-Origin-Resource-Policy", "same-origin"),
        (
            "Permissions-Policy",
            "camera=(), microphone=(), geolocation=()",
        ),
        (
            "Cache-Control",
            if keep {
                "private, max-age=31536000, immutable"
            } else {
                "no-store"
            },
        ),
    ] {
        if let Ok(h) = Header::from_bytes(k, v) {
            r.add_header(h);
        }
    }
    r
}

fn say(status: u16, body: Value) -> Reply {
    reply(
        status,
        "application/json",
        body.to_string().into_bytes(),
        false,
    )
}

fn no(status: u16, why: &str) -> Reply {
    say(status, json!({ "error": why }))
}

/// One request, from its first header to its answer.
fn answer(app: &AppHandle, p: &Phone, turn: u64, req: &mut Request) -> Reply {
    let list: Vec<(String, String)> = req
        .headers()
        .iter()
        .map(|h| {
            (
                h.field.as_str().as_str().to_ascii_lowercase(),
                h.value.as_str().to_string(),
            )
        })
        .collect();
    let url = req.url().to_string();
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    let post = match req.method() {
        Method::Get => false,
        Method::Post => true,
        _ => return no(405, ""),
    };
    let head = Head {
        post,
        path,
        list: &list,
    };
    let door = lock(&p.door).clone();
    if let Err(status) = gate(&door.host, &door.login, &head) {
        slow();
        return no(status, "");
    }
    if !path.starts_with("/api/") {
        return file(app, path);
    }
    let body = if post {
        match read_body(req) {
            Ok(b) => b,
            Err(status) => return no(status, ""),
        }
    } else {
        Value::Null
    };
    if (post, path) == (true, "/api/pair") {
        return match p.pair(
            body["code"].as_str().unwrap_or(""),
            body["name"].as_str().unwrap_or(""),
            &door.login,
        ) {
            Ok(key) => {
                connected(app);
                say(200, json!({ "key": key }))
            }
            Err(why) => {
                slow();
                no(403, &why)
            }
        };
    }
    let key = head
        .one("authorization")
        .and_then(|a| a.strip_prefix("Bearer "))
        .unwrap_or("");
    let known = || !key.is_empty() && p.knows(key, &door.login).is_some();
    if !known() {
        slow();
        return no(401, "This phone isn't connected any more.");
    }
    let core = app.state::<Arc<Core>>().inner().clone();
    let out = match (post, path) {
        (false, "/api/now") => {
            let num = |k: &str| {
                query
                    .split('&')
                    .find_map(|x| x.strip_prefix(k)?.strip_prefix('=')?.parse::<u64>().ok())
                    .unwrap_or(0)
            };
            let seen = num("v");
            // The page asks from nothing once, when it opens.
            if (seen, num("l")) == (0, 0) {
                usage::count(app, Part::Phone, Kind::Opened);
            }
            let mut v = p.bell.now();
            if v == seen {
                v = p.bell.after(seen, WAIT);
                // A burst (a reply being written) goes out as one.
                std::thread::sleep(Duration::from_millis(180));
                // Turned off while it waited: the phone stays connected.
                if !p.running(turn) {
                    return no(503, "");
                }
                if !known() {
                    return no(401, "This phone isn't connected any more.");
                }
                v = v.max(p.bell.now());
            }
            return say(200, news(app, &core, p, v, num("l")));
        }
        (true, "/api/send") => send(app, &core, p, &body),
        (true, "/api/answer") => decide(app, &core, &body),
        (true, "/api/stop") => stop(app, &core, &body),
        _ => return no(404, ""),
    };
    match out {
        Ok(()) => {
            // A message was counted where it was said.
            if path != "/api/send" {
                usage::used(app, Part::Phone);
            }
            say(200, json!({ "ok": true }))
        }
        Err(why) => no(409, &why),
    }
}

/// Guessing gets slow.
fn slow() {
    std::thread::sleep(Duration::from_millis(300));
}

fn read_body(req: &mut Request) -> Result<Value, u16> {
    use std::io::Read;
    if req.body_length().is_some_and(|n| n > MAX_BODY) {
        return Err(413);
    }
    let mut bytes = Vec::new();
    req.as_reader()
        .take(MAX_BODY as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| 400u16)?;
    if bytes.len() > MAX_BODY {
        return Err(413);
    }
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(v) if v.is_object() => Ok(v),
        _ => Err(400),
    }
}

/// The page itself, from the files built into the app.
fn file(app: &AppHandle, path: &str) -> Reply {
    match path {
        "/icon.png" => {
            return reply(
                200,
                "image/png",
                include_bytes!("../icons/icon.png").to_vec(),
                true,
            )
        }
        "/manifest.webmanifest" => {
            let m = json!({
                "name": crate::APP, "short_name": crate::APP,
                "start_url": "/", "scope": "/", "display": "standalone",
                "background_color": "#15171a", "theme_color": "#15171a",
                "icons": [{ "src": "/icon.png", "sizes": "512x512", "type": "image/png" }]
            });
            return reply(
                200,
                "application/manifest+json",
                m.to_string().into_bytes(),
                false,
            );
        }
        _ => {}
    }
    let Some(name) = page_file(path) else {
        return no(404, "");
    };
    let bytes = app.asset_resolver().get(name.clone()).map(|a| a.bytes);
    // A build that serves its pages from Vite has them on disk only.
    #[cfg(debug_assertions)]
    let bytes = bytes
        .or_else(|| std::fs::read(concat_path(env!("CARGO_MANIFEST_DIR"), "../dist", &name)).ok());
    match bytes {
        Some(b) => {
            let kind = match name.rsplit('.').next() {
                Some("html") => "text/html; charset=utf-8",
                Some("js") => "text/javascript; charset=utf-8",
                Some("css") => "text/css; charset=utf-8",
                Some("woff2") => "font/woff2",
                Some("svg") => "image/svg+xml",
                _ => "application/octet-stream",
            };
            reply(200, kind, b, !name.ends_with(".html"))
        }
        None => no(404, ""),
    }
}

#[cfg(debug_assertions)]
fn concat_path(root: &str, dist: &str, name: &str) -> PathBuf {
    PathBuf::from(root).join(dist).join(name)
}

/// Which built file a path means. Only the phone page's own ones: never one of
/// the app's other pages.
fn page_file(path: &str) -> Option<String> {
    if path == "/" {
        return Some("phone/phone.html".into());
    }
    let name = path.strip_prefix("/a/")?;
    let plain = !name.is_empty()
        && !name.starts_with('.')
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    plain.then(|| format!("phone/a/{name}"))
}

// ---------------------------------------------------------- what the page asks

/// The main session, if there is one a phone can talk to.
fn main_chat(core: &Core) -> Result<Task, String> {
    mcp::main_task(core)
        .filter(|t| t.mode == agent_cc::Mode::Chat)
        .ok_or_else(|| {
            "Open the main session on the computer once, then you can talk to it here.".into()
        })
}

fn send(app: &AppHandle, core: &Arc<Core>, p: &Phone, body: &Value) -> Result<(), String> {
    let text = body["text"].as_str().unwrap_or("").trim();
    if text.is_empty() {
        return Err("Type a message first.".into());
    }
    if text.chars().count() > MAX_TEXT {
        return Err("That's too long to send from the phone.".into());
    }
    let main = main_chat(core)?;
    // The phone sends again when the answer got lost on the way.
    let id = body["id"].as_str().unwrap_or("").to_string();
    if !id.is_empty() && lock(&p.came).contains(&id) {
        return Ok(());
    }
    let first = {
        let mut kept = lock(&p.kept);
        if kept.strict && text.starts_with('/') {
            return Err("Commands that start with / can run things without asking, so they only work on the computer. You can turn that off there, in Settings, Phone.".into());
        }
        let first = kept.led.is_none();
        let led = kept.led.get_or_insert_with(|| Led {
            since: agent_store::now_ms(),
            ..Default::default()
        });
        led.tasks.insert(main.id.clone());
        // Not saved is not safe: after a restart the work would look like it
        // began here.
        p.save(&kept)?;
        first
    };
    let note = (first && !text.starts_with('/')).then_some(AWAY);
    chat::say(
        app,
        core,
        &main.id,
        text,
        &[],
        &[],
        Some(note.unwrap_or("")),
    )?;
    if !id.is_empty() {
        let mut came = lock(&p.came);
        came.push_back(id.chars().take(64).collect());
        while came.len() > 64 {
            came.pop_front();
        }
    }
    Ok(())
}

fn decide(app: &AppHandle, core: &Arc<Core>, body: &Value) -> Result<(), String> {
    let s = |k: &str| body[k].as_str().unwrap_or("");
    let (task, request) = (s("task"), s("request"));
    let yes = body["yes"].as_bool().ok_or("Say yes or no.")?;
    let c = asks(core)
        .into_iter()
        .find(|c| c.task == task && c.request == request)
        .ok_or("That was answered already.")?;
    may(&c, yes, s("digest"), body["sure"] == true)?;
    let why = clip(s("why").trim(), 1_000, "");
    chat::answer(
        app,
        core,
        task,
        request,
        if yes {
            chat::Decision::Allow
        } else {
            chat::Decision::Deny
        },
        (!yes && !why.is_empty()).then_some(why),
        None,
        true,
    )
}

/// The last look before a yes counts. A no always does.
fn may(c: &Card, yes: bool, seen: &str, sure: bool) -> Result<(), String> {
    if !yes {
        return Ok(());
    }
    if let Some(why) = &c.here {
        return Err(why.clone());
    }
    if !mcp::same(&c.digest, seen) {
        return Err("This isn't what your phone showed. Look again.".into());
    }
    if c.sure && !sure {
        return Err("This can't be undone. Say yes a second time.".into());
    }
    Ok(())
}

fn stop(app: &AppHandle, core: &Arc<Core>, body: &Value) -> Result<(), String> {
    let id = match body["task"].as_str() {
        Some(id) => core.task(id).map_err(|_| "That session is gone.")?.id,
        None => main_chat(core)?.id,
    };
    chat::interrupt(app, core, &id)
}

/// Everything that waits for a yes, oldest first.
fn asks(core: &Core) -> Vec<Card> {
    let waiting = chat::waiting(core);
    waiting
        .iter()
        .filter_map(|(id, p)| {
            let t = core.task(id).ok()?;
            Some(card(&Ask {
                task: id,
                session: &t.name,
                folder: &t.cwd,
                request: &p.request.request_id,
                tool: &p.request.tool_name,
                input: &p.request.input,
                risk: p.risk,
            }))
        })
        .collect()
}

/// All the page shows, in one go. The conversation only when it changed.
fn news(app: &AppHandle, core: &Arc<Core>, p: &Phone, v: u64, seen_log: u64) -> Value {
    let log = p.log.load(Ordering::SeqCst);
    let settings = core.settings();
    let live = core.live.lock().unwrap().clone();
    let main = main_chat(core).ok();
    let state = |t: &Task| {
        let l = live.get(&t.id);
        json!({
            "id": t.id,
            "name": reveal(&t.name),
            "state": l.map_or("idle", |l| l.state.as_str()),
            "activity": l.and_then(|l| l.activity.as_deref()).map(reveal),
            "since": l.map_or(0, |l| l.since),
            "error": l.and_then(|l| l.error.as_deref()).map(|e| clip(e, 400, "")),
            "updated": t.updated_at,
        })
    };
    let mut others: Vec<Task> = core
        .store
        .lock()
        .unwrap()
        .tasks()
        .into_iter()
        .filter(|t| {
            let working = live
                .get(&t.id)
                .is_some_and(|l| matches!(l.state.as_str(), "running" | "waiting" | "starting"));
            !t.archived
                && !matches!(t.role.as_deref(), Some("main" | "quick"))
                && (t.parent.is_some() || working)
        })
        .collect();
    others.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
    others.truncate(12);
    let mut out = json!({
        "v": v,
        "l": log,
        "app": { "name": crate::APP, "theme": settings.theme, "palette": settings.palette },
        "main": main.as_ref().map(state),
        "others": others.iter().map(state).collect::<Vec<_>>(),
        "asks": asks(core),
        "here": waits_here(core),
        "strict": lock(&p.kept).strict,
    });
    if let Some(m) = &main {
        let mut w = lock(&p.writing);
        if w.task != m.id {
            *w = Writing {
                task: m.id.clone(),
                ..Default::default()
            };
        }
        let busy = live
            .get(&m.id)
            .is_some_and(|l| matches!(l.state.as_str(), "running" | "waiting"));
        if busy && !w.text.is_empty() {
            out["writing"] = json!(crate::style::clean(&w.text));
        }
    }
    if log != seen_log {
        let events = main
            .and_then(|m| core.store.lock().unwrap().read_events(&m.id, 600).ok())
            .unwrap_or_default();
        out["log"] = json!(told(&events, 80));
    }
    let _ = app;
    out
}

/// What waits for the user but can only be done on the computer.
fn waits_here(core: &Core) -> Vec<String> {
    let mut out = Vec::new();
    if crate::hands::asking() {
        out.push("A step on the screen".to_string());
    }
    for r in core.runs.lock().unwrap().0.values() {
        if r.state == crate::methods::RunState::Waiting {
            out.push(format!("The method run “{}”", reveal(&r.name)));
        }
    }
    out
}

/// The conversation as a phone shows it: what was said, and one line for the
/// work in between.
fn told(events: &[Value], most: usize) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let text = |v: &Value| clip(v.as_str().unwrap_or(""), 20_000, "");
    for e in events {
        if e["parent"].is_string() {
            continue;
        }
        let ts = &e["ts"];
        match e["kind"].as_str().unwrap_or("") {
            "prompt" => out.push(json!({
                "k": "you", "ts": ts, "text": text(&e["text"]),
                "phone": e["via"] == "phone",
                "images": e["images"].as_array().map_or(0, Vec::len),
            })),
            "assistant" => {
                let said = crate::style::clean(&chat::message_text(&e["message"]));
                if !said.is_empty() {
                    out.push(json!({ "k": "it", "ts": ts, "text": clip(&said, 40_000, "") }));
                }
                for b in e["message"]["content"].as_array().into_iter().flatten() {
                    if b["type"] != "tool_use" {
                        continue;
                    }
                    let did = reveal(&chat::describe_tool(
                        b["name"].as_str().unwrap_or(""),
                        &b["input"],
                    ));
                    let did = clip(&did, 160, "");
                    match out.last_mut().filter(|l| l["k"] == "did") {
                        Some(l) => {
                            l["n"] = json!(l["n"].as_u64().unwrap_or(1) + 1);
                            l["text"] = json!(did);
                        }
                        None => out.push(json!({ "k": "did", "ts": ts, "n": 1, "text": did })),
                    }
                }
            }
            "update" => out.push(json!({
                "k": "update", "ts": ts, "name": text(&e["name"]), "text": clip(&inside(&text(&e["text"])), 400, ""),
            })),
            "decision" => {
                let yes = matches!(e["decision"].as_str(), Some("allow" | "always"));
                out.push(json!({
                    "k": "note", "ts": ts,
                    "text": format!(
                        "You {} {}{}",
                        if yes { "allowed" } else { "said no to" },
                        text(&e["toolName"]).trim_start_matches("mcp__").replace("__", ": "),
                        if e["via"] == "phone" { " from the phone" } else { "" },
                    ),
                }));
            }
            "notice" => out.push(json!({ "k": "note", "ts": ts, "text": text(&e["text"]) })),
            _ => {}
        }
    }
    let cut = out.len().saturating_sub(most);
    out.drain(..cut);
    out
}

/// The part of an update that the session itself said.
fn inside(text: &str) -> String {
    let said = text
        .split_once("<session-output>")
        .and_then(|(_, r)| r.rsplit_once("</session-output>"))
        .map_or(text, |(s, _)| s);
    said.trim().trim_start_matches("[agent-rs] ").to_string()
}

// --------------------------------------------------------------- on and off

/// A phone was connected: say so where the user will see it.
fn connected(app: &AppHandle) {
    let core = app.state::<Arc<Core>>().inner().clone();
    let name = phone(app)
        .and_then(|p| lock(&p.kept).phones.last().map(|x| x.name.clone()))
        .unwrap_or_default();
    if let Some(m) = mcp::main_task(&core) {
        core.record(
            app,
            &m.id,
            json!({ "kind": "notice", "text": format!("“{name}” was connected and can chat here. Settings, Phone lists every phone that can.") }),
        );
    }
    changed(app);
}

fn changed(app: &AppHandle) {
    let _ = app.emit("phone-changed", ());
}

/// Open the door again after a start, if it was on.
pub fn resume(app: &AppHandle) {
    if phone(app).is_some_and(|p| lock(&p.kept).on) {
        begin(app);
    }
}

fn begin(app: &AppHandle) {
    let Some(p) = phone(app) else { return };
    let turn = p.turn.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    let started = std::thread::Builder::new()
        .name("agentrs-phone".into())
        .spawn({
            let p = p.clone();
            move || hold(&app, &p, turn)
        });
    if let Err(e) = started {
        eprintln!("the phone page didn't start: {e}");
    }
}

/// The app is closing. What was on stays on for the next start.
pub fn close(app: &AppHandle) {
    if let Some(p) = phone(app) {
        end(&p);
    }
}

/// Shut the door and let go of everything that waits behind it.
fn end(p: &Phone) {
    p.turn.fetch_add(1, Ordering::SeqCst);
    *lock(&p.door) = Door::default();
    *lock(&p.code) = None;
    *lock(&p.writing) = Writing::default();
    p.bell.ring();
}

/// Keep the door open for as long as this turn lasts.
fn hold(app: &AppHandle, p: &Arc<Phone>, turn: u64) {
    let server = match Server::http("127.0.0.1:0") {
        Ok(s) => Arc::new(s),
        Err(e) => {
            return set(app, p, turn, |d| {
                d.trouble = Some(Trouble {
                    kind: "other",
                    text: format!("No free port on this computer: {e}"),
                    link: None,
                })
            })
        }
    };
    let Some(port) = server.server_addr().to_ip().map(|a| a.port()) else {
        return;
    };
    let ears = listen(app, p);
    let serving = {
        let (app, p, server) = (app.clone(), p.clone(), server.clone());
        std::thread::Builder::new()
            .name("agentrs-phone-door".into())
            .spawn(move || serve(&app, &p, &server, turn))
    };
    if serving.is_ok() {
        reach(app, p, port, turn);
    }
    for id in ears {
        app.unlisten(id);
    }
    server.unblock();
}

fn set(app: &AppHandle, p: &Phone, turn: u64, f: impl FnOnce(&mut Door)) {
    {
        let mut d = lock(&p.door);
        if !p.running(turn) {
            return;
        }
        f(&mut d);
    }
    changed(app);
}

/// Bring the network to the door, and again whenever it goes away.
fn reach(app: &AppHandle, p: &Phone, port: u16, turn: u64) {
    let nap = |secs: u64| {
        for _ in 0..secs * 2 {
            if !p.running(turn) {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    };
    let mut tries = 0;
    let mut told: Option<Trouble> = None;
    while p.running(turn) {
        let way = where_am_i().and_then(|at| Ok((Way::open(&at, port, tries)?, at)));
        let (mut way, at) = match way {
            Ok(w) => w,
            Err(t) => {
                if told.as_ref() != Some(&t) {
                    told = Some(t.clone());
                    set(app, p, turn, |d| {
                        *d = Door {
                            trouble: Some(t),
                            ..Default::default()
                        }
                    });
                }
                tries = 0;
                nap(8);
                continue;
            }
        };
        let mut checked = Instant::now();
        let mut shown: Option<Now> = None;
        while p.running(turn) {
            let now = way.now(Duration::from_secs(1));
            if shown.as_ref() != Some(&now) {
                match &now {
                    Now::Opening => {}
                    Now::Needs(t) => set(app, p, turn, |d| {
                        *d = Door {
                            trouble: Some(t.clone()),
                            ..Default::default()
                        }
                    }),
                    Now::Open { address, host } => set(app, p, turn, |d| {
                        *d = Door {
                            address: Some(address.clone()),
                            host: host.clone(),
                            login: at.login.clone(),
                            trouble: None,
                        }
                    }),
                    Now::Ended { .. } => {}
                }
            }
            if let Now::Ended { busy, why } = now {
                if busy {
                    tries += 1;
                    break;
                }
                told = Some(why.clone());
                set(app, p, turn, |d| {
                    *d = Door {
                        trouble: Some(why),
                        ..Default::default()
                    }
                });
                nap(8);
                break;
            }
            // Signed in as someone else, or renamed: the old door must go.
            if checked.elapsed() > Duration::from_secs(60) {
                checked = Instant::now();
                if where_am_i().as_ref() != Ok(&at) {
                    set(app, p, turn, |d| *d = Door::default());
                    break;
                }
            }
            shown = Some(now);
        }
        told = told.filter(|_| lock(&p.door).trouble.is_some());
    }
}

/// Ring for news. These run in whatever thread sent the event, so they touch
/// nothing but the phone's own state.
fn listen(app: &AppHandle, p: &Arc<Phone>) -> Vec<tauri::EventId> {
    let mut out = Vec::new();
    let read = |s: &str| serde_json::from_str::<Value>(s).unwrap_or_default();
    for name in ["task-live", "task-updated", "task-deleted"] {
        let p = p.clone();
        out.push(app.listen_any(name, move |_| p.bell.ring()));
    }
    let q = p.clone();
    out.push(app.listen_any("task-log", move |e| {
        let v = read(e.payload());
        let entry = &v["entry"];
        let mut w = lock(&q.writing);
        if w.task.is_empty() || v["taskId"] == w.task.as_str() {
            // The finished reply takes the place of the one being written.
            if entry["kind"] == "assistant" && !entry["parent"].is_string() {
                w.text.clear();
            }
            q.log.fetch_add(1, Ordering::SeqCst);
        }
        drop(w);
        q.bell.ring();
    }));
    let q = p.clone();
    out.push(app.listen_any("task-delta", move |e| {
        let v = read(e.payload());
        let mut w = lock(&q.writing);
        if v["taskId"] == w.task.as_str() && w.text.len() < 200_000 {
            w.text.push_str(v["text"].as_str().unwrap_or(""));
            drop(w);
            q.bell.ring();
        }
    }));
    let q = p.clone();
    out.push(app.listen_any("task-delta-reset", move |e| {
        let v = read(e.payload());
        let mut w = lock(&q.writing);
        if v["taskId"] == w.task.as_str() {
            w.text.clear();
        }
    }));
    out
}

fn serve(app: &AppHandle, p: &Arc<Phone>, server: &Server, turn: u64) {
    for mut req in server.incoming_requests() {
        if !p.running(turn) {
            break;
        }
        if p.busy.fetch_add(1, Ordering::SeqCst) >= AT_ONCE {
            p.busy.fetch_sub(1, Ordering::SeqCst);
            let _ = req.respond(no(503, ""));
            continue;
        }
        struct Done(Arc<Phone>);
        impl Drop for Done {
            fn drop(&mut self) {
                self.0.busy.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let (app, done) = (app.clone(), Done(p.clone()));
        let _ = std::thread::Builder::new()
            .name("agentrs-phone-call".into())
            .spawn(move || {
                // Sending starts a session, which needs the async runtime.
                let r =
                    tauri::async_runtime::block_on(async { answer(&app, &done.0, turn, &mut req) });
                let _ = req.respond(r);
            });
    }
}

// ------------------------------------------------------------- the settings pane

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    on: bool,
    strict: bool,
    address: Option<String>,
    login: String,
    trouble: Option<Trouble>,
    phones: Vec<Listed>,
}

#[derive(Serialize)]
pub struct Listed {
    id: String,
    name: String,
    added: u64,
    seen: u64,
}

type PhoneState<'a> = tauri::State<'a, Arc<Phone>>;

#[tauri::command]
pub fn phone_status(phone: PhoneState<'_>) -> Status {
    let kept = lock(&phone.kept).clone();
    let d = lock(&phone.door).clone();
    Status {
        on: kept.on,
        strict: kept.strict,
        address: d.address,
        login: d.login,
        trouble: d.trouble,
        phones: kept
            .phones
            .into_iter()
            .map(|p| Listed {
                id: p.id,
                name: p.name,
                added: p.added,
                seen: p.seen,
            })
            .collect(),
    }
}

#[tauri::command]
pub fn phone_turn(app: AppHandle, phone: PhoneState<'_>, on: bool) -> Result<(), String> {
    {
        let mut kept = lock(&phone.kept);
        if kept.on == on {
            return Ok(());
        }
        kept.on = on;
        phone.save(&kept)?;
    }
    if on {
        begin(&app);
    } else {
        end(&phone);
    }
    changed(&app);
    Ok(())
}

/// A code to connect a phone with, as letters and as a picture to scan.
#[derive(Serialize)]
pub struct Shown {
    code: String,
    /// How long it works, in seconds.
    seconds: u64,
    /// The QR code: its width in squares, and an SVG path of the dark ones.
    size: i32,
    path: String,
}

#[tauri::command]
pub fn phone_code(phone: PhoneState<'_>) -> Result<Shown, String> {
    let address = lock(&phone.door)
        .address
        .clone()
        .ok_or("The phone page isn't open yet.")?;
    let code = phone.new_code()?;
    // After the #, so it never leaves the phone as part of an address.
    let (size, path) = qr(&format!("{address}/#pair={code}"))?;
    Ok(Shown {
        code: format!("{}-{}", &code[..4], &code[4..]),
        seconds: CODE_FOR.as_secs(),
        size,
        path,
    })
}

fn qr(text: &str) -> Result<(i32, String), String> {
    let q = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium)
        .map_err(|e| e.to_string())?;
    let mut path = String::new();
    for y in 0..q.size() {
        for x in 0..q.size() {
            if q.get_module(x, y) {
                path.push_str(&format!("M{x},{y}h1v1h-1z"));
            }
        }
    }
    Ok((q.size(), path))
}

/// The dialog closed: the code on it stops working.
#[tauri::command]
pub fn phone_code_done(phone: PhoneState<'_>) {
    *lock(&phone.code) = None;
}

#[tauri::command]
pub fn phone_forget(app: AppHandle, phone: PhoneState<'_>, id: String) -> Result<(), String> {
    {
        let mut kept = lock(&phone.kept);
        kept.phones.retain(|p| p.id != id);
        phone.save(&kept)?;
    }
    // Whatever that phone waits for is answered now, with a no.
    phone.bell.ring();
    changed(&app);
    Ok(())
}

#[tauri::command]
pub fn phone_strict(app: AppHandle, phone: PhoneState<'_>, on: bool) -> Result<(), String> {
    {
        let mut kept = lock(&phone.kept);
        kept.strict = on;
        phone.save(&kept)?;
    }
    changed(&app);
    Ok(())
}

#[cfg(test)]
#[path = "phone_tests.rs"]
mod tests;
