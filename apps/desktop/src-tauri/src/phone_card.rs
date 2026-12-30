//! What a phone shows before it may say yes, and what it may never say yes to.
//!
//! The card holds everything the tool call holds: every field, with hidden
//! characters made visible, and nothing cut short. When that can't be done on
//! a small screen the yes is left to the computer; a no always works. Nothing
//! here opens a file or starts anything, so it can all be tested as it is.

use agent_core::Risk;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};

/// The most text a card shows. Past this a small screen hides more than it says.
const MOST: usize = 12_000;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Part {
    pub label: String,
    pub text: String,
    /// "say" (Claude's words), "text", "code", "old" or "new".
    pub kind: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Card {
    pub task: String,
    pub request: String,
    /// Which session asks, and the folder it works in.
    pub session: String,
    pub folder: String,
    pub title: String,
    pub risk: Risk,
    pub parts: Vec<Part>,
    /// Can't be undone, so the phone asks twice.
    pub sure: bool,
    /// Why this can only be allowed on the computer.
    pub here: Option<String>,
    /// Names exactly this ask. A yes has to repeat it.
    pub digest: String,
}

/// The ask as the phone sees it.
pub struct Ask<'a> {
    pub task: &'a str,
    pub session: &'a str,
    pub folder: &'a Path,
    pub request: &'a str,
    pub tool: &'a str,
    pub input: &'a Value,
    pub risk: Risk,
}

pub fn card(a: &Ask) -> Card {
    let raw = parts(a);
    let long = raw
        .iter()
        .map(|p| p.label.len() + p.text.len())
        .sum::<usize>()
        > MOST;
    let here = computer_only(a.tool, a.input)
        .or_else(|| long.then(|| "It's too long to check on a phone.".to_string()));
    Card {
        task: a.task.into(),
        request: a.request.into(),
        session: reveal(a.session),
        folder: reveal(&a.folder.display().to_string()),
        title: reveal(&title(a.tool)),
        risk: a.risk,
        parts: if long { shortened(raw) } else { raw },
        sure: a.risk == Risk::Irreversible,
        here,
        digest: digest(a),
    }
}

/// SHA-256 over all that decides what a yes would do.
pub fn digest(a: &Ask) -> String {
    let all = json!([
        a.task,
        a.request,
        a.tool,
        a.input,
        a.folder.display().to_string()
    ]);
    hex(&Sha256::digest(all.to_string().as_bytes()))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn title(tool: &str) -> String {
    match tool {
        "Bash" | "PowerShell" => "Run a command".into(),
        "Edit" | "MultiEdit" => "Change a file".into(),
        "Write" => "Write a file".into(),
        "NotebookEdit" => "Change a notebook".into(),
        "KillShell" | "KillBash" => "Stop a running command".into(),
        "Skill" => "Use a skill".into(),
        _ => match tool.strip_prefix("mcp__").and_then(|t| t.split_once("__")) {
            Some(("agentrs", name)) => format!("Use {}: {}", crate::APP, name.replace('_', " ")),
            Some((server, name)) => format!("Use {server}: {}", name.replace('_', " ")),
            None => format!("Use {tool}"),
        },
    }
}

/// Every field of the call, the ones that matter most first.
fn parts(a: &Ask) -> Vec<Part> {
    let mut out = Vec::new();
    let mut left = match a.input {
        Value::Object(m) => m.clone(),
        Value::Null => Default::default(),
        other => [("input".to_string(), other.clone())].into_iter().collect(),
    };
    let mut put = |label: &str, kind: &'static str, v: &Value| {
        let text = match v {
            Value::String(s) => s.clone(),
            v => serde_json::to_string_pretty(v).unwrap_or_default(),
        };
        out.push(Part {
            label: reveal(label),
            text: reveal(&text),
            kind,
        });
    };
    for k in ["file_path", "notebook_path"] {
        if let Some(v) = left.remove(k) {
            let away = v.as_str().is_some_and(|p| outside(a.folder, p));
            let label = if away {
                "File, outside this session's folder"
            } else {
                "File"
            };
            put(label, "code", &v);
        }
    }
    if let Some(v) = left.remove("command") {
        put("Command", "code", &v);
    }
    if let Some(v) = left.remove("description") {
        // Claude's own words about its own call: shown, never as a fact.
        put("Claude says", "say", &v);
    }
    for (k, label, kind) in [
        ("old_string", "Takes out", "old"),
        ("new_string", "Puts in", "new"),
        ("content", "The whole file", "new"),
        ("new_source", "Puts in", "new"),
    ] {
        if let Some(v) = left.remove(k) {
            put(label, kind, &v);
        }
    }
    if a.tool == "MultiEdit" {
        if let Some(Value::Array(edits)) = left.remove("edits") {
            for (i, e) in edits.iter().enumerate() {
                let mut e = e.clone();
                for (k, label, kind) in [
                    ("old_string", "takes out", "old"),
                    ("new_string", "puts in", "new"),
                ] {
                    if let Some(v) = e.as_object_mut().and_then(|o| o.remove(k)) {
                        put(&format!("Change {} {label}", i + 1), kind, &v);
                    }
                }
                if e.as_object().is_none_or(|o| !o.is_empty()) {
                    put(&format!("Change {} also", i + 1), "code", &e);
                }
            }
        }
    }
    for (k, v) in &left {
        put(&k.replace('_', " "), "text", v);
    }
    out
}

