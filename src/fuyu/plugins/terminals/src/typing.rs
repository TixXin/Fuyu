use std::sync::{Arc, Mutex, PoisonError};

use fuyu_contracts_agents::jump::{Goto, Line, Wire, Words};
use fuyu_plugin::api::{Caller, decode};
use fuyu_plugin::api::{Out, Parts};
use fuyu_system_data::fs::{At, Kind};
use fuyu_system_machine::process::{Named, Run, Which};
use fuyu_system_net::net::{Chunk, Net, Part, Receive, Request};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::host::{self, Chain, app_of_path, apps_of_env};
use crate::memory::text_of;
use crate::serve::Jumper;
use crate::{editor, matching, panes, tmux};

const BRIDGES: &str = ".fuyu/editor-bridges";
const MOST_BRIDGES: usize = 32;
const PROBE_MS: u32 = 500;
const SEND_MS: u32 = 2_000;
const TIMEOUT_MS: u64 = 5_000;
const LONG: usize = 256;
const BUFFER: &str = "fuyu-say";

enum Way {
    Tmux(tmux::Target),
    Wezterm { cli: String, pane: String },
    Editor { bridge: Bridge, pids: Vec<u32> },
}

impl Way {
    fn wire(&self) -> Wire {
        match self {
            Way::Tmux(_) => Wire::Tmux,
            Way::Wezterm { .. } => Wire::Wezterm,
            Way::Editor { .. } => Wire::Editor,
        }
    }
}

#[derive(Deserialize)]
struct Bridge {
    pid: u32,
    port: u16,
    bearer: String,
}

#[derive(Default)]
struct Found {
    way: Option<Way>,
    alive: bool,
    needs_extension: bool,
}

async fn post(net: &dyn Net, bridge: &Bridge, path: &str, body: Value, limit: u32) -> Option<Value> {
    let request = Request {
        method: "POST".to_owned(),
        url: format!("http://127.0.0.1:{}{path}", bridge.port),
        headers: vec![
            ("Authorization".to_owned(), format!("Bearer {}", bridge.bearer)),
            ("Content-Type".to_owned(), "application/json".to_owned()),
        ],
        body: vec![Part::Text { text: body.to_string() }],
        receive: Receive::Text,
        connect_timeout_ms: limit,
        idle_timeout_ms: limit,
        total_timeout_ms: limit,
        no_redirect: true,
        ..Request::default()
    };
    let heard: Arc<Mutex<(u16, String)>> = Arc::default();
    let into = Arc::clone(&heard);
    let out = Out::new(Parts::new(Arc::new(move |part: Vec<u8>| {
        let mut heard = into.lock().unwrap_or_else(PoisonError::into_inner);
        match decode::<Chunk>(&part) {
            Ok(Chunk::Head { status, .. }) => heard.0 = status,
            Ok(Chunk::Text { text }) => heard.1.push_str(&text),
            _ => {}
        }
    })));
    net.request(Caller::default(), request, out).await.ok()?;
    let heard = heard.lock().unwrap_or_else(PoisonError::into_inner);
    (heard.0 == 200).then(|| serde_json::from_str(&heard.1).ok()).flatten()
}

