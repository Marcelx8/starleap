//! What a new Claude chat carries before the first word, and keeping it small.
//!
//! Claude Code puts its own tools, every skill's description, every plugin's
//! start text and every connected server's instructions and tool names in
//! front of a conversation, and each step sends them again. This does two
//! things about it, for the sessions this app starts and nothing else:
//!
//! - It starts them with a settings file of its own (`--settings`), which
//!   shortens the skill descriptions and leaves out the plugins and servers
//!   the user ticked off. The user's ~/.claude isn't touched, and Claude Code
//!   lays the file over their settings, so what they turned off stays off.
//! - After the first reply it asks Claude Code what filled the start, which
//!   costs no request, and shows that by part.

use crate::{carry, teach, Core, CoreState};
use agent_cc::{Backend, Incoming, PluginRef};
use agent_store::{Settings, Task};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

/// How much of a skill's description goes into the list. Every skill keeps
/// its name, and Claude reads the whole skill when it uses one.
const DESCRIPTION: u32 = 160;
/// The plugin with the app's own skills (see `teach`).
const OWN_PLUGIN: &str = "agentrs-studio";
const PLUGIN: &str = "plugin:";
const SERVER: &str = "server:";

/// One thing that fills the start.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// "claude", "app", "plugin", "server", "skills", "agents", "memory",
    /// "hooks" or "rest" (the first message and what can't be told apart).
    pub kind: String,
    /// For plugins and servers.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub tokens: u64,
    /// What `Settings::leave_out` calls it, if it can be left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// How the latest new chat started. `tokens` is what its first step sent, as
/// the API counted it. How that divides is Claude Code's own estimate.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Start {
    pub at: u64,
    pub tokens: u64,
    pub parts: Vec<Part>,
    /// What was left out, at the size it had when it was last loaded.
    #[serde(default)]
    pub out: Vec<Part>,
}

/// What a session goes without. A conversation keeps what it began with, also
/// after a restart and when it carries on in a fresh session. One that begins
/// now takes what the user chose last.
pub fn leaves_out(task: &Task, settings: &Settings) -> Vec<String> {
    let begins = task.session_id.is_none() && task.tell.as_deref() != Some("fresh");
    if begins {
        settings.leave_out.clone()
    } else {
        task.left_out.clone()
    }
}

/// What to add to a session's start. Never a reason for it not to start.
pub fn args(data: &Path, task: &Task, short: bool, leave_out: &[String]) -> Vec<String> {
    let short = short && !lists_skills_itself(&crate::home_dir(), &task.cwd);
    let Some(over) = overlay(short, leave_out) else {
        return Vec::new();
    };
    let Some(path) = write(data, &over) else {
        return Vec::new();
    };
    let path = path.display().to_string();
    let path = match task.backend {
        Backend::Native => Some(path),
        Backend::Wsl { .. } => teach::from_wsl(&path),
    };
    // A file, not JSON on the command line, which Windows' .cmd shims mangle.
    path.map_or_else(Vec::new, |p| vec!["--settings".into(), p])
}

/// The settings laid over the user's own, or nothing to change.
fn overlay(short: bool, leave_out: &[String]) -> Option<Value> {
    let mut v = Map::new();
    if short {
        v.insert("skillListingMaxDescChars".into(), json!(DESCRIPTION));
    }
    let plugins: Map<String, Value> = leave_out
        .iter()
        .filter_map(|k| Some((k.strip_prefix(PLUGIN)?.to_string(), json!(false))))
        .collect();
    if !plugins.is_empty() {
        v.insert("enabledPlugins".into(), plugins.into());
    }
    let servers: Vec<Value> = leave_out
        .iter()
        .filter_map(|k| Some(json!({ "serverName": k.strip_prefix(SERVER)? })))
        .collect();
    if !servers.is_empty() {
        v.insert("deniedMcpServers".into(), servers.into());
    }
    (!v.is_empty()).then_some(Value::Object(v))
}

/// Claude Code calls what the user left out "blocked by enterprise policy",
/// which would only worry them. Anything it names besides that still shows.
pub fn says_left_out(line: &str, leave_out: &[String]) -> bool {
    line.split_once("blocked by enterprise policy: ")
        .is_some_and(|(before, names)| {
            // "MCP servers" for its own, "claude.ai MCP server" for connectors.
            before.trim_start().starts_with("Warning: ")
                && before.contains("MCP server")
                && names.trim().split(", ").all(|n| {
                    leave_out
                        .iter()
                        .any(|k| k.strip_prefix(SERVER) == Some(n.trim()))
                })
        })
}