/// For a card too long to allow here: the start of each part, and how much
/// more there is. It says so, and the phone offers no yes on it.
fn shortened(parts: Vec<Part>) -> Vec<Part> {
    let mut left = MOST / 2;
    let mut out = Vec::new();
    for mut p in parts.into_iter().take(40) {
        let all = p.text.chars().count();
        let take = left.min(1_500);
        if all > take {
            p.text = p.text.chars().take(take).collect();
            p.text
                .push_str(&format!("\n⟨{} more characters⟩", all - take));
        }
        left = left.saturating_sub(take.min(all));
        p.label = p.label.chars().take(80).collect();
        out.push(p);
    }
    out
}

/// Would writing here land outside the session's folder? By its words alone:
/// it doesn't follow links on disk.
fn outside(folder: &Path, path: &str) -> bool {
    let tidy = |p: &Path| {
        let mut out = PathBuf::new();
        for c in p.components() {
            match c {
                Component::ParentDir => {
                    out.pop();
                }
                Component::CurDir => {}
                c => out.push(c),
            }
        }
        out.to_string_lossy().replace('\\', "/").to_lowercase()
    };
    let (home, there) = (tidy(folder), tidy(&folder.join(path)));
    !(there == home || there.starts_with(&format!("{}/", home.trim_end_matches('/'))))
}

/// Ways a command or a script moves the mouse or types on this computer.
const HANDS: &[&str] = &[
    "sendkeys",
    "sendinput",
    "sendwait",
    "setcursorpos",
    "mouse_event",
    "keybd_event",
    "cursor]::position",
    "postmessage",
    "invokepattern",
    "nircmd",
    "autohotkey",
    ".ahk",
    "autoit",
    "pyautogui",
    "pydirectinput",
    "pynput",
    "pywinauto",
    "robotjs",
    "nut-js",
    "xdotool",
    "ydotool",
    "cliclick",
    "keystroke",
];

/// Ways to hide what a command does from the one reading it.
const SCRAMBLED: &[&str] = &[
    "-encodedcommand",
    " -enc ",
    " -ec ",
    " -e j",
    "frombase64string",
    "base64 -d",
    "base64 --decode",
    "certutil -decode",
    "certutil.exe -decode",
];

/// Words in another program's tool names that mean clicking or typing.
const HAND_WORDS: &[&str] = &[
    "click",
    "dblclick",
    "type",
    "press",
    "key",
    "keys",
    "keyboard",
    "keystroke",
    "mouse",
    "cursor",
    "drag",
    "drop",
    "tap",
    "touch",
    "hover",
    "fill",
    "computer",
    "scroll",
    "swipe",
    "act",
];

/// Clicks and typing on the computer, in any way this can recognise.
pub fn drives_input(tool: &str, input: &Value) -> bool {
    if tool == "mcp__agentrs__act_on_screen" {
        return true;
    }
    if tool.starts_with("mcp__") && !tool.starts_with("mcp__agentrs__") {
        let name = tool.rsplit("__").next().unwrap_or(tool);
        if words(name).iter().any(|w| HAND_WORDS.contains(&w.as_str())) {
            return true;
        }
    }
    holds(input, HANDS)
}

