mod records;

use std::{future::Future, sync::Arc};

use fuyu_libs_agents::{
    Body, Chat, Desk, Found, Harness, Recorded, config_file,
    hookfile::{Hook, Shape},
    renamed,
};
use fuyu_plugin::{Movable, Texts};
use fuyu_system_data::fs::Fs;
use serde_json::{Value, json};

const NAMES: [(&str, &str); 5] = [
    ("sessionId", "session_id"),
    ("toolName", "tool_name"),
    ("toolInput", "tool_input"),
    ("notificationType", "notification_type"),
    ("lastAssistantMessage", "last_assistant_message"),
];

const fn hook(event: &'static str, seconds: u32) -> Hook {
    Hook { event, matcher: "", channel: "status", seconds }
}

const WANTED: [Hook; 13] = [
    hook("SessionStart", 5),
    hook("SessionEnd", 5),
    hook("UserPromptSubmit", 5),
    hook("PreToolUse", 5),
    hook("PostToolUse", 5),
    hook("PostToolUseFailure", 5),
    hook("PermissionDenied", 5),
    Hook { event: "Notification", matcher: "permission_prompt", channel: "status", seconds: 5 },
    hook("PreCompact", 5),
    hook("PostCompact", 5),
    hook("Stop", 10),
    hook("StopFailure", 10),
    hook("StopCancelled", 10),
];

pub const HOOKS: usize = WANTED.len();

const SHAPE: Shape =
    Shape { agent: "grok", channels: &["status"], hooks: &WANTED, nested: true, flat: false, limit: "timeout", versioned: false };

const OLD_FILE: &str = "fuyu-island.json";

#[derive(Default)]
pub struct GrokCli;

impl Harness for GrokCli {
    const AGENT: &'static str = "grok";
    const CHANNELS: &'static [&'static str] = &["status"];
    const CONFIG_ENV: &'static str = "GROK_HOME";
    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };
    const APPROVES: bool = false;
    const RECORDS: &'static str = "sessions";

    fn name(_agent: &str) -> &'static str {
        "Grok CLI"
    }

    fn body(text: &str) -> Option<Body> {
        let mut object = renamed(text, &NAMES)?;
        if object.get("hook_event_name").and_then(Value::as_str) == Some("StopCancelled") {
            object.insert("hook_event_name".to_owned(), json!("Interrupt"));
        }
        Body::of(object)
    }

    fn path(configured: &str, from_env: &str, home: &str) -> String {
        config_file(configured, from_env, home, ".grok", "hooks/fuyu-relay.json")
    }

    fn folder(configured: &str, from_env: &str, home: &str) -> String {
        let path = Self::path(configured, from_env, home);
        path.strip_suffix("/hooks/fuyu-relay.json").unwrap_or(&path).to_owned()
    }

    fn chats(fs: Arc<dyn Fs>, folder: String) -> impl Future<Output = Vec<Chat>> + Movable + 'static {
        records::chats(fs, folder)
    }

    fn record(fs: Arc<dyn Fs>, chat: Chat) -> impl Future<Output = Option<Recorded>> + Movable + 'static {
        records::read(fs, chat)
    }

    fn check(context: fuyu_libs_agents::HookContext) -> impl Future<Output = Found> + Movable + 'static {
        let fuyu_libs_agents::HookContext { fs, relay, path, program, .. } = context;
        SHAPE.check_beside(fs, relay, path, OLD_FILE, program)
    }

    fn install(context: fuyu_libs_agents::HookContext) -> impl Future<Output = Result<Vec<String>, String>> + Movable + 'static {
        let fuyu_libs_agents::HookContext { fs, relay, path, program, .. } = context;
        SHAPE.install_beside(fs, relay, path, OLD_FILE, program)
    }

    fn uninstall(context: fuyu_libs_agents::Uninstall) -> impl Future<Output = Result<(), String>> + Movable + 'static {
        let fuyu_libs_agents::Uninstall { fs, path, program, .. } = context;
        SHAPE.uninstall_beside(fs, path, OLD_FILE, program)
    }
}

pub type Grok = Desk<GrokCli>;

fuyu_plugin::export!(Grok);