/// One file for each choice, since chats that began with different ones can
/// start at the same moment. Written only when it isn't there yet.
fn write(data: &Path, over: &Value) -> Option<PathBuf> {
    let text = over.to_string();
    let path = data.join(format!("claude-start-{:016x}.json", crate::fxhash(&text)));
    if std::fs::read(&path).is_ok_and(|now| now == text.as_bytes()) {
        return Some(path);
    }
    agent_store::write_private(&path, text.as_bytes()).ok()?;
    Some(path)
}

/// Did the user, or this project, say how long the list of skills may be?
/// Then that holds.
fn lists_skills_itself(home: &Path, cwd: &Path) -> bool {
    const BUDGET: &str = "SLASH_COMMAND_TOOL_CHAR_BUDGET";
    std::env::var_os(BUDGET).is_some()
        || [
            home.join(".claude/settings.json"),
            cwd.join(".claude/settings.json"),
            cwd.join(".claude/settings.local.json"),
        ]
        .iter()
        .filter_map(|p| serde_json::from_slice::<Value>(&std::fs::read(p).ok()?).ok())
        .any(|s| {
            !s["skillListingMaxDescChars"].is_null()
                || !s["skillListingBudgetFraction"].is_null()
                || !s["env"][BUDGET].is_null()
        })
}

/// Follows one session until it's known what it started with.
#[derive(Default)]
pub struct Watch {
    /// It's a new conversation, and nobody asked yet.
    open: bool,
    /// Characters the app itself adds to the system prompt.
    own: usize,
    tokens: Option<u64>,
    plugins: Vec<PluginRef>,
    servers: Vec<String>,
    /// What the hooks that run at the start had to say.
    hooks: Vec<String>,
    asked: Option<String>,
}

impl Watch {
    pub fn new(fresh: bool, args: &[String]) -> Self {
        let own = args
            .iter()
            .position(|a| a == "--append-system-prompt")
            .and_then(|i| args.get(i + 1))
            .map_or(0, |p| p.chars().count());
        Watch {
            open: fresh,
            own,
            ..Default::default()
        }
    }

    /// Follow a message. `true`: the first turn is over, so ask now.
    pub fn see(&mut self, m: &Incoming) -> bool {
        if !self.open {
            return false;
        }
        match m {
            Incoming::Init {
                plugins, servers, ..
            } => {
                self.plugins.clone_from(plugins);
                self.servers.clone_from(servers);
            }
            Incoming::Other(v)
                if v["subtype"] == "hook_response" && v["hook_event"] == "SessionStart" =>
            {
                self.hooks.extend(hook_text(v));
            }
            Incoming::Assistant {
                message,
                parent_tool_use_id: None,
                error: None,
            } => {
                self.tokens = self.tokens.or_else(|| Some(carry::usage(message)?.0));
            }
            Incoming::Result(_) if self.tokens.is_some() => {
                self.open = false;
                return true;
            }
            _ => {}
        }
        false
    }

    pub fn asked(&mut self, id: String) {
        self.asked = Some(id);
    }

    /// The answer, if this is it. Nothing inside when Claude Code is too old
    /// to know the question, which is no reason to say anything.
    pub fn answer(&mut self, m: &Incoming) -> Option<Option<Start>> {
        let Incoming::ControlResponse {
            request_id,
            ok,
            response,
            ..
        } = m
        else {
            return None;
        };
        self.asked.take_if(|a| a == request_id)?;
        let tokens = self.tokens?;
        let known = *ok && response["categories"].is_array();
        Some(known.then(|| Start {
            at: agent_store::now_ms(),
            tokens,
            parts: self.parts(response, tokens),
            out: Vec::new(),
        }))
    }

