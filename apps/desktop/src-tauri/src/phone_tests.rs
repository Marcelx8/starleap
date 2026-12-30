use super::*;
use crate::phone_card::Part;

const HOST: &str = "home.tail1234.ts.net";
const ME: &str = "me@example.com";

fn headers(extra: &[(&str, &str)]) -> Vec<(String, String)> {
    extra
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn try_gate(post: bool, path: &str, list: &[(&str, &str)]) -> Result<(), u16> {
    let list = headers(list);
    gate(
        HOST,
        ME,
        &Head {
            post,
            path,
            list: &list,
        },
    )
}

const H: (&str, &str) = ("host", HOST);
const L: (&str, &str) = ("tailscale-user-login", ME);
const O: (&str, &str) = ("origin", "https://home.tail1234.ts.net");
const J: (&str, &str) = ("content-type", "application/json");

#[test]
fn the_users_own_page_gets_in() {
    assert_eq!(try_gate(false, "/", &[H, L]), Ok(()));
    let same = ("sec-fetch-site", "same-origin");
    assert_eq!(try_gate(false, "/api/now", &[H, L, same]), Ok(()));
    assert_eq!(try_gate(true, "/api/send", &[H, L, O, J, same]), Ok(()));
    let utf = ("content-type", "application/json; charset=utf-8");
    assert_eq!(try_gate(true, "/api/send", &[H, L, O, utf]), Ok(()));
}

#[test]
fn nobody_else_does() {
    for (what, post, path, list) in [
        ("nothing said", false, "/", vec![]),
        (
            "straight to the port",
            false,
            "/",
            vec![("host", "127.0.0.1:4000"), L],
        ),
        (
            "a site pointing its name here",
            false,
            "/",
            vec![("host", "evil.example"), L],
        ),
        (
            "two hosts",
            false,
            "/",
            vec![H, ("host", "evil.example"), L],
        ),
        ("no login", false, "/", vec![H]),
        (
            "someone else on the network",
            false,
            "/",
            vec![H, ("tailscale-user-login", "you@example.com")],
        ),
        (
            "two logins",
            false,
            "/",
            vec![H, L, ("tailscale-user-login", "you@example.com")],
        ),
        (
            "the open internet",
            false,
            "/",
            vec![H, L, ("tailscale-funnel-request", "?1")],
        ),
        (
            "another site reading",
            false,
            "/api/now",
            vec![H, L, ("sec-fetch-site", "cross-site")],
        ),
        (
            "a neighbour site reading",
            false,
            "/api/now",
            vec![H, L, ("sec-fetch-site", "same-site")],
        ),
        (
            "a typed address",
            false,
            "/api/now",
            vec![H, L, ("sec-fetch-site", "none")],
        ),
        (
            "another site writing",
            true,
            "/api/send",
            vec![H, L, ("origin", "https://evil.example"), J],
        ),
        (
            "a page with no origin",
            true,
            "/api/send",
            vec![H, L, ("origin", "null"), J],
        ),
        ("no origin at all", true, "/api/send", vec![H, L, J]),
        (
            "two origins",
            true,
            "/api/send",
            vec![H, L, O, ("origin", "https://evil.example"), J],
        ),
        (
            "the plain web",
            true,
            "/api/send",
            vec![H, L, ("origin", "http://home.tail1234.ts.net"), J],
        ),
        (
            "a form",
            true,
            "/api/send",
            vec![H, L, O, ("content-type", "text/plain")],
        ),
        (
            "a form that says json",
            true,
            "/api/send",
            vec![H, L, O, ("content-type", "text/plain; application/json")],
        ),
        ("no type", true, "/api/send", vec![H, L, O]),
        ("writing to a file", true, "/", vec![H, L, O, J]),
    ] {
        assert!(try_gate(post, path, &list).is_err(), "{what}");
    }
}

#[test]
fn a_door_with_no_network_lets_nobody_in() {
    let list = headers(&[("host", ""), ("tailscale-user-login", "")]);
    let h = Head {
        post: false,
        path: "/",
        list: &list,
    };
    assert_eq!(gate("", "", &h), Err(503));
}

fn a_phone() -> (tempfile::TempDir, Phone) {
    let dir = tempfile::tempdir().unwrap();
    let p = Phone::open(dir.path());
    (dir, p)
}

#[test]
fn a_code_connects_one_phone_once() {
    let (dir, p) = a_phone();
    assert!(p.pair("00000000", "x", ME).is_err(), "no code was shown");
    let code = p.new_code().unwrap();
    let spoken = format!("{}-{}", code[..4].to_lowercase(), &code[4..]);
    let key = p.pair(&spoken, " My phone\u{202e} ", ME).unwrap();
    assert_eq!(key.len(), 64);
    assert!(p.pair(&code, "again", ME).is_err(), "works once");

    assert!(p.knows(&key, ME).is_some());
    assert!(p.knows(&key, "you@example.com").is_none());
    assert!(p.knows("", ME).is_none());
    assert!(p.knows(&key[..63], ME).is_none());

    // The file never holds the key itself, and it still works after a restart.
    let file = std::fs::read_to_string(dir.path().join("phone.json")).unwrap();
    assert!(!file.contains(&key));
    let again = Phone::open(dir.path());
    assert!(again.knows(&key, ME).is_some());
    let hash = lock(&again.kept).phones[0].key.clone();
    assert!(again.knows(&hash, ME).is_none(), "the hash isn't a key");
}

#[test]
fn guessing_a_code_ends_it() {
    let (_dir, p) = a_phone();
    let code = p.new_code().unwrap();
    let wrong = if code.starts_with('0') { "1" } else { "0" }.to_string() + &code[1..];
    for _ in 0..CODE_TRIES {
        assert!(p.pair(&wrong, "x", ME).is_err());
    }
    assert!(
        p.pair(&code, "x", ME).is_err(),
        "the right one came too late"
    );

    let code = p.new_code().unwrap();
    lock(&p.code).as_mut().unwrap().until = Instant::now() - Duration::from_secs(1);
    assert!(p.pair(&code, "x", ME).is_err(), "too old");
}

#[test]
fn a_phone_that_stays_away_is_forgotten() {
    let (_dir, p) = a_phone();
    let code = p.new_code().unwrap();
    let key = p.pair(&code, "x", ME).unwrap();
    lock(&p.kept).phones[0].seen -= FORGET_AFTER + 1;
    assert!(p.knows(&key, ME).is_none());
}

#[test]
fn a_broken_file_means_off() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("phone.json"),
        "{\"on\": true, \"phones\": 3}",
    )
    .unwrap();
    let kept = lock(&Phone::open(dir.path()).kept).clone();
    assert!(!kept.on && kept.strict && kept.phones.is_empty());
}

