mod records;

use std::{future::Future, sync::Arc};

use fuyu_libs_agents::{
    Body, Chat, Desk, Found, Harness, Recorded, config_file,
    hookfile::{Hook, Shape},
    look,
};
use fuyu_plugin::{Movable, Texts};
use fuyu_system_data::fs::Fs;
use fuyu_system_relay::Relay;
use serde_json::{Value, json};

const GATED: &str = "^(Bash|Execute|RunCommand|Edit|Write|MultiEdit|Create|ApplyPatch)$";
const TOLD: &str = "permission_prompt|idle_prompt|elicitation_dialog";

const fn status(event: &'static str, matcher: &'static str, seconds: u32) -> Hook {
    Hook { event, matcher, channel: "status", seconds }
}

const WANTED: [Hook; 9] = [
    status("SessionStart", "", 5),
    status("SessionEnd", "", 5),
    status("UserPromptSubmit", "", 5),
    status("PreToolUse", "*", 5),
    Hook { event: "PreToolUse", matcher: GATED, channel: "approval", seconds: 150 },
    status("PostToolUse", "*", 5),
    status("Notification", TOLD, 5),
    status("PreCompact", "", 5),
    status("Stop", "", 10),
];

pub const HOOKS: usize = WANTED.len();

const SETTINGS: Shape = Shape {
    agent: "droid",
    channels: &["status", "approval"],
    hooks: &WANTED,
    nested: true,
    flat: false,
    limit: "timeout",
    versioned: false,
};
const HOOKS_FILE: Shape = Shape { nested: false, ..SETTINGS };
const BESIDE: [&str; 2] = ["hooks.json", "hooks/hooks.json"];

fn beside(settings: &str) -> [String; 2] {
    let folder = settings.strip_suffix("/settings.json").unwrap_or(settings);
    BESIDE.map(|name| format!("{folder}/{name}"))
}

async fn target(fs: &dyn Fs, settings: String) -> (Shape, String) {
    let others = beside(&settings);
    let stamps = look(fs, &others).await;
    let there = others.into_iter().zip(stamps).find_map(|(path, stamp)| stamp.map(|_| path));
    there.map_or((SETTINGS, settings), |path| (HOOKS_FILE, path))
}

#[derive(Default)]
pub struct FactoryDroid;

impl Harness for FactoryDroid {
    const AGENT: &'static str = "droid";
    const CHANNELS: &'static [&'static str] = &["status", "approval"];
    const CONFIG_ENV: &'static str = "FACTORY_HOME";
    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };
    const RECORDS: &'static str = "sessions";

    fn body(text: &str) -> Option<Body> {
        let Value::Object(mut object) = serde_json::from_str(text).ok()? else { return None };
        if let Some(title) = object.get("session_title").and_then(Value::as_str) {
            let title = json!(title);
            object.insert("given_title".to_owned(), title);
        }
        if object.get("hook_event_name").and_then(Value::as_str) == Some("Notification") {
            let event = match object.get("notification_type").and_then(Value::as_str) {
                Some("idle_prompt") => "Interrupt",
                Some("permission_prompt" | "elicitation_dialog") | None => "Notification",
                Some(_) => "",
            };
            object.insert("hook_event_name".to_owned(), json!(event));
        }
        Body::of(object)
    }

    fn path(configured: &str, from_env: &str, home: &str) -> String {
        config_file(configured, from_env, home, ".factory", "settings.json")
    }

    fn folder(configured: &str, from_env: &str, home: &str) -> String {
        let path = Self::path(configured, from_env, home);
        path.strip_suffix("/settings.json").unwrap_or(&path).to_owned()
    }

    fn chats(fs: Arc<dyn Fs>, folder: String) -> impl Future<Output = Vec<Chat>> + Movable + 'static {
        records::chats(fs, folder)
    }

    fn record(fs: Arc<dyn Fs>, chat: Chat) -> impl Future<Output = Option<Recorded>> + Movable + 'static {
        records::read(fs, chat)
    }

    fn check(
        fs: Arc<dyn Fs>,
        relay: Arc<dyn Relay>,
        path: String,
        program: String,
    ) -> impl Future<Output = Found> + Movable + 'static {
        async move {
            let (shape, path) = target(&*fs, path).await;
            shape.check(fs, relay, path, program).await
        }
    }

    fn install(
        fs: Arc<dyn Fs>,
        relay: Arc<dyn Relay>,
        path: String,
        program: String,
    ) -> impl Future<Output = Result<Vec<String>, String>> + Movable + 'static {
        async move {
            let (shape, path) = target(&*fs, path).await;
            shape.install(fs, relay, path, program).await
        }
    }

    fn uninstall(
        fs: Arc<dyn Fs>,
        path: String,
        program: String,
        _kept: Vec<String>,
    ) -> impl Future<Output = Result<(), String>> + Movable + 'static {
        async move {
            let [top, nested_folder] = beside(&path);
            let mut done = Ok(());
            for (shape, path) in [(SETTINGS, path), (HOOKS_FILE, top), (HOOKS_FILE, nested_folder)] {
                let one = shape.uninstall(fs.clone(), path, program.clone()).await;
                done = done.and(one);
            }
            done
        }
    }
}

pub type Droid = Desk<FactoryDroid>;

fuyu_plugin::export!(Droid);
