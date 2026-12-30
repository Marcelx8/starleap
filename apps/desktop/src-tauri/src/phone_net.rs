//! The network a phone reaches the app through: Tailscale, a private network
//! of the user's own devices.
//!
//! This is the only file that knows about Tailscale. To use another network,
//! give another file the same few things: [`where_am_i`], [`Way`] and
//! [`who`]. What the rest relies on is that the network brings an HTTPS
//! address to the door and proves whose device a request came from.
//!
//! `tailscale serve` runs in the foreground as this app's child, so the
//! address is gone the moment the app closes or the phone page is turned off,
//! and nothing stays set up in Tailscale. It's only ever Serve (the user's own
//! network), never Funnel (the open internet).

use serde::Serialize;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::Duration;

/// Tailscale's own header with the login of whoever sent the request. Serve
/// takes out any that came in and writes its own.
const LOGIN: &str = "tailscale-user-login";
/// Only there when a request came from the open internet.
const FUNNEL: &str = "tailscale-funnel-request";

/// HTTPS ports Serve may use, the plain one first.
const PORTS: [u16; 3] = [443, 8443, 10443];

/// Why the phone can't reach the app, for the user to put right.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Trouble {
    /// missing | signed_out | stopped | tagged | enable | busy | other
    pub kind: &'static str,
    pub text: String,
    /// Where to put it right, only ever a page of Tailscale's own.
    pub link: Option<String>,
}

fn trouble(kind: &'static str, text: impl Into<String>) -> Trouble {
    Trouble {
        kind,
        text: text.into(),
        link: None,
    }
}

/// This computer on the network, and whose it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Place {
    /// Its full name there, like `home.tail1234.ts.net`.
    pub name: String,
    /// The login it belongs to: the only one the door opens for.
    pub login: String,
}

fn program() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        // The installed one first: a `tailscale.exe` in a project folder on
        // the PATH must not take its place.
        let at = std::env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .unwrap_or_else(|| r"C:\Program Files".into())
            .join(r"Tailscale\tailscale.exe");
        if at.is_file() {
            return Some(at);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let at = PathBuf::from("/Applications/Tailscale.app/Contents/MacOS/Tailscale");
        if at.is_file() {
            return Some(at);
        }
    }
    agent_cc::path::which("tailscale").ok()
}

fn command() -> Result<Command, Trouble> {
    let at = program().ok_or_else(|| Trouble {
        link: Some("https://tailscale.com/download".into()),
        ..trouble("missing", "Tailscale isn't installed on this computer.")
    })?;
    let mut c = Command::new(at);
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window.
        c.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    Ok(c)
}

/// Ask Tailscale where this computer is. Takes up to eight seconds.
pub fn where_am_i() -> Result<Place, Trouble> {
    let mut c = command()?;
    let mut child = c
        .args(["status", "--json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| trouble("other", format!("Tailscale didn't start: {e}")))?;
    let mut out = child.stdout.take().expect("piped");
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = out.read_to_string(&mut text);
        let _ = tx.send(text);
    });
    let text = rx.recv_timeout(Duration::from_secs(8));
    let _ = child.kill();
    let _ = child.wait();
    let text = text.map_err(|_| trouble("stopped", "Tailscale isn't answering. Open it once."))?;
    read_status(&text)
}

fn read_status(text: &str) -> Result<Place, Trouble> {
    let v: Value = serde_json::from_str(text)
        .map_err(|_| trouble("stopped", "Tailscale isn't running. Open it once."))?;
    match v["BackendState"].as_str().unwrap_or("") {
        "Running" => {}
        "NeedsLogin" | "NoState" => {
            return Err(trouble(
                "signed_out",
                "Sign in to Tailscale on this computer.",
            ))
        }
        "NeedsMachineAuth" => {
            return Err(trouble(
                "signed_out",
                "Tailscale waits for this computer to be approved in your account.",
            ))
        }
        _ => return Err(trouble("stopped", "Tailscale is switched off. Connect it.")),
    }
    let me = &v["Self"];
    let name = me["DNSName"].as_str().unwrap_or("").trim_end_matches('.');
    if name.is_empty() {
        return Err(Trouble {
            link: Some("https://login.tailscale.com/admin/dns".into()),
            ..trouble(
                "enable",
                "Turn on MagicDNS in your Tailscale account, so this computer has a name.",
            )
        });
    }
    // A tagged computer belongs to nobody, so there'd be no login to check.
    if me["Tags"].as_array().is_some_and(|t| !t.is_empty()) {
        return Err(trouble(
            "tagged",
            "This computer is tagged in Tailscale, so it isn't tied to your login. Take the tag off to use the phone page.",
        ));
    }
    let login = v["User"][me["UserID"].to_string()]["LoginName"]
        .as_str()
        .unwrap_or("");
    if login.is_empty() || !name.contains('.') {
        return Err(trouble(
            "other",
            "Tailscale didn't say whose computer this is.",
        ));
    }
    Ok(Place {
        name: name.to_lowercase(),
        login: login.to_string(),
    })
}