    /// Divide the first step over what filled it, from Claude Code's answer to
    /// `get_context_usage` after the first turn.
    fn parts(&self, usage: &Value, total: u64) -> Vec<Part> {
        let Watch {
            plugins,
            hooks,
            own,
            ..
        } = self;
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let n = |v: &Value| v["tokens"].as_u64().unwrap_or(0);
        let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
        let sum = |vs: &[Value]| vs.iter().map(n).sum::<u64>();
        // What was really sent, by kind. The counts beside it only say how each
        // kind divides, and stand in where a kind is missing here.
        let sent = list(&usage["messageBreakdown"]["attachmentsByType"]);
        let sent = |name: &str| {
            sent.iter()
                .filter(|a| a["name"] == name)
                .map(n)
                .sum::<u64>()
        };
        let categories = list(&usage["categories"]);
        let used = |id: &str| {
            categories
                .iter()
                .filter(|c| c["id"] == id)
                .map(n)
                .sum::<u64>()
        };
        let or = |a: u64, b: u64| if a > 0 { a } else { b };

        let mut t = Tally::default();
        t.add("claude", "", None, 0);

        let skills = list(&usage["skills"]["skillFrontmatter"]);
        let agents = list(&usage["agents"]);
        for (items, whole, kind) in [
            (&skills, or(sent("skill_listing"), used("skills")), "skills"),
            (
                &agents,
                or(sent("agent_listing_delta"), used("custom_agents")),
                "agents",
            ),
        ] {
            let all = sum(items);
            for i in items {
                let tokens = share(whole, n(i), all);
                match i["source"].as_str() {
                    Some("plugin") => {
                        let id = text(i, "pluginId");
                        let name = id.split('@').next().unwrap_or_default();
                        t.plugin(name, Some(&id), tokens);
                    }
                    Some("built-in") => t.add("claude", "", None, tokens),
                    _ => t.add(kind, "", None, tokens),
                }
            }
        }

        let said = list(&usage["mcpInstructions"]);
        let whole = or(sent("mcp_instructions_delta"), used("mcp_instructions"));
        let all = sum(&said);
        for s in &said {
            t.server(
                &self.server(&text(s, "serverName")),
                plugins,
                share(whole, n(s), all),
            );
        }
        // Only the tools' names are there at the start, unless tool search is off.
        let tools = list(&usage["mcpTools"]);
        let names = sent("deferred_tools_delta");
        let size = |v: &Value| {
            if names > 0 {
                text(v, "name").len() as u64
            } else {
                n(v)
            }
        };
        let all: u64 = tools.iter().map(size).sum();
        let schemas = if names > 0 { 0 } else { used("mcp_tools") };
        for s in &tools {
            t.server(
                &self.server(&text(s, "serverName")),
                plugins,
                share(names.max(schemas), size(s), all),
            );
        }

        let memory = sum(&list(&usage["memoryFiles"]));
        if memory > 0 {
            t.add("memory", "", None, memory);
        }

        let all: u64 = hooks.iter().map(|h| h.chars().count() as u64).sum();
        // Later hooks are in the count too, so no more than such a text can be.
        let whole = (sent("hook_success") + sent("hook_additional_context")).min(all.div_ceil(3));
        let speakers = speakers(plugins);
        for h in hooks {
            let tokens = share(whole, h.chars().count() as u64, all);
            match speaker(h, &speakers) {
                Some(p) => t.plugin(&p.name, Some(&p.id), tokens),
                None => t.add("hooks", "", None, tokens),
            }
        }

        let prompt = or(
            sent("prompt_snapshot"),
            used("system_prompt") + used("system_tools") + schemas,
        )
        .saturating_sub(schemas);
        let own = (*own as u64).div_ceil(4).min(prompt);
        t.add("app", "", None, own);
        t.add("claude", "", None, prompt - own);

        fit(t.0, total)
    }

    /// A server's name as settings know it. The counts name it the way its tools
    /// do, with every odd character an underscore.
    fn server(&self, name: &str) -> String {
        self.servers
            .iter()
            .find(|s| plain(s) == plain(name))
            .cloned()
            .unwrap_or_else(|| name.into())
    }
}

