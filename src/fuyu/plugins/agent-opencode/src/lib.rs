mod script;

use std::{future::Future, sync::Arc};

use fuyu_libs_agents::{Body, Desk, Found, Harness, named};
use fuyu_plugin::{Movable, Texts};
use fuyu_system_data::fs::Fs;
use fuyu_system_relay::Relay;
use serde_json::{Value, json};

use script::Target;

pub use script::text as script_text;

fn folder(chosen: &str) -> Option<String> {
    let folder = chosen.trim().replace('\\', "/");
    let folder = folder.trim_end_matches('/');
    (!folder.is_empty()).then(|| folder.to_owned())
}

fn base(moved: &str, home: &str, fallback: &str, app: &str) -> String {
    let above = folder(moved).unwrap_or_else(|| format!("{}/{fallback}", folder(home).unwrap_or_default()));
    format!("{above}/{app}")
}

fn opencode(configured: &str, from_env: &str, home: &str) -> Target {
    let config = base(named(from_env, "XDG_CONFIG_HOME"), home, ".config", "opencode");
    Target {
        agent: "opencode".to_owned(),
        config: folder(configured).unwrap_or(config),
        data: base(named(from_env, "XDG_DATA_HOME"), home, ".local/share", "opencode"),
    }
}

fn mimo(from_env: &str, home: &str) -> Target {
    let own = folder(named(from_env, "MIMOCODE_HOME"));
    let inside = |part: &str| own.as_ref().map(|own| format!("{own}/{part}"));
    let config = inside("config").unwrap_or_else(|| base(named(from_env, "XDG_CONFIG_HOME"), home, ".config", "mimocode"));
    let data = inside("data").unwrap_or_else(|| base(named(from_env, "XDG_DATA_HOME"), home, ".local/share", "mimocode"));
    Target { agent: "mimo".to_owned(), config: folder(named(from_env, "mimoDir")).unwrap_or(config), data }
}

#[derive(Default)]
pub struct OpenCode;

impl Harness for OpenCode {
    const AGENT: &'static str = "opencode";
    const AGENTS: &'static [&'static str] = &["opencode", "mimo"];
    const CHANNELS: &'static [&'static str] = &["status", "approval", "ask"];
    const CONFIG_ENV: &'static str = "XDG_CONFIG_HOME";
    const MORE_ENVS: &'static [&'static str] = &["XDG_DATA_HOME", "MIMOCODE_HOME"];
    const MORE_SETTINGS: &'static [&'static str] = &["mimoDir"];
    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };
    const OWN_ANSWERS: bool = true;

    fn name(agent: &str) -> &'static str {
        match agent {
            "opencode" => "opencode",
            "mimo" => "MiMo Code",
            _ => "",
        }
    }

    fn body(text: &str) -> Option<Body> {
        let Value::Object(mut object) = serde_json::from_str(text).ok()? else { return None };
        if let Some(title) = object.get("title").and_then(Value::as_str) {
            let title = json!(title);
            object.insert("given_title".to_owned(), title);
        }
        Body::of(object)
    }

    fn path(configured: &str, from_env: &str, home: &str) -> String {
        [opencode(configured, from_env, home), mimo(from_env, home)].map(|target| target.line()).join("\n")
    }

    fn check(
        fs: Arc<dyn Fs>,
        _relay: Arc<dyn Relay>,
        path: String,
        program: String,
    ) -> impl Future<Output = Found> + Movable + 'static {
        async move { script::check(&*fs, &path, &program).await }
    }

    fn install(
        fs: Arc<dyn Fs>,
        _relay: Arc<dyn Relay>,
        path: String,
        program: String,
    ) -> impl Future<Output = Result<Vec<String>, String>> + Movable + 'static {
        async move { script::install(&*fs, &path, &program).await }
    }

    fn uninstall(
        fs: Arc<dyn Fs>,
        path: String,
        _program: String,
        _kept: Vec<String>,
    ) -> impl Future<Output = Result<(), String>> + Movable + 'static {
        async move { script::uninstall(&*fs, &path).await }
    }
}

pub type Opencode = Desk<OpenCode>;

fuyu_plugin::export!(Opencode);