/// Why only the computer may allow this one, if so.
fn computer_only(tool: &str, input: &Value) -> Option<String> {
    if drives_input(tool, input) {
        return Some(
            "It clicks or types on the computer, so only the computer can allow it.".into(),
        );
    }
    if holds(input, SCRAMBLED) {
        return Some("Part of it is scrambled, so a phone can't show what it does.".into());
    }
    if tool == "AskUserQuestion" {
        return Some("It's a question with choices, which the computer shows.".into());
    }
    None
}

/// Does any text in there hold one of these, whatever the case?
fn holds(v: &Value, marks: &[&str]) -> bool {
    match v {
        Value::String(s) => {
            // PowerShell drops backticks and cmd drops carets, so `Send``Keys`
            // still runs.
            let s: String = s
                .to_lowercase()
                .chars()
                .filter(|c| !matches!(c, '`' | '^'))
                .collect();
            marks.iter().any(|m| s.contains(m))
        }
        Value::Array(a) => a.iter().any(|v| holds(v, marks)),
        Value::Object(o) => o.values().any(|v| holds(v, marks)),
        _ => false,
    }
}

/// `browser_dragTo` is browser, drag, to.
fn words(name: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut low = false;
    for c in name.chars() {
        if !c.is_alphanumeric() || (c.is_uppercase() && low) {
            out.push(String::new());
        }
        if c.is_alphanumeric() {
            out.last_mut().unwrap().extend(c.to_lowercase());
        }
        low = c.is_lowercase() || c.is_numeric();
    }
    out.retain(|w| !w.is_empty());
    out
}

/// Must this wait for a yes while the work was set going from the phone,
/// whatever the trust level says? `strict` is "Ask before every change".
pub fn must_ask(tool: &str, input: &Value, risk: Risk, strict: bool) -> bool {
    if drives_input(tool, input) {
        return true;
    }
    if !strict {
        return false;
    }
    match tool {
        // Passing work on changes nothing by itself: the session it goes to
        // asks for each change it makes.
        "mcp__agentrs__start_session" | "mcp__agentrs__send_to_session" => false,
        // Only shows what's there.
        "mcp__agentrs__comfy_status"
        | "mcp__agentrs__local_model_status"
        | "mcp__agentrs__search_sessions"
        | "mcp__agentrs__show_file" => false,
        // A skill can bring commands it's allowed to run by itself.
        "Skill" => true,
        // A read with another command inside it isn't only a read.
        "Bash" | "PowerShell" => {
            let cmd = input["command"].as_str().unwrap_or("");
            risk != Risk::Read || cmd.contains(['`', '(', '{'])
        }
        _ => risk != Risk::Read,
    }
}

/// Text with nothing hidden in it: characters that don't show, or that turn
/// the writing around, are spelled out, and a long blank stretch is counted
/// instead of pushing the rest out of sight.
pub fn reveal(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut lines, mut spaces) = (0usize, 0usize);
    for c in text.chars() {
        if c == '\n' {
            // Spaces at the end of a line don't matter unless there are many.
            flush_spaces(&mut out, &mut spaces);
            lines += 1;
            continue;
        }
        if c == '\r' {
            continue;
        }
        if c == ' ' || c == '\t' {
            if lines > 0 {
                flush_lines(&mut out, &mut lines);
            }
            spaces += if c == '\t' { 4 } else { 1 };
            continue;
        }
        flush_lines(&mut out, &mut lines);
        flush_spaces(&mut out, &mut spaces);
        if unseen(c) {
            out.push_str(&format!("⟨U+{:04X}⟩", c as u32));
        } else {
            out.push(c);
        }
    }
    flush_lines(&mut out, &mut lines);
    flush_spaces(&mut out, &mut spaces);
    out
}

fn flush_lines(out: &mut String, n: &mut usize) {
    if *n > 4 {
        out.push_str(&format!("\n⟨{} empty lines⟩\n", *n - 1));
    } else {
        out.extend(std::iter::repeat_n('\n', *n));
    }
    *n = 0;
}

fn flush_spaces(out: &mut String, n: &mut usize) {
    if *n > 60 {
        out.push_str(&format!(" ⟨{n} spaces⟩ "));
    } else {
        out.extend(std::iter::repeat_n(' ', *n));
    }
    *n = 0;
}

