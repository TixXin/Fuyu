mod records;

use std::{future::Future, sync::Arc};

use fuyu_libs_agents::{
    Body, Chat, Desk, Found, Harness, Recorded,
    hookfile::{Hook, Shape},
    named, overall, there,
};
use fuyu_plugin::{Movable, Texts};
use fuyu_system_data::fs::Fs;
use fuyu_system_relay::Relay;
use serde_json::{Value, json};

const fn status(event: &'static str, matcher: &'static str, seconds: u32) -> Hook {
    Hook { event, matcher, channel: "status", seconds }
}

const APPROVAL: Hook = Hook { event: "PermissionRequest", matcher: "", channel: "approval", seconds: 150 };

const fn wanted(waiting: Hook) -> [Hook; 9] {
    [
        status("SessionStart", "", 5),
        status("SessionEnd", "", 5),
        status("UserPromptSubmit", "", 5),
        status("PreToolUse", "*", 5),
        status("PostToolUse", "*", 5),
        status("Stop", "", 10),
        status("StopFailure", "", 10),
        waiting,
        APPROVAL,
    ]
}

const ASKED: [Hook; 9] = wanted(status("PermissionRequest", "", 5));
const NOTIFIED: [Hook; 9] = wanted(status("Notification", "permission_prompt", 5));

pub const HOOKS: usize = ASKED.len();

struct Home {
    agent: &'static str,
    dir: &'static str,
    env: &'static str,
    setting: &'static str,
}

const HOMES: [Home; 4] = [
    Home { agent: "qoder", dir: ".qoder", env: "QODER_CONFIG_DIR", setting: "" },
    Home { agent: "qoder", dir: ".qoder-cn", env: "QODERCN_CONFIG_DIR", setting: "qoderCnDir" },
    Home { agent: "codebuddy", dir: ".codebuddy", env: "CODEBUDDY_CONFIG_DIR", setting: "codebuddyDir" },
    Home { agent: "qwen", dir: ".qwen", env: "QWEN_HOME", setting: "qwenDir" },
];

fn shape(agent: &str) -> Shape {
    let (agent, hooks): (_, &'static [Hook]) = match agent {
        "codebuddy" => ("codebuddy", &NOTIFIED),
        "qwen" => ("qwen", &ASKED),
        _ => ("qoder", &ASKED),
    };
    Shape { agent, channels: &["status", "approval"], hooks, nested: true, flat: false, limit: "timeout", versioned: false }
}

fn targets(path: &str) -> impl Iterator<Item = (&str, &str)> {
    path.lines().filter_map(|line| line.split_once('\t'))
}

fn file(folder: &str) -> String {
    format!("{folder}/settings.json")
}

async fn here(fs: &dyn Fs, path: &str) -> Vec<(Shape, String)> {
    let mut found = Vec::new();
    for (agent, folder) in targets(path) {
        if there(fs, &[folder.to_owned()]).await {
            found.push((shape(agent), file(folder)));
        }
    }
    found
}

#[derive(Default)]
pub struct Qoder;

impl Harness for Qoder {
    const AGENT: &'static str = "qoder";
    const AGENTS: &'static [&'static str] = &["qoder", "codebuddy", "qwen"];
    const CHANNELS: &'static [&'static str] = &["status", "approval"];
    const CONFIG_ENV: &'static str = "QODER_CONFIG_DIR";
    const MORE_ENVS: &'static [&'static str] = &["QODERCN_CONFIG_DIR", "CODEBUDDY_CONFIG_DIR", "QWEN_HOME"];
    const MORE_SETTINGS: &'static [&'static str] = &["qoderCnDir", "codebuddyDir", "qwenDir"];
    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };
    const RECORDS: &'static str = "projects";

    fn name(agent: &str) -> &'static str {
        match agent {
            "qoder" => "Qoder",
            "codebuddy" => "CodeBuddy",
            "qwen" => "Qwen Code",
            _ => "",
        }
    }

    fn body(text: &str) -> Option<Body> {
        let Value::Object(mut object) = serde_json::from_str(text).ok()? else { return None };
        if let Some(title) = object.get("session_title").and_then(Value::as_str) {
            let title = json!(title);
            object.insert("given_title".to_owned(), title);
        }
        Body::of(object)
    }

    fn path(configured: &str, from_env: &str, home: &str) -> String {
        let home = home.replace('\\', "/");
        let folder = |one: &Home| {
            let chosen = if one.setting.is_empty() { configured } else { named(from_env, one.setting) };
            let moved = [chosen, named(from_env, one.env)].into_iter().find(|folder| !folder.trim().is_empty());
            let folder = match moved {
                Some(folder) => folder.replace('\\', "/"),
                None => format!("{}/{}", home.trim_end_matches('/'), one.dir),
            };
            format!("{}\t{}", one.agent, folder.trim_end_matches('/'))
        };
        HOMES.iter().map(folder).collect::<Vec<_>>().join("\n")
    }

    fn folder(configured: &str, from_env: &str, home: &str) -> String {
        Self::path(configured, from_env, home)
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
            let mut found = Vec::new();
            for (shape, file) in here(&*fs, &path).await {
                found.push(shape.check(fs.clone(), relay.clone(), file, program.clone()).await);
            }
            overall(&found)
        }
    }

    fn install(
        fs: Arc<dyn Fs>,
        relay: Arc<dyn Relay>,
        path: String,
        program: String,
    ) -> impl Future<Output = Result<Vec<String>, String>> + Movable + 'static {
        async move {
            let mut taken = Vec::new();
            let mut failed = None;
            for (shape, file) in here(&*fs, &path).await {
                match shape.install(fs.clone(), relay.clone(), file, program.clone()).await {
                    Ok(out) => taken.extend(out),
                    Err(trouble) => failed = Some(trouble),
                }
            }
            failed.map_or(Ok(taken), Err)
        }
    }

    fn uninstall(
        fs: Arc<dyn Fs>,
        path: String,
        program: String,
        _kept: Vec<String>,
    ) -> impl Future<Output = Result<(), String>> + Movable + 'static {
        async move {
            let mut done = Ok(());
            for (agent, folder) in targets(&path) {
                let one = shape(agent).uninstall(fs.clone(), file(folder), program.clone()).await;
                done = done.and(one);
            }
            done
        }
    }
}

pub type QoderDesk = Desk<Qoder>;

fuyu_plugin::export!(QoderDesk);