/// Letters and digits, with one underscore for anything between them.
fn plain(name: &str) -> String {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

/// What a hook added: plain output, or the context in its JSON.
fn hook_text(v: &Value) -> Option<String> {
    let out = v["stdout"].as_str().or(v["output"].as_str())?.trim();
    let said = match serde_json::from_str::<Value>(out) {
        Ok(j) if j.is_object() => j["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap_or("")
            .to_string(),
        _ => out.to_string(),
    };
    (!said.is_empty()).then_some(said)
}

/// Parts under one name each, in the order they were first seen.
#[derive(Default)]
struct Tally(Vec<Part>);

impl Tally {
    fn add(&mut self, kind: &str, name: &str, key: Option<String>, tokens: u64) {
        match self.0.iter_mut().find(|p| p.kind == kind && p.name == name) {
            Some(p) => p.tokens += tokens,
            None => self.0.push(Part {
                kind: kind.into(),
                name: name.into(),
                tokens,
                key,
            }),
        }
    }

    fn plugin(&mut self, name: &str, id: Option<&str>, tokens: u64) {
        if name == OWN_PLUGIN {
            return self.add("app", "", None, tokens);
        }
        self.add("plugin", name, id.map(|i| format!("{PLUGIN}{i}")), tokens);
    }

    fn server(&mut self, name: &str, plugins: &[PluginRef], tokens: u64) {
        if name == crate::mcp::SERVER {
            return self.add("app", "", None, tokens);
        }
        // A server that a plugin brings goes with the plugin.
        if let Some(plugin) = name.strip_prefix(PLUGIN).and_then(|n| n.split(':').next()) {
            let id = plugins
                .iter()
                .find(|p| p.name == plugin)
                .map(|p| p.id.as_str());
            return self.plugin(plugin, id, tokens);
        }
        self.add("server", name, Some(format!("{SERVER}{name}")), tokens);
    }
}

/// `total` divided the way the weights are.
fn share(total: u64, weight: u64, all: u64) -> u64 {
    if all == 0 {
        0
    } else {
        (total as f64 * weight as f64 / all as f64).round() as u64
    }
}

/// Make the parts add up to what the API counted.
fn fit(mut parts: Vec<Part>, total: u64) -> Vec<Part> {
    let sum: u64 = parts.iter().map(|p| p.tokens).sum();
    if sum > total {
        for p in &mut parts {
            p.tokens = share(total, p.tokens, sum);
        }
    } else {
        parts.push(Part {
            kind: "rest".into(),
            tokens: total - sum,
            ..Default::default()
        });
    }
    parts.retain(|p| p.tokens > 0);
    parts.sort_by_key(|p| std::cmp::Reverse(p.tokens));
    parts
}

/// The plugins that have a hook for the start of a session.
fn speakers(plugins: &[PluginRef]) -> Vec<&PluginRef> {
    let read = |p: PathBuf| serde_json::from_slice::<Value>(&std::fs::read(p).ok()?).ok();
    let starts = |v: &Value| !v["hooks"]["SessionStart"].is_null() || !v["SessionStart"].is_null();
    plugins
        .iter()
        .filter(|p| {
            let dir = Path::new(&p.path);
            let manifest = read(dir.join(".claude-plugin/plugin.json")).unwrap_or(Value::Null);
            let named = manifest["hooks"].as_str().and_then(|f| read(dir.join(f)));
            [read(dir.join("hooks/hooks.json")), named, Some(manifest)]
                .iter()
                .flatten()
                .any(starts)
        })
        .collect()
}

/// Claude Code doesn't say whose hook spoke. Of the plugins that have one, a
/// text belongs to the one it names, most often if it names several.
fn speaker<'a>(text: &str, speakers: &[&'a PluginRef]) -> Option<&'a PluginRef> {
    let text = text.to_lowercase();
    speakers
        .iter()
        .map(|p| (text.matches(&p.name.to_lowercase()).count(), *p))
        .filter(|(times, _)| *times > 0)
        .max_by_key(|(times, _)| *times)
        .map(|(_, p)| p)
}

fn file(data: &Path) -> PathBuf {
    data.join("last-start.json")
}

fn load(data: &Path) -> Option<Start> {
    serde_json::from_slice(&std::fs::read(file(data)).ok()?).ok()
}

/// Remember what's left out at the size it had, so it can be put back
/// knowing what it costs.
fn with_left_out(mut now: Start, before: Option<Start>, leave_out: &[String]) -> Start {
    let before = before.unwrap_or_default();
    let known: Vec<Part> = before.parts.into_iter().chain(before.out).collect();
    let is = |p: &Part, k: &String| p.key.as_ref() == Some(k);
    now.out = leave_out
        .iter()
        .filter(|k| !now.parts.iter().any(|p| is(p, k)))
        .filter_map(|k| known.iter().find(|p| is(p, k)).cloned())
        .collect();
    now
}

