mod guard;
pub mod records;

use std::{future::Future, sync::Arc};

use fuyu_libs_agents::{
    Body, Chat, Desk, Found, Harness, Recorded, config_file,
    hookfile::{Hook, Shape},
    read, renamed,
};
use fuyu_plugin::{Movable, Texts};
use fuyu_system_data::fs::Fs;
use serde_json::{Map, Value};

const NAMES: [(&str, &str); 1] = [("conversation_id", "session_id")];
const DEEP_LINK: &str = "cursor://anysphere.cursor-deeplink/agent?id=";
const LONGEST_ID: usize = 128;
const LOST: &str = "移除会把你自己的钩子一起删掉，没有改文件 / removing would take a hook of yours too, so nothing was written";

const fn status(event: &'static str) -> Hook {
    Hook { event, matcher: "", channel: "status", seconds: 10 }
}

const WANTED: [Hook; 4] = [status("sessionStart"), status("beforeSubmitPrompt"), status("stop"), status("sessionEnd")];

pub const HOOKS: usize = WANTED.len();

const SHAPE: Shape = Shape {
    agent: "cursor",
    channels: &["status"],
    hooks: &WANTED,
    nested: true,
    flat: true,
    limit: "timeout",
    versioned: true,
};

fn drive_path(path: &str) -> &str {
    match path.as_bytes() {
        [b'/', letter, b':', ..] if letter.is_ascii_alphabetic() => &path[1..],
        _ => path,
    }
}

fn translated(mut object: Map<String, Value>) -> Option<Map<String, Value>> {
    let event = match object.get("hook_event_name").and_then(Value::as_str)? {
        "sessionStart" | "beforeSubmitPrompt" => "UserPromptSubmit",
        "stop" => match object.get("status").and_then(Value::as_str) {
            Some("error") => "StopFailure",
            Some("aborted") => "Interrupt",
            _ => "Stop",
        },
        "sessionEnd" => "SessionEnd",
        _ => return None,
    };
    object.insert("hook_event_name".to_owned(), Value::from(event));
    let root = object.get("workspace_roots").and_then(|roots| roots.get(0)).and_then(Value::as_str);
    if let Some(root) = root.map(|root| drive_path(root).to_owned()) {
        object.entry("cwd").or_insert(Value::from(root));
    }
    if let Some(prompt) = object.get("prompt").and_then(Value::as_str).map(|prompt| records::asked(prompt).to_owned()) {
        object.insert("prompt".to_owned(), Value::from(prompt));
    }
    Some(object)
}

#[derive(Default)]
pub struct CursorAgent;

impl Harness for CursorAgent {
    const AGENT: &'static str = "cursor";
    const CHANNELS: &'static [&'static str] = &["status"];
    const CONFIG_ENV: &'static str = "";
    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };
    const LINKS: bool = true;
    const APPROVES: bool = false;
    const RECORDS: &'static str = "projects";

    fn name(_agent: &str) -> &'static str {
        "Cursor"
    }

    fn body(text: &str) -> Option<Body> {
        Body::of(translated(renamed(text, &NAMES)?)?)
    }

    fn path(configured: &str, from_env: &str, home: &str) -> String {
        config_file(configured, from_env, home, ".cursor", "hooks.json")
    }

    fn folder(configured: &str, from_env: &str, home: &str) -> String {
        let path = Self::path(configured, from_env, home);
        path.strip_suffix("/hooks.json").unwrap_or(&path).to_owned()
    }

    fn chats(fs: Arc<dyn Fs>, folder: String) -> impl Future<Output = Vec<Chat>> + Movable + 'static {
        records::chats(fs, folder)
    }

    fn record(fs: Arc<dyn Fs>, chat: Chat) -> impl Future<Output = Option<Recorded>> + Movable + 'static {
        records::read(fs, chat)
    }

    fn link(_fs: Arc<dyn Fs>, session: String, _since_ms: u64) -> impl Future<Output = String> + Movable + 'static {
        let plain = !session.is_empty()
            && session.len() <= LONGEST_ID
            && session.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
        std::future::ready(if plain { format!("{DEEP_LINK}{session}") } else { String::new() })
    }

    fn check(context: fuyu_libs_agents::HookContext) -> impl Future<Output = Found> + Movable + 'static {
        let fuyu_libs_agents::HookContext { fs, relay, path, program, .. } = context;
        SHAPE.check(fs, relay, path, program)
    }

    fn install(context: fuyu_libs_agents::HookContext) -> impl Future<Output = Result<Vec<String>, String>> + Movable + 'static {
        let fuyu_libs_agents::HookContext { fs, relay, path, program, .. } = context;
        SHAPE.install(fs, relay, path, program)
    }

    fn uninstall(context: fuyu_libs_agents::Uninstall) -> impl Future<Output = Result<(), String>> + Movable + 'static {
        let fuyu_libs_agents::Uninstall { fs, path, program, .. } = context;
        remove(fs, path, program)
    }
}

async fn remove(fs: Arc<dyn Fs>, path: String, program: String) -> Result<(), String> {
    if let Some(content) = read(&*fs, &path).await?
        && !guard::keeps_theirs(&content, &program)
    {
        return Err(LOST.to_owned());
    }
    SHAPE.uninstall(fs, path, program).await
}

pub type Cursor = Desk<CursorAgent>;

fuyu_plugin::export!(Cursor);