/// The address being brought to the door, or on its way there.
pub struct Way {
    child: Child,
    said: Receiver<String>,
    heard: String,
    place: Place,
    port: u16,
    ready: bool,
}

/// What happened to a [`Way`] since it was last looked at.
#[derive(Debug, PartialEq, Eq)]
pub enum Now {
    Opening,
    /// Tailscale wants something switched on first, and waits for it.
    Needs(Trouble),
    /// The page is at this address; requests carry this `Host`.
    Open {
        address: String,
        host: String,
    },
    /// It ended. `busy`: another program has that port, so try the next.
    Ended {
        busy: bool,
        why: Trouble,
    },
}

impl Way {
    /// Start bringing `https://<place>` to `127.0.0.1:<door>`. `tries` goes up
    /// each time a port was taken.
    pub fn open(place: &Place, door: u16, tries: usize) -> Result<Self, Trouble> {
        let port = *PORTS.get(tries).ok_or_else(|| {
            trouble(
                "busy",
                "Other programs use Tailscale's HTTPS ports already.",
            )
        })?;
        let mut child = command()?
            .args([
                "serve",
                &format!("--https={port}"),
                "--yes",
                &format!("http://127.0.0.1:{door}"),
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| trouble("other", format!("Tailscale didn't start: {e}")))?;
        agent_cc::job::adopt(child.id());
        let (tx, said) = channel();
        let (out, err) = (child.stdout.take(), child.stderr.take());
        let (a, b) = (tx.clone(), tx);
        if let Some(o) = out {
            std::thread::spawn(move || lines(o, a));
        }
        if let Some(e) = err {
            std::thread::spawn(move || lines(e, b));
        }
        Ok(Self {
            child,
            said,
            heard: String::new(),
            place: place.clone(),
            port,
            ready: false,
        })
    }

    /// Look at it for up to `wait`.
    pub fn now(&mut self, wait: Duration) -> Now {
        let gone = match self.said.recv_timeout(wait) {
            Ok(l) => {
                self.hear(&l);
                while let Ok(l) = self.said.try_recv() {
                    self.hear(&l);
                }
                false
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => true,
        };
        if gone || !matches!(self.child.try_wait(), Ok(None)) {
            while let Ok(l) = self.said.try_recv() {
                self.hear(&l);
            }
            return ended(&self.heard);
        }
        self.ready |= self.heard.contains(&self.address());
        if self.ready {
            return Now::Open {
                address: self.address(),
                host: self.host(),
            };
        }
        match wants(&self.heard) {
            Some(t) => Now::Needs(t),
            None => Now::Opening,
        }
    }

    fn hear(&mut self, line: &str) {
        // Enough to know what it says, however long it runs.
        if self.heard.len() < 16_000 {
            self.heard.push_str(line);
            self.heard.push('\n');
        }
    }

    fn host(&self) -> String {
        match self.port {
            443 => self.place.name.clone(),
            p => format!("{}:{p}", self.place.name),
        }
    }

    fn address(&self) -> String {
        format!("https://{}", self.host())
    }
}

impl Drop for Way {
    fn drop(&mut self) {
        agent_cc::job::end(self.child.id());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn lines(from: impl Read, to: std::sync::mpsc::Sender<String>) {
    for l in BufReader::new(from).lines() {
        let Ok(l) = l else { break };
        if to.send(l).is_err() {
            break;
        }
    }
}

/// Serve isn't on in the account yet: Tailscale prints a page to switch it on.
fn wants(heard: &str) -> Option<Trouble> {
    let link = heard
        .split_whitespace()
        .find(|w| w.starts_with("https://login.tailscale.com/"))?;
    Some(Trouble {
        link: Some(link.to_string()),
        ..trouble(
            "enable",
            "Turn on Serve and HTTPS in your Tailscale account. It's a switch you press once.",
        )
    })
}

fn ended(heard: &str) -> Now {
    if let Some(why) = wants(heard) {
        return Now::Ended { busy: false, why };
    }
    let low = heard.to_lowercase();
    let last = heard.lines().rev().find(|l| !l.trim().is_empty());
    Now::Ended {
        busy: low.contains("already"),
        why: trouble(
            "other",
            match last {
                Some(l) => format!(
                    "Tailscale stopped: {}",
                    l.trim().chars().take(200).collect::<String>()
                ),
                None => "Tailscale stopped without saying why.".to_string(),
            },
        ),
    }
}

/// Whose device sent this, by the headers Serve wrote. `None` when it isn't
/// certain: no login, more than one, or a visitor from the open internet.
/// Header names are lower case.
pub fn who(headers: &[(String, String)]) -> Option<&str> {
    if headers.iter().any(|(k, _)| k == FUNNEL) {
        return None;
    }
    let mut logins = headers.iter().filter(|(k, _)| k == LOGIN);
    let one = logins.next()?;
    if logins.next().is_some() || one.1.trim().is_empty() {
        return None;
    }
    Some(one.1.trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn status(state: &str, me: Value) -> String {
        json!({ "BackendState": state, "Self": me, "User": { "42": { "LoginName": "me@example.com" } } })
            .to_string()
    }

    #[test]
    fn it_reads_whose_computer_this_is() {
        let me = json!({ "DNSName": "Home.tail1.ts.net.", "UserID": 42 });
        assert_eq!(
            read_status(&status("Running", me)).unwrap(),
            Place {
                name: "home.tail1.ts.net".into(),
                login: "me@example.com".into()
            }
        );
    }

    #[test]
    fn it_says_what_to_put_right() {
        let me = json!({ "DNSName": "home.tail1.ts.net.", "UserID": 42 });
        let kind = |t: &str| read_status(t).unwrap_err().kind;
        assert_eq!(kind("not json"), "stopped");
        assert_eq!(kind(&status("NeedsLogin", me.clone())), "signed_out");
        assert_eq!(kind(&status("Stopped", me)), "stopped");
        assert_eq!(
            kind(&status("Running", json!({ "DNSName": "", "UserID": 42 }))),
            "enable"
        );
        let tagged = json!({ "DNSName": "d.t.ts.net.", "UserID": 42, "Tags": ["tag:server"] });
        assert_eq!(kind(&status("Running", tagged)), "tagged");
        let nobody = json!({ "DNSName": "d.t.ts.net.", "UserID": 7 });
        assert_eq!(kind(&status("Running", nobody)), "other");
    }

    #[test]
    fn only_tailscales_own_page_is_passed_on() {
        let t = wants("Serve is not enabled on your tailnet.\nTo enable, visit:\n\n  https://login.tailscale.com/f/serve?node=n1\n").unwrap();
        assert_eq!(
            t.link.as_deref(),
            Some("https://login.tailscale.com/f/serve?node=n1")
        );
        assert_eq!(
            wants("visit https://login.tailscale.com.evil.example/f"),
            None
        );
        assert_eq!(
            wants("visit https://evil.example/https://login.tailscale.com/"),
            None
        );
    }

    #[test]
    fn a_taken_port_is_told_apart_from_other_trouble() {
        let busy = |t: &str| matches!(ended(t), Now::Ended { busy: true, .. });
        assert!(busy(
            "error: foreground listener already exists for port 443"
        ));
        assert!(!busy("error: no route"));
    }

    #[test]
    fn a_request_belongs_to_exactly_one_login_or_to_nobody() {
        let h = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        assert_eq!(
            who(&h(&[(LOGIN, "me@example.com")])),
            Some("me@example.com")
        );
        assert_eq!(who(&h(&[])), None);
        assert_eq!(who(&h(&[(LOGIN, " ")])), None);
        assert_eq!(
            who(&h(&[(LOGIN, "me@example.com"), (LOGIN, "you@example.com")])),
            None
        );
        assert_eq!(who(&h(&[(LOGIN, "me@example.com"), (FUNNEL, "?1")])), None);
    }
}