fn unseen(c: char) -> bool {
    c.is_control()
        || matches!(c as u32,
            0xAD | 0x34F | 0x61C | 0x115F | 0x1160 | 0x17B4 | 0x17B5 | 0x180B..=0x180F
            | 0x2000..=0x200F | 0x2028..=0x202F | 0x205F..=0x206F
            | 0xA0 | 0x1680 | 0x2800 | 0x3000 | 0x3164
            | 0xFE00..=0xFE0E | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFFB
            | 0x1D173..=0x1D17A | 0xE0000..=0xE0FFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask<'a>(tool: &'a str, input: &'a Value, risk: Risk) -> Ask<'a> {
        Ask {
            task: "t1",
            session: "Shop",
            folder: Path::new("/work/shop"),
            request: "r1",
            tool,
            input,
            risk,
        }
    }

    #[test]
    fn a_card_shows_every_field_there_is() {
        let input = json!({
            "command": "npm test", "description": "Runs the tests",
            "run_in_background": true, "dangerouslyDisableSandbox": true
        });
        let c = card(&ask("Bash", &input, Risk::Reversible));
        assert_eq!(c.title, "Run a command");
        assert_eq!(c.parts[0].text, "npm test");
        assert_eq!(c.parts[1].label, "Claude says");
        let all = serde_json::to_string(&c.parts).unwrap();
        assert!(all.contains("run in background"));
        assert!(all.contains("dangerouslyDisableSandbox"));
        assert_eq!(c.here, None);
        assert!(!c.sure);
    }

    #[test]
    fn every_edit_of_several_is_shown() {
        let input = json!({ "file_path": "/work/shop/a.ts", "edits": [
            { "old_string": "one", "new_string": "two" },
            { "old_string": "three", "new_string": "four", "replace_all": true }
        ]});
        let all = serde_json::to_string(&card(&ask("MultiEdit", &input, Risk::Reversible)).parts)
            .unwrap();
        for w in ["one", "two", "three", "four", "replace_all", "a.ts"] {
            assert!(all.contains(w), "{w}");
        }
    }

    #[test]
    fn a_file_outside_the_folder_is_named_as_one() {
        for (path, away) in [
            ("/work/shop/src/a.ts", false),
            ("src/a.ts", false),
            ("/work/shop/../../etc/passwd", true),
            ("/work/shopping/a.ts", true),
            ("../a.ts", true),
        ] {
            assert_eq!(outside(Path::new("/work/shop"), path), away, "{path}");
        }
        let input = json!({ "file_path": "/home/me/.bashrc", "content": "x" });
        let c = card(&ask("Write", &input, Risk::Reversible));
        assert!(c.parts[0].label.contains("outside"));
    }

    #[test]
    fn hidden_characters_and_blank_stretches_are_spelled_out() {
        assert_eq!(reveal("a\u{202E}b"), "a⟨U+202E⟩b");
        assert_eq!(reveal("a\u{200B}b\u{7}"), "a⟨U+200B⟩b⟨U+0007⟩");
        assert_eq!(reveal("x\u{E0041}"), "x⟨U+E0041⟩");
        assert_eq!(reveal("a\r\n\tb  c"), "a\n    b  c");
        let far = format!("ls{}\nrm x", "\n".repeat(200));
        assert_eq!(reveal(&far), "ls\n⟨200 empty lines⟩\nrm x");
        let wide = format!("ls{};rm x", " ".repeat(500));
        assert_eq!(reveal(&wide), "ls ⟨500 spaces⟩ ;rm x");
        // Words people really write stay as they are.
        assert_eq!(reveal("café 日本 ✓ 👍"), "café 日本 ✓ 👍");
    }

    #[test]
    fn clicks_and_typing_are_only_ever_allowed_on_the_computer() {
        let none = json!({});
        for tool in [
            "mcp__agentrs__act_on_screen",
            "mcp__playwright__browser_click",
            "mcp__pc__leftClick",
            "mcp__computer__computer",
            "mcp__x__pressKey",
            "mcp__x__fill_form",
        ] {
            assert!(drives_input(tool, &none), "{tool}");
            assert!(card(&ask(tool, &none, Risk::External)).here.is_some());
        }
        for cmd in [
            "powershell -c \"[System.Windows.Forms.SendKeys]::SendWait('y')\"",
            "powershell -c \"$s.Send`Keys('y')\"",
            "xdotool key Return",
            "python -c 'import PyAutoGUI'",
            "AutoHotkey.exe go.ahk",
        ] {
            assert!(drives_input("Bash", &json!({ "command": cmd })), "{cmd}");
        }
        // A script that does it, written to a file first.
        let script = json!({ "file_path": "a.ps1", "content": "[W]::SetCursorPos(10, 10)" });
        assert!(card(&ask("Write", &script, Risk::Reversible))
            .here
            .is_some());
        for (tool, input) in [
            ("Bash", json!({ "command": "npm test" })),
            (
                "mcp__github__create_issue",
                json!({ "title": "Fix the click" }),
            ),
            ("mcp__agentrs__run_method", none.clone()),
        ] {
            assert!(!drives_input(tool, &input), "{tool}");
        }
    }

    #[test]
    fn scrambled_long_and_question_cards_wait_for_the_computer() {
        let enc = json!({ "command": "powershell -EncodedCommand SQBFAFgA" });
        assert!(card(&ask("Bash", &enc, Risk::Reversible)).here.is_some());
        let pipe = json!({ "command": "echo cm0= | base64 -d | sh" });
        assert!(card(&ask("Bash", &pipe, Risk::Reversible)).here.is_some());
        let q = json!({ "questions": [] });
        assert!(card(&ask("AskUserQuestion", &q, Risk::External))
            .here
            .is_some());
        let long = json!({ "file_path": "a", "content": format!("{}rm x", "line\n".repeat(9000)) });
        let c = card(&ask("Write", &long, Risk::Reversible));
        assert!(c.here.unwrap().contains("too long"));
        assert!(c.parts.iter().any(|p| p.text.contains("more characters")));
        assert!(serde_json::to_string(&c.parts).unwrap().len() < MOST);
    }

    #[test]
    fn the_digest_changes_with_anything_a_yes_would_change() {
        let a = json!({ "command": "ls" });
        let b = json!({ "command": "ls -a" });
        let one = ask("Bash", &a, Risk::Read);
        let d = digest(&one);
        assert_eq!(d, digest(&ask("Bash", &a, Risk::Read)));
        assert_ne!(d, digest(&ask("Bash", &b, Risk::Read)));
        assert_ne!(d, digest(&ask("PowerShell", &a, Risk::Read)));
        assert_ne!(
            d,
            digest(&Ask {
                request: "r2",
                ..ask("Bash", &a, Risk::Read)
            })
        );
        assert_ne!(
            d,
            digest(&Ask {
                task: "t2",
                ..ask("Bash", &a, Risk::Read)
            })
        );
        assert_ne!(
            d,
            digest(&Ask {
                folder: Path::new("/"),
                ..ask("Bash", &a, Risk::Read)
            })
        );
    }

    #[test]
    fn work_from_the_phone_asks_before_each_change() {
        let sh = |c: &str| json!({ "command": c });
        let must = |tool: &str, input: &Value| {
            must_ask(tool, input, agent_core::tools::tool_risk(tool, input), true)
        };
        for (tool, input) in [
            ("Edit", json!({})),
            ("Bash", sh("npm test")),
            ("Bash", sh("git push")),
            ("Bash", sh("echo $(node x.js)")),
            ("Bash", sh("echo `node x.js`")),
            ("mcp__github__create_issue", json!({})),
            ("mcp__agentrs__run_method", json!({})),
            ("mcp__agentrs__look_at_screen", json!({})),
            ("Skill", json!({ "skill": "deploy" })),
        ] {
            assert!(must(tool, &input), "{tool} {input}");
        }
        for (tool, input) in [
            ("Read", json!({})),
            ("Bash", sh("git status")),
            ("mcp__agentrs__list_sessions", json!({})),
            ("mcp__agentrs__start_session", json!({})),
        ] {
            assert!(!must(tool, &input), "{tool} {input}");
        }
        // With the setting off the trust level decides, but never for hands.
        assert!(!must_ask("Edit", &json!({}), Risk::Reversible, false));
        assert!(must_ask(
            "mcp__agentrs__act_on_screen",
            &json!({}),
            Risk::Reversible,
            false
        ));
    }
}
