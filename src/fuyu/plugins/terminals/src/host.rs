use std::collections::BTreeMap;

use fuyu_contracts_agents::jump::{ENV, Host};
use fuyu_plugin::api::Caller;
use fuyu_system_machine::process::{Info, Named, Process};

use crate::matching::NOT_SESSION_HOSTS;

const MAX_CHAIN: usize = 12;

const NAMES: &[(&str, &str)] = &[
    ("orca", "Orca"),
    ("windowsterminal", "Windows Terminal"),
    ("wezterm", "WezTerm"),
    ("wezterm-gui", "WezTerm"),
    ("alacritty", "Alacritty"),
    ("warp", "Warp"),
    ("tabby", "Tabby"),
    ("hyper", "Hyper"),
    ("conemu64", "ConEmu"),
    ("mintty", "Git Bash"),
    ("powershell", "Windows PowerShell"),
    ("pwsh", "PowerShell"),
    ("cmd", "cmd"),
    ("terminal", "Terminal"),
    ("iterm", "iTerm2"),
    ("iterm2", "iTerm2"),
    ("ghostty", "Ghostty"),
    ("code", "VS Code"),
    ("visual studio code", "VS Code"),
    ("code - insiders", "VS Code Insiders"),
    ("visual studio code - insiders", "VS Code Insiders"),
    ("vscodium", "VSCodium"),
    ("cursor", "Cursor"),
    ("windsurf", "Windsurf"),
    ("trae", "Trae"),
    ("trae cn", "TRAE CN"),
    ("kiro", "Kiro"),
    ("zed", "Zed"),
    ("idea64", "IntelliJ IDEA"),
    ("intellij idea", "IntelliJ IDEA"),
    ("pycharm64", "PyCharm"),
    ("pycharm", "PyCharm"),
    ("webstorm64", "WebStorm"),
    ("webstorm", "WebStorm"),
    ("rustrover64", "RustRover"),
    ("rustrover", "RustRover"),
    ("codex", "Codex"),
    ("claude", "Claude"),
    ("antigravity", "Antigravity"),
    ("antigravity ide", "Antigravity IDE"),
    ("antigravity-ide", "Antigravity IDE"),
    ("workbuddy", "WorkBuddy"),
    ("workbuddy-app", "WorkBuddy"),
    ("workbuddy ai", "WorkBuddy"),
    ("workbuddyai", "WorkBuddy"),
    ("workbuddyai-app", "WorkBuddy"),
    ("zcode", "ZCode"),
    ("opencode", "OpenCode"),
    ("pideck", "PiDeck"),
    ("picove", "PiCove"),
    ("doubao", "Doubao"),
];

pub const WORKBUDDY: [&str; 5] = ["workbuddy", "workbuddy-app", "workbuddyai", "workbuddyai-app", "workbuddy ai"];

pub fn display_name(app: &str) -> String {
    NAMES.iter().find(|(known, _)| *known == app).map_or_else(|| app.to_string(), |(_, name)| (*name).to_string())
}