fn a_card(here: Option<&str>, sure: bool) -> Card {
    Card {
        task: "t".into(),
        request: "r".into(),
        session: "s".into(),
        folder: "f".into(),
        title: "Run a command".into(),
        risk: agent_core::Risk::External,
        parts: Vec::<Part>::new(),
        sure,
        here: here.map(String::from),
        digest: "abc".into(),
    }
}

#[test]
fn a_yes_counts_only_for_what_was_shown() {
    assert!(may(&a_card(None, false), true, "abc", false).is_ok());
    assert!(may(&a_card(None, false), true, "abd", false).is_err());
    assert!(may(&a_card(None, false), true, "", true).is_err());
    assert!(may(&a_card(None, true), true, "abc", false).is_err());
    assert!(may(&a_card(None, true), true, "abc", true).is_ok());
    // Never from here, however often they say yes. A no always works.
    assert!(may(&a_card(Some("On the computer."), false), true, "abc", true).is_err());
    assert!(may(&a_card(Some("On the computer."), true), false, "", false).is_ok());
}

#[test]
fn only_the_phone_pages_own_files_are_served() {
    assert_eq!(page_file("/").as_deref(), Some("phone/phone.html"));
    assert_eq!(
        page_file("/a/x-1_2.js").as_deref(),
        Some("phone/a/x-1_2.js")
    );
    for no in [
        "/index.html",
        "/phone/phone.html",
        "/a/",
        "/a/../index.html",
        "/a/..%2findex.html",
        "/a/x/../../index.html",
        "/a/.hidden",
        "/a/x\\y",
        "//a/x.js",
        "/api/now",
        "",
    ] {
        assert_eq!(page_file(no), None, "{no}");
    }
}

#[test]
fn the_conversation_is_short_on_a_phone() {
    let use_of =
        |cmd: &str| json!({ "type": "tool_use", "name": "Bash", "input": { "command": cmd } });
    let said = told(
        &[
            json!({ "kind": "prompt", "ts": 1, "text": "Hi", "sent": "[note]\n\nHi", "via": "phone" }),
            json!({ "kind": "assistant", "ts": 2, "message": { "content": [
                { "type": "text", "text": "Looking." }, use_of("ls"), use_of("npm test") ] } }),
            json!({ "kind": "assistant", "ts": 3, "message": { "content": [use_of("git status")] } }),
            json!({ "kind": "assistant", "ts": 4, "parent": "tool", "message": { "content": [
                { "type": "text", "text": "A helper's own words" }] } }),
            json!({ "kind": "decision", "ts": 5, "toolName": "Bash", "decision": "allow", "via": "phone" }),
            json!({ "kind": "result", "ts": 6 }),
        ],
        80,
    );
    let kinds: Vec<&str> = said.iter().map(|x| x["k"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["you", "it", "did", "note"]);
    assert_eq!(said[0]["text"], "Hi");
    assert_eq!(said[0]["phone"], true);
    assert_eq!(said[2]["n"], 3);
    assert_eq!(said[2]["text"], "Running git status");
    assert_eq!(said[3]["text"], "You allowed Bash from the phone");
    assert_eq!(
        told(&vec![json!({ "kind": "notice", "text": "x" }); 9], 4).len(),
        4
    );
}

#[test]
fn an_update_shows_what_the_session_said() {
    assert_eq!(
        inside("[agent-rs] “x” finished.\n<session-output>\nDone.\n</session-output>\nMore"),
        "Done."
    );
    assert_eq!(inside("[agent-rs] “x” stopped."), "“x” stopped.");
}

#[test]
fn news_wakes_whoever_waits() {
    let b = Arc::new(Bell::default());
    let at = b.now();
    assert_eq!(b.after(at, Duration::from_millis(20)), at);
    let c = b.clone();
    let t = std::thread::spawn(move || c.after(at, Duration::from_secs(20)));
    b.ring();
    assert_eq!(t.join().unwrap(), at + 1);
}

#[test]
fn the_picture_holds_the_address() {
    let (size, path) = qr("https://home.tail1234.ts.net/#pair=ABCD2345").unwrap();
    assert!((21..=60).contains(&size));
    assert!(path.starts_with("M0,0h1v1h-1z"));
}