impl Jumper {
    async fn run(&self, program: &str, args: &[&str], stdin: Option<&str>) -> bool {
        let request = Run {
            program: program.to_owned(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            stdin: stdin.map(str::to_owned),
            timeout_ms: Some(TIMEOUT_MS),
            ..Run::default()
        };
        self.process.run(Caller::default(), request).await.is_ok_and(|done| done.code == Some(0))
    }

    async fn bridges(&self) -> Vec<Bridge> {
        let known = self.fs.known_dirs(Caller::default(), ()).await.ok().and_then(|known| known.home);
        let Some(home) = known else { return Vec::new() };
        let folder = format!("{}/{BRIDGES}", home.replace('\\', "/").trim_end_matches('/'));
        let Ok(listing) = self.fs.list(Caller::default(), At { path: folder.clone() }).await else { return Vec::new() };
        let mut bridges = Vec::new();
        let files = listing.entries.iter().filter(|one| one.kind == Kind::File && one.name.ends_with(".json"));
        for one in files.take(MOST_BRIDGES) {
            let text = text_of(self.fs.as_ref(), &format!("{folder}/{}", one.name)).await;
            let Some(bridge) = text.and_then(|text| serde_json::from_str::<Bridge>(&text).ok()) else { continue };
            let asked = Named { pid: bridge.pid, env: Vec::new() };
            if self.process.info_env(Caller::default(), asked).await.is_ok() {
                bridges.push(bridge);
            }
        }
        bridges
    }

    async fn editor(&self, goto: &Goto, chain: &Chain) -> Option<Way> {
        for bridge in self.bridges().await {
            let body = json!({ "pids": chain.pids, "title": goto.title });
            let answer = post(self.net.as_ref(), &bridge, "/probe", body, PROBE_MS).await;
            if answer.is_some_and(|answer| answer["matched"] == true) {
                return Some(Way::Editor { bridge, pids: chain.pids.clone() });
            }
        }
        None
    }

    async fn wezterm(&self, goto: &Goto, chain: &Chain) -> Option<Way> {
        let named = |app: &str| app.starts_with("wezterm");
        let in_it = chain.env.contains_key("WEZTERM_PANE")
            || chain.env.contains_key("WEZTERM_EXECUTABLE")
            || apps_of_env(&chain.env).iter().any(|app| named(app));
        if !in_it {
            return None;
        }
        let windows = matching::candidates(self.windows.as_ref()).await;
        let gui = windows.iter().find(|one| named(&one.app)).map(|one| one.path.as_str());
        let mut programs: Vec<String> = panes::wezterm_cli(gui, &self.system).into_iter().collect();
        let on_path = self.process.which(Caller::default(), Which { name: "wezterm".to_owned() }).await;
        programs.extend(on_path.ok().flatten());
        for cli in programs {
            let listed = panes::output(self.process.as_ref(), &cli, &["cli", "list", "--format", "json"]).await;
            let Some(list) = listed else { continue };
            let pane = chain.env.get("WEZTERM_PANE").map(String::as_str);
            let found = panes::wezterm_pane(&list, pane, chain.tty.as_deref(), &goto.title)?;
            return Some(Way::Wezterm { cli, pane: found.to_string() });
        }
        None
    }

    async fn find(&self, goto: &Goto) -> Found {
        if goto.remote {
            return Found::default();
        }
        let chain = host::chain(self.process.as_ref(), &goto.host).await;
        if chain.pids.is_empty() {
            return Found::default();
        }
        let mut found = Found { alive: true, ..Found::default() };
        if self.system == "macos" {
            let pane = tmux::pane(self.process.as_ref(), self.windows.as_ref(), &chain).await;
            found.way = pane.map(Way::Tmux);
        }
        if found.way.is_none() {
            found.way = self.wezterm(goto, &chain).await;
        }
        if found.way.is_none() {
            found.way = self.editor(goto, &chain).await;
        }
        if found.way.is_none() {
            for &pid in &chain.pids {
                let info = host::info(self.process.as_ref(), pid).await;
                if info.is_some_and(|info| editor::editor_of_app(&app_of_path(&info.name)).is_some()) {
                    found.needs_extension = true;
                    break;
                }
            }
        }
        found
    }

    pub async fn way_in(&self, goto: &Goto) -> Line {
        let found = self.find(goto).await;
        Line {
            wire: found.way.as_ref().map(Way::wire),
            alive: found.alive,
            needs_extension: found.needs_extension,
        }
    }

    async fn leave_scrolling(&self, pane: &tmux::Target) {
        let leave = format!("send-keys -t {} -X cancel", pane.id());
        let args = ["if-shell", "-F", "-t", pane.id(), "#{pane_in_mode}", &leave];
        self.run(pane.program(), &pane.args(&args), None).await;
    }

    pub async fn say(&self, words: Words) -> Option<Wire> {
        let way = self.find(&words.goto).await.way?;
        let text = words.text.trim_end_matches('\n');
        let arrived = match &way {
            Way::Tmux(pane) => {
                self.leave_scrolling(pane).await;
                let typed = if text.contains('\n') || text.len() > LONG || text.starts_with('-') || text.ends_with(';') {
                    let load = ["load-buffer", "-b", BUFFER, "-"];
                    let paste = ["paste-buffer", "-p", "-d", "-b", BUFFER, "-t", pane.id()];
                    self.run(pane.program(), &pane.args(&load), Some(text)).await
                        && self.run(pane.program(), &pane.args(&paste), None).await
                } else {
                    let keys = ["send-keys", "-t", pane.id(), "-l", "--", text];
                    self.run(pane.program(), &pane.args(&keys), None).await
                };
                typed && self.run(pane.program(), &pane.args(&["send-keys", "-t", pane.id(), "Enter"]), None).await
            }
            Way::Wezterm { cli, pane } => {
                let paste = ["cli", "send-text", "--pane-id", pane];
                let keys = ["cli", "send-text", "--pane-id", pane, "--no-paste"];
                self.run(cli, &paste, Some(text)).await && self.run(cli, &keys, Some("\r")).await
            }
            Way::Editor { bridge, pids } => {
                let body = json!({ "pids": pids, "title": words.goto.title, "text": text, "addNewLine": true });
                let answer = post(self.net.as_ref(), bridge, "/send-text", body, SEND_MS).await;
                answer.is_some_and(|answer| answer["ok"] == true)
            }
        };
        arrived.then(|| way.wire())
    }

    pub async fn stop(&self, goto: &Goto) -> Option<Wire> {
        let way = self.find(goto).await.way?;
        let arrived = match &way {
            Way::Tmux(pane) => {
                self.leave_scrolling(pane).await;
                let keys = ["send-keys", "-t", pane.id(), "Escape"];
                self.run(pane.program(), &pane.args(&keys), None).await
            }
            Way::Wezterm { cli, pane } => {
                let keys = ["cli", "send-text", "--pane-id", pane, "--no-paste"];
                self.run(cli, &keys, Some("\u{1b}")).await
            }
            Way::Editor { .. } => false,
        };
        arrived.then(|| way.wire())
    }
}