pub fn app_of_path(path: &str) -> String {
    let parts: Vec<&str> = path.split(['/', '\\']).collect();
    let bundle = parts.iter().find_map(|part| part.strip_suffix(".app"));
    let name = bundle.unwrap_or_else(|| {
        let file = parts.last().copied().unwrap_or_default();
        file.rsplit_once('.').map_or(file, |(stem, _)| stem)
    });
    name.to_lowercase()
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

pub fn apps_of_env(env: &BTreeMap<String, String>) -> Vec<String> {
    let var = |name: &str| env.get(name).filter(|value| !value.is_empty());
    if var("ORCA_AGENT_SESSION_ID").is_some() || var("ORCA_TERMINAL_HANDLE").is_some() {
        return owned(&["orca"]);
    }
    let named = |name: &str, fallback: &[&str]| var(name).map_or_else(|| owned(fallback), |path| vec![app_of_path(path)]);
    match var("TERM_PROGRAM").map(|program| program.to_lowercase()).as_deref() {
        Some("wezterm") => named("WEZTERM_EXECUTABLE", &["wezterm-gui", "wezterm"]),
        Some("vscode") => named("VSCODE_GIT_ASKPASS_NODE", &["code", "visual studio code"]),
        Some("ghostty") => owned(&["ghostty"]),
        Some("apple_terminal") => owned(&["terminal"]),
        Some("iterm.app") => owned(&["iterm", "iterm2"]),
        Some("mintty") => owned(&["mintty"]),
        _ if var("WT_SESSION").is_some() => owned(&["windowsterminal"]),
        _ => Vec::new(),
    }
}

pub fn apps_of_agent(agent: &str) -> Vec<String> {
    match agent {
        "cursor" => owned(&["cursor"]),
        "trae" => owned(&["trae"]),
        "traeCn" => owned(&["trae cn"]),
        "zcode" => owned(&["zcode"]),
        "doubao" => owned(&["doubao"]),
        "opencode" => owned(&["opencode"]),
        "pi" => owned(&["pideck", "picove"]),
        "workbuddy" => owned(&WORKBUDDY),
        "antigravity" => owned(&["antigravity ide", "antigravity-ide", "antigravity"]),
        _ => Vec::new(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub pid: u32,
    pub path: String,
}

#[derive(Debug, Clone, Default)]
pub struct Chain {
    pub pids: Vec<u32>,
    pub env: BTreeMap<String, String>,
    pub tty: Option<String>,
    pub ended: bool,
    pub tmux: Option<Server>,
}

impl Chain {
    pub fn add(&mut self, found: &Info) {
        if self.tmux.is_none() && program(&found.name) == "tmux" {
            self.tmux = Some(Server { pid: found.pid, path: found.path.clone().unwrap_or_default() });
        }
        self.pids.push(found.pid);
    }
}

fn program(name: &str) -> String {
    app_of_path(name)
}

pub async fn info(process: &dyn Process, pid: u32) -> Option<Info> {
    let env = ENV.iter().map(|name| name.to_string()).collect();
    process.info_env(Caller::default(), Named::new(pid).with_env(env)).await.ok()
}

pub async fn alive(process: &dyn Process, pid: u32, started: Option<u64>) -> Option<Info> {
    let found = info(process, pid).await?;
    let same = match (started, found.started) {
        (Some(before), Some(now)) => before.abs_diff(now) <= 10,
        _ => true,
    };
    same.then_some(found)
}

pub async fn extend(process: &dyn Process, from: &Info, chain: &mut Chain) {
    let (mut parent, mut child_started) = (from.parent, from.started);
    while chain.pids.len() < MAX_CHAIN && parent != 0 && !chain.pids.contains(&parent) {
        let Some(found) = info(process, parent).await else { break };
        if matches!((found.started, child_started), (Some(above), Some(below)) if above > below) {
            break;
        }
        chain.add(&found);
        (parent, child_started) = (found.parent, found.started);
    }
}

pub async fn chain(process: &dyn Process, host: &Host) -> Chain {
    let mut chain = Chain { env: host.env.clone(), ..Chain::default() };
    let mut alive_ones: Vec<Info> = Vec::new();
    for recorded in host.processes.iter().take(MAX_CHAIN) {
        let shell = NOT_SESSION_HOSTS.contains(&program(&recorded.name).as_str());
        if shell {
            continue;
        }
        if let Some(found) = alive(process, recorded.pid, recorded.started).await {
            chain.add(&found);
            alive_ones.push(found);
        }
    }
    chain.ended = !host.processes.is_empty() && alive_ones.is_empty();
    if let Some(nearest) = alive_ones.first() {
        for key in ENV {
            if let Some(value) = nearest.env.get(key) {
                chain.env.entry(key.to_string()).or_insert_with(|| value.clone());
            }
        }
    }
    chain.tty = alive_ones.iter().find_map(|one| one.tty.clone());
    if let Some(top) = alive_ones.last() {
        extend(process, top, &mut chain).await;
    }
    chain
}