/// Put it in the session's log, and keep it for Settings.
pub fn keep(app: &AppHandle, core: &Core, id: &str, start: Start) {
    core.record(
        app,
        id,
        json!({ "kind": "start", "tokens": start.tokens, "parts": start.parts }),
    );
    // A chat that began with another choice says nothing about new ones.
    let leave_out = core.settings().leave_out;
    if !core.task(id).is_ok_and(|t| t.left_out == leave_out) {
        return;
    }
    let data = core.store.lock().unwrap().dir().to_path_buf();
    let start = with_left_out(start, load(&data), &leave_out);
    if let Ok(text) = serde_json::to_vec(&start) {
        let _ = agent_store::write_private(&file(&data), &text);
    }
}

/// How the latest new chat started, for choosing what to leave out.
#[tauri::command]
pub fn last_start(core: CoreState<'_>) -> Option<Start> {
    let data = core.store.lock().unwrap().dir().to_path_buf();
    load(&data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(leave_out: &[&str]) -> Settings {
        Settings {
            leave_out: leave_out.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    fn msg(v: Value) -> Incoming {
        agent_cc::protocol::parse_line(&v.to_string()).unwrap()
    }

    fn plugin(dir: &Path, name: &str, speaks: bool) -> Value {
        let path = dir.join(name);
        std::fs::create_dir_all(path.join("hooks")).unwrap();
        let on = if speaks { "SessionStart" } else { "Stop" };
        std::fs::write(
            path.join("hooks/hooks.json"),
            json!({ "hooks": { on: [] } }).to_string(),
        )
        .unwrap();
        json!({ "name": name, "source": format!("{name}@home"), "path": path })
    }

    fn usage() -> Value {
        json!({
            "categories": [{ "id": "system_prompt", "tokens": 2400 }, { "id": "system_tools", "tokens": 13000 }],
            "skills": { "skillFrontmatter": [
                { "name": "slides:make", "source": "plugin", "pluginId": "slides@home", "tokens": 600 },
                { "name": "agentrs-studio:beat", "source": "plugin", "pluginId": "agentrs-studio@inline", "tokens": 200 },
                { "name": "review", "source": "built-in", "tokens": 100 },
                { "name": "mine", "source": "user", "tokens": 100 },
            ]},
            "agents": [{ "source": "plugin", "pluginId": "slides@home", "tokens": 50 }],
            "mcpInstructions": [{ "serverName": "claude_ai_Mail", "tokens": 400 }],
            "mcpTools": [
                { "name": "mcp__claude_ai_Mail__send", "serverName": "claude_ai_Mail", "tokens": 900 },
                { "name": "mcp__plugin_slides_deck__go", "serverName": "plugin_slides_deck", "tokens": 100 },
            ],
            "memoryFiles": [{ "path": "/x/CLAUDE.md", "tokens": 300 }],
            "messageBreakdown": { "attachmentsByType": [
                { "name": "prompt_snapshot", "tokens": 15400 },
                { "name": "skill_listing", "tokens": 1000 },
                { "name": "agent_listing_delta", "tokens": 70 },
                { "name": "mcp_instructions_delta", "tokens": 400 },
                { "name": "deferred_tools_delta", "tokens": 520 },
                { "name": "hook_success", "tokens": 5000 },
            ]},
        })
    }

    /// A whole first turn, up to the answer.
    fn turn(answer: Value, tokens: u64) -> Option<Start> {
        let dir = tempfile::tempdir().unwrap();
        let args = ["--append-system-prompt".to_string(), "x".repeat(400)];
        let mut w = Watch::new(true, &args);
        for (n, m) in [
            json!({ "type": "system", "subtype": "hook_response", "hook_event": "SessionStart", "stdout": "Slides are better with slides. ".repeat(10) }),
            json!({ "type": "system", "subtype": "hook_response", "hook_event": "SessionStart", "stdout": json!({ "hookSpecificOutput": { "additionalContext": "Be kind. ".repeat(10) } }).to_string() }),
            json!({ "type": "system", "subtype": "hook_response", "hook_event": "Stop", "stdout": "Not at the start." }),
            json!({ "type": "system", "subtype": "init", "session_id": "s",
                "plugins": [plugin(dir.path(), "slides", true), plugin(dir.path(), "kind", false)],
                "mcp_servers": [{ "name": "claude.ai Mail" }, { "name": "plugin:slides:deck" }] }),
            json!({ "type": "assistant", "parent_tool_use_id": "sub", "message": { "usage": { "input_tokens": 5 } } }),
            json!({ "type": "assistant", "message": { "usage": { "input_tokens": 3, "cache_creation_input_tokens": tokens - 3 } } }),
            json!({ "type": "assistant", "message": { "usage": { "input_tokens": 99_000 } } }),
        ].into_iter().enumerate() {
            assert!(!w.see(&msg(m)), "message {n} is no reason to ask");
        }
        let done = msg(json!({ "type": "result", "subtype": "success" }));
        assert!(w.see(&done), "the first turn is over");
        assert!(!w.see(&done), "asked once");
        w.asked("rs_2".into());
        let reply = |id: &str| {
            msg(
                json!({ "type": "control_response", "response": { "subtype": "success", "request_id": id, "response": answer } }),
            )
        };
        assert!(w.answer(&reply("rs_1")).is_none(), "someone else's answer");
        let start = w.answer(&reply("rs_2")).expect("its own answer");
        assert!(w.answer(&reply("rs_2")).is_none());
        start
    }

    fn at(s: &Start, kind: &str, name: &str) -> u64 {
        s.parts
            .iter()
            .find(|p| p.kind == kind && p.name == name)
            .map_or(0, |p| p.tokens)
    }

    #[test]
    fn only_what_the_user_left_out_goes_unsaid() {
        let out = ["server:Mail".to_string(), "server:claude.ai Zed".into()];
        let line = |n: &str| format!("Warning: MCP servers blocked by enterprise policy: {n}");
        assert!(says_left_out(&line("Mail"), &out));
        assert!(says_left_out(&line("Mail, claude.ai Zed\n"), &out));
        assert!(!says_left_out(&line("Mail, Bank"), &out));
        let connector = "Warning: claude.ai MCP server blocked by enterprise policy: claude.ai Zed";
        assert!(says_left_out(connector, &out), "as Claude Code words it");
        assert!(!says_left_out(connector, &out[..1]));
        assert!(!says_left_out("Warning: something else", &out));
    }

    #[test]
    fn divides_the_first_step_over_what_filled_it() {
        let s = turn(usage(), 20_000).unwrap();
        assert_eq!(s.tokens, 20_000);
        assert_eq!(s.parts.iter().map(|p| p.tokens).sum::<u64>(), 20_000);
        // Its skill, agent, server's tool and start hook, all under the plugin.
        let deck = 520 * 27 / 52;
        let hook = 300_u64.div_ceil(3);
        assert!(
            at(&s, "plugin", "slides").abs_diff(600 + 70 + deck + hook) <= 5,
            "{s:?}"
        );
        assert!(at(&s, "server", "claude.ai Mail").abs_diff(400 + 520 * 25 / 52) <= 1);
        assert_eq!(at(&s, "app", ""), 200 + 100, "its own skills and prompt");
        assert_eq!(at(&s, "claude", ""), 15_300 + 100);
        assert_eq!(at(&s, "skills", ""), 100);
        assert_eq!(at(&s, "memory", ""), 300);
        assert!(at(&s, "hooks", "") > 0, "a hook nobody owns up to");
        let keys: Vec<_> = s.parts.iter().filter_map(|p| p.key.as_deref()).collect();
        assert_eq!(keys, ["plugin:slides@home", "server:claude.ai Mail"]);
    }

    #[test]
    fn never_claims_more_than_was_sent() {
        let s = turn(usage(), 9_000).unwrap();
        assert!(
            s.parts
                .iter()
                .map(|p| p.tokens)
                .sum::<u64>()
                .abs_diff(9_000)
                < 10
        );
        assert_eq!(at(&s, "rest", ""), 0);
    }

    #[test]
    fn an_older_claude_code_says_nothing() {
        assert_eq!(turn(json!({}), 20_000), None);
    }

    #[test]
    fn a_resumed_conversation_is_not_a_start() {
        let mut w = Watch::new(false, &[]);
        w.see(&msg(
            json!({ "type": "assistant", "message": { "usage": { "input_tokens": 3 } } }),
        ));
        assert!(!w.see(&msg(json!({ "type": "result", "subtype": "success" }))));
    }

    #[test]
    fn lays_over_only_what_was_chosen() {
        assert_eq!(overlay(false, &[]), None);
        assert_eq!(
            overlay(true, &[]),
            Some(json!({ "skillListingMaxDescChars": DESCRIPTION }))
        );
        assert_eq!(
            overlay(
                false,
                &settings(&["plugin:slides@home", "server:claude.ai Mail", "odd"]).leave_out
            ),
            Some(json!({
                "enabledPlugins": { "slides@home": false },
                "deniedMcpServers": [{ "serverName": "claude.ai Mail" }]
            }))
        );
    }

    #[test]
    fn a_conversation_keeps_what_it_began_with() {
        let task = |more: Value| -> Task {
            let mut t = json!({ "id": "a", "name": "A", "cwd": "/tmp", "mode": "chat", "level": "ask", "createdAt": 0, "updatedAt": 0 });
            for (k, v) in more.as_object().unwrap() {
                t[k] = v.clone();
            }
            serde_json::from_value(t).unwrap()
        };
        let now = settings(&["plugin:b"]);
        let out = |more: Value| leaves_out(&task(more), &now);
        assert_eq!(out(json!({})), ["plugin:b"], "a new one");
        assert_eq!(
            out(json!({ "leftOut": ["plugin:a"] })),
            ["plugin:b"],
            "opened before the change, but nothing was said in it"
        );
        assert_eq!(
            out(json!({ "sessionId": "s", "leftOut": ["plugin:a"] })),
            ["plugin:a"],
            "opened again after the change"
        );
        assert!(
            out(json!({ "sessionId": "s" })).is_empty(),
            "one that began with everything"
        );
        assert_eq!(
            out(json!({ "tell": "fresh", "leftOut": ["plugin:a"] })),
            ["plugin:a"],
            "the same conversation, in a fresh session"
        );
        assert_eq!(
            out(json!({ "tell": "notes", "leftOut": ["plugin:a"] })),
            ["plugin:b"],
            "cleared, with only the user's own notes kept"
        );
    }

    #[test]
    fn the_users_own_limit_on_skills_holds() {
        let home = tempfile::tempdir().unwrap();
        let cwd = tempfile::tempdir().unwrap();
        let says = || lists_skills_itself(home.path(), cwd.path());
        assert!(!says());
        for (dir, file) in [(&home, "settings.json"), (&cwd, "settings.local.json")] {
            let dir = dir.path().join(".claude");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(file), r#"{"skillListingMaxDescChars":900}"#).unwrap();
            assert!(says(), "{file}");
            std::fs::write(dir.join(file), r#"{"model":"opus"}"#).unwrap();
            assert!(!says());
        }
    }

    #[test]
    fn writes_one_file_for_each_choice() {
        let dir = tempfile::tempdir().unwrap();
        let over = overlay(true, &[]).unwrap();
        let path = write(dir.path(), &over).unwrap();
        let read = || std::fs::metadata(&path).unwrap().modified().unwrap();
        let first = read();
        std::thread::sleep(std::time::Duration::from_millis(20));
        write(dir.path(), &over).unwrap();
        assert_eq!(read(), first);
        let other = write(dir.path(), &overlay(true, &["plugin:a".into()]).unwrap()).unwrap();
        assert_ne!(other, path, "a chat with another choice has its own");
        assert_eq!(
            serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap(),
            over
        );
    }

    #[test]
    fn remembers_the_size_of_what_was_left_out() {
        let part = |key: &str, tokens| Part {
            kind: "plugin".into(),
            name: key.into(),
            tokens,
            key: Some(key.into()),
        };
        let start = |parts: Vec<Part>| Start {
            parts,
            ..Default::default()
        };
        let out = vec!["plugin:a".to_string(), "plugin:never-seen".into()];
        let one = with_left_out(
            start(vec![]),
            Some(start(vec![part("plugin:a", 900), part("plugin:b", 5)])),
            &out,
        );
        assert_eq!(one.out, [part("plugin:a", 900)]);
        // And still after the next chat, until it's loaded again.
        let two = with_left_out(start(vec![]), Some(one), &out);
        assert_eq!(two.out, [part("plugin:a", 900)]);
        assert!(
            with_left_out(start(vec![part("plugin:a", 700)]), Some(two), &out)
                .out
                .is_empty()
        );
    }
}
