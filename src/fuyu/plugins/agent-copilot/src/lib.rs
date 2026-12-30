mod records;

use std::{future::Future, sync::Arc};

use fuyu_libs_agents::{
    Body, Chat, Desk, Found, Harness, Recorded, config_file,
    hookfile::{Hook, Shape},
    renamed,
};
use fuyu_plugin::{Movable, Texts};
use fuyu_system_data::fs::Fs;
use serde_json::Value;

const NAMES: [(&str, &str); 4] =
    [("sessionId", "session_id"), ("toolName", "tool_name"), ("toolInput", "tool_input"), ("toolArgs", "tool_input")];

const fn status(event: &'static str, seconds: u32) -> Hook {
    Hook { event, matcher: "", channel: "status", seconds }
}

const WANTED: [Hook; 8] = [
    status("SessionStart", 5),
    status("SessionEnd", 5),
    status("UserPromptSubmit", 5),
    status("PostToolUse", 5),
    status("PostToolUseFailure", 5),
    status("PreCompact", 5),
    status("Stop", 10),
    Hook { event: "PermissionRequest", matcher: "", channel: "approval", seconds: 150 },
];

pub const HOOKS: usize = WANTED.len();

const SHAPE: Shape = Shape {
    agent: "copilot",
    channels: &["status", "approval"],
    hooks: &WANTED,
    nested: true,
    flat: true,
    limit: "timeoutSec",
    versioned: true,
};

const OLD_FILE: &str = "fuyu-island.json";

#[derive(Default)]
pub struct CopilotCli;

impl Harness for CopilotCli {
    const AGENT: &'static str = "copilot";
    const CHANNELS: &'static [&'static str] = &["status", "approval"];
    const CONFIG_ENV: &'static str = "COPILOT_HOME";
    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };
    const RECORDS: &'static str = "session-state";

    fn name(_agent: &str) -> &'static str {
        "GitHub Copilot CLI"
    }

    fn body(text: &str) -> Option<Body> {
        let mut object = renamed(text, &NAMES)?;
        let written = object.get("tool_input").and_then(Value::as_str).and_then(|input| serde_json::from_str(input).ok());
        if let Some(input @ Value::Object(_)) = written {
            object.insert("tool_input".to_owned(), input);
        }
        Body::of(object)
    }

    fn path(configured: &str, from_env: &str, home: &str) -> String {
        config_file(configured, from_env, home, ".copilot", "hooks/fuyu-relay.json")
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

pub type Copilot = Desk<CopilotCli>;

fuyu_plugin::export!(Copilot);
