use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use fuyu_contracts_agents::jump::{Goto, Host, Landed, Line, Reach as Depth, Sessions, Terminals, Why, Wire, Words};
use fuyu_plugin::Failure;
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_system_data::fs::Fs;
use fuyu_system_desktop::windows::{Focus, Windows};
use fuyu_system_integration::shell::{Open, ShellIntegration};
use fuyu_system_machine::process::Process;
use fuyu_system_net::net::Net;

use crate::host::{self, Chain, WORKBUDDY};
use crate::matching::{
    self, Candidate, Hints, NOT_SESSION_HOSTS, WINDOWS_TERMINAL, best_window, is_ambiguous_terminal, preferred_window,
    sure_window, window_of_processes,
};
use crate::memory::{self, Attempt, Seen};
use crate::missing::{Pids, Reach, Wake};
use crate::tmux::{self, Recent};
use crate::{editor, orca, panes, tabs, workspace};

const SINGLE_SESSION_TERMINALS: [&str; 4] = ["cmd", "powershell", "pwsh", "mintty"];
const LINKS: [&str; 4] = ["claude://", "cursor://", "workbuddy://", "workbuddy-ai://"];

#[derive(Clone)]
pub struct Jumper {
    pub windows: Arc<dyn Windows>,
    pub process: Arc<dyn Process>,
    pub fs: Arc<dyn Fs>,
    pub shell: Arc<dyn ShellIntegration>,
    pub net: Arc<dyn Net>,
    pub reach: Arc<dyn Reach>,
    pub system: String,
    pub recent: Recent,
}

#[derive(Debug, Default)]
struct Steps {
    link: bool,
    orca: bool,
    wezterm: bool,
    wt: bool,
    antigravity: bool,
    editor: bool,
    tmux: bool,
    mac_tab: Option<bool>,
}

impl Steps {
    fn exact(&self, app: &str, system: &str, has_chain: bool) -> bool {
        self.orca
            || self.link
            || self.antigravity
            || self.wezterm
            || self.wt
            || self.editor
            || self.mac_tab == Some(true)
            || (self.tmux && self.mac_tab != Some(false))
            || (SINGLE_SESSION_TERMINALS.contains(&app) && has_chain)
            || (system == "windows" && app == "alacritty" && has_chain)
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
}

fn link_of(goto: &Goto) -> &str {
    let known = !goto.remote && LINKS.iter().any(|scheme| goto.link.starts_with(scheme));
    if known { &goto.link } else { "" }
}

fn app_of_link(link: &str) -> &'static str {
    match link.split_once(':').map(|(scheme, _)| scheme) {
        Some("claude") => "claude",
        Some("cursor") => "cursor",
        Some(_) => "workbuddy",
        None => "",
    }
}

fn pick(windows: &[Candidate], pids: &[u32], hints: &Hints, prefer: &[String]) -> Option<usize> {
    window_of_processes(windows, pids, hints)
        .or_else(|| preferred_window(windows, hints, prefer))
        .or_else(|| best_window(windows, hints))
        .filter(|&at| !is_ambiguous_terminal(windows, at, hints))
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

impl Jumper {
    async fn candidates(&self) -> Vec<Candidate> {
        matching::candidates(self.windows.as_ref()).await
    }

    async fn open(&self, link: &str) -> bool {
        !link.is_empty() && self.shell.open(Caller::default(), Open::new(link.to_string())).await.is_ok()
    }

    async fn focus(&self, window: u64) -> Result<(), Failure> {
        self.windows.focus(Caller::default(), Focus::new(window)).await
    }

    async fn running(&self, apps: &[&str]) -> bool {
        let running = self.process.list(Caller::default(), ()).await.unwrap_or_default();
        running.iter().any(|one| apps.contains(&host::app_of_path(&one.name).as_str()))
    }

    async fn orca_window(&self) -> Option<Candidate> {
        self.candidates().await.into_iter().find(|window| window.app == orca::APP)
    }

    async fn find_window(
        &self,
        goto: &Goto,
        chain: &Chain,
        hints: &Hints,
        prefer: &[String],
        steps: &mut Steps,
    ) -> (Vec<Candidate>, Option<usize>, bool) {
        let mut windows = self.candidates().await;
        if self.system == "windows" && !chain.pids.is_empty() {
            let asked = Pids { pids: chain.pids.clone() };
            if let Some(id) = self.reach.console_window(Caller::default(), asked).await.ok().flatten() {
                let at = windows.iter().position(|one| one.id == id && one.app == WINDOWS_TERMINAL);
                if at.is_some() {
                    return (windows, at, true);
                }
            }
        }
        let mut at = pick(&windows, &chain.pids, hints, prefer);
        let in_wezterm = chain.env.contains_key("WEZTERM_PANE")
            || chain.env.contains_key("WEZTERM_EXECUTABLE")
            || prefer.iter().any(|app| app.starts_with("wezterm"));
        if at.is_none() && in_wezterm {
            let tty = chain.tty.as_deref();
            let process = self.process.as_ref();
            let gui = windows.iter().find(|one| one.app.starts_with("wezterm")).map(|one| one.path.as_str());
            steps.wezterm =
                panes::wezterm_activate(process, gui, &self.system, &chain.env, tty, &goto.title).await;
            if steps.wezterm {
                windows = self.candidates().await;
                at = pick(&windows, &chain.pids, hints, &owned(&["wezterm-gui", "wezterm"]));
            }
        }
        if at.is_none() && goto.agent == "workbuddy" {
            let asked = Wake { apps: owned(&WORKBUDDY) };
            if self.reach.wake(Caller::default(), asked).await.unwrap_or(false) {
                windows = self.candidates().await;
                at = pick(&windows, &chain.pids, hints, prefer);
            }
        }
        (windows, at, false)
    }

    async fn missing(&self, goto: &Goto, ended: bool) -> Option<Why> {
        let apps: &[&str] = match goto.agent.as_str() {
            "workbuddy" => &WORKBUDDY,
            "doubao" => &["doubao"],
            _ => return ended.then_some(Why::Ended),
        };
        Some(if self.running(apps).await { Why::Hidden } else { Why::NotRunning })
    }

    pub async fn jump(&self, goto: Goto) -> Landed {
        let now = now();
        let process = self.process.as_ref();
        let local = !goto.remote;
        let mut log = Attempt::new(now, &goto.agent, &goto.session);
        let key = (local && !goto.session.is_empty()).then(|| format!("{}:{}", goto.agent, goto.session));
        let mut book = memory::load(self.fs.as_ref()).await;
        memory::prune(&mut book, now);
        let seen = key.as_ref().and_then(|key| book.get(key)).map(|seen| seen.app.clone());
        let recorded = if local { goto.host.clone() } else { Host::default() };
        let mut chain = host::chain(process, &recorded).await;
        if chain.ended {
            log.note("process=ended");
        }
        let panes_in_tmux = if self.system == "macos" {
            tmux::follow(process, self.windows.as_ref(), &mut chain).await
        } else {
            Vec::new()
        };
        let mut steps = Steps::default();
        let link = link_of(&goto);
        let mut in_orca = workspace::Target::known(&chain.env, &goto);
        if link.starts_with("cursor://") && chain.pids.is_empty() && in_orca.is_none() && self.open(link).await {
            log.finish(self.fs.as_ref(), "app link sent").await;
            return Landed::new().with_reach(Depth::Session).with_app(host::display_name("cursor"));
        }
        if local
            && chain.pids.is_empty()
            && in_orca.is_none()
            && let Some(window) = self.orca_window().await
        {
            let cli = orca::cli_path(&window.path, &self.system);
            in_orca.find(process, &cli, &goto).await;
        }
        let env_apps = host::apps_of_env(&chain.env);
        let mut prefer = match (in_orca.is_none(), env_apps.is_empty(), seen) {
            (false, _, _) => owned(&[orca::APP]),
            (true, false, _) => env_apps,
            (true, true, Some(app)) => vec![app],
            (true, true, None) => Vec::new(),
        };
        if prefer.is_empty() && app_of_link(link) == "claude" {
            prefer = owned(&["claude"]);
        }
        if prefer.is_empty() {
            prefer = if goto.apps.is_empty() { host::apps_of_agent(&goto.agent) } else { goto.apps.clone() };
        }
        let hints = Hints::new(&goto.folder, &goto.title, &goto.agent);
        if app_of_link(link) == "workbuddy" {
            steps.link = self.open(link).await;
        }
        let (windows, at, console) = self.find_window(&goto, &chain, &hints, &prefer, &mut steps).await;
        let claude = app_of_link(link) == "claude";
        let Some(chosen) = at.and_then(|at| windows.get(at)).cloned() else {
            if claude {
                steps.link = self.open(link).await;
            }
            if steps.link {
                log.finish(self.fs.as_ref(), "app link sent, window not up yet").await;
                let app = host::display_name(app_of_link(link));
                return Landed::new().with_reach(Depth::Session).with_app(app);
            }
            let why = self.missing(&goto, chain.ended).await;
            log.finish(self.fs.as_ref(), "not found").await;
            return Landed::new().with_why(why);
        };
        log.note(format!("window={}", chosen.app));
        let refused = match self.focus(chosen.id).await {
            Ok(()) => false,
            Err(failure) if failure.code == "gone" => {
                log.finish(self.fs.as_ref(), "window closed meanwhile").await;
                return Landed::default();
            }
            Err(_) => true,
        };
        if claude {
            steps.link = self.open(link).await;
        }
        if chosen.app == orca::APP {
            let cli = orca::cli_path(&chosen.path, &self.system);
            let reach = self.reach.as_ref();
            steps.orca =
                workspace::switch(process, reach, &cli, chosen.id, &chain.env, &goto, &in_orca).await;
        }
        if chosen.app.starts_with("wezterm") && !steps.wezterm {
            let gui = Some(chosen.path.as_str());
            let tty = chain.tty.as_deref();
            steps.wezterm =
                panes::wezterm_activate(process, gui, &self.system, &chain.env, tty, &goto.title).await;
        }
        for (at, pane) in panes_in_tmux.iter().enumerate() {
            steps.tmux = pane.select(process).await && (at == 0 || steps.tmux);
        }
        if self.system == "macos"
            && let Some(tty) = chain.tty.as_deref()
        {
            steps.mac_tab = panes::mac_tab(process, &chosen.app, tty).await;
        }
        if self.system == "windows" && chosen.app == WINDOWS_TERMINAL {
            let siblings: Vec<u64> = windows
                .iter()
                .filter(|one| one.id != chosen.id && one.pid == chosen.pid && one.app == chosen.app)
                .map(|one| one.id)
                .collect();
            let reach = self.reach.as_ref();
            let shown =
                tabs::windows_terminal(reach, chosen.id, &siblings, &chain.pids, &goto.title, console).await;
            steps.wt = shown.is_some();
            if let Some(other) = shown.filter(|&other| other != chosen.id) {
                let _ = self.focus(other).await;
            }
        }
        if goto.agent == "antigravity" && chosen.app == "antigravity" {
            steps.antigravity =
                tabs::antigravity_conversation(self.reach.as_ref(), chosen.id, &goto.session).await;
        }
        let mut extension = String::new();
        let native_trae = matches!(goto.agent.as_str(), "trae" | "traeCn");
        if !refused
            && !native_trae
            && !steps.antigravity
            && let Some((scheme, folder)) = editor::editor_of_app(&chosen.app)
        {
            match editor::installed_extension(self.fs.as_ref(), folder).await {
                None => extension = host::display_name(&chosen.app),
                Some(id) if !chain.pids.is_empty() || !goto.title.is_empty() => {
                    let link = editor::focus_link(scheme, id, &chain.pids, &goto.title);
                    steps.editor = self.open(&link).await;
                }
                Some(_) => {}
            }
        }
        let exact = steps.exact(&chosen.app, &self.system, !chain.pids.is_empty());
        if let Some(key) = key.filter(|_| console || chain.pids.contains(&chosen.pid)) {
            book.insert(key, Seen { app: chosen.app.clone(), seen_at: now });
            memory::save(self.fs.as_ref(), &book).await;
        }
        log.finish(self.fs.as_ref(), if refused { "found, kept behind by the system" } else { "focused" }).await;
        Landed::new()
            .with_reach(if exact { Depth::Session } else { Depth::Window })
            .with_app(host::display_name(&chosen.app))
            .with_why(refused.then_some(Why::Refused))
            .with_extension(extension)
    }

    pub async fn window(&self, goto: Goto) -> Option<u64> {
        if goto.remote {
            return None;
        }
        let process = self.process.as_ref();
        let mut chain = host::chain(process, &goto.host).await;
        if chain.pids.is_empty() {
            return None;
        }
        if self.system == "macos" {
            tmux::follow(process, self.windows.as_ref(), &mut chain).await;
        }
        let windows = self.candidates().await;
        if self.system == "windows" {
            let asked = Pids { pids: chain.pids.clone() };
            let console = self.reach.console_window(Caller::default(), asked).await.ok().flatten();
            if let Some(found) = windows.iter().find(|one| Some(one.id) == console && one.app == WINDOWS_TERMINAL) {
                return Some(found.id);
            }
        }
        let hints = Hints::new(&goto.folder, &goto.title, &goto.agent);
        sure_window(&windows, &chain.pids, &hints).map(|at| windows[at].id)
    }

    pub async fn in_front(&self, sessions: Vec<Goto>) -> Vec<String> {
        let Some(window) = self.windows.front(Caller::default(), ()).await.ok().flatten() else {
            return Vec::new();
        };
        let Some(app) = window.app.as_ref().map(|app| app.name.to_lowercase()) else { return Vec::new() };
        if NOT_SESSION_HOSTS.contains(&app.as_str()) {
            return Vec::new();
        }
        let book = memory::load(self.fs.as_ref()).await;
        let mut front = Vec::new();
        for goto in sessions.into_iter().filter(|goto| !goto.remote) {
            let mut there = goto.agent == "doubao" && app == "doubao";
            if !there {
                let chain = host::chain(self.process.as_ref(), &goto.host).await;
                let watching = if self.system == "macos" {
                    let front = (window.pid, app.as_str());
                    let (process, windows) = (self.process.as_ref(), self.windows.as_ref());
                    tmux::watching(process, windows, &self.recent, &chain, front, now).await
                } else {
                    None
                };
                let remembered = book.get(&format!("{}:{}", goto.agent, goto.session));
                there = watching.unwrap_or_else(|| {
                    chain.pids.contains(&window.pid)
                        || (app == orca::APP
                            && (!workspace::Target::known(&chain.env, &goto).is_none()
                                || remembered.is_some_and(|seen| seen.app == orca::APP)))
                });
            }
            if there {
                front.push(goto.session);
            }
        }
        front
    }
}

impl Terminals for Jumper {
    fn jump(&self, _caller: Caller, request: Goto) -> BoxFuture<'_, Result<Landed, Failure>> {
        Box::pin(async move { Ok(Jumper::jump(self, request).await) })
    }

    fn in_front(&self, _caller: Caller, request: Sessions) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        Box::pin(async move { Ok(Jumper::in_front(self, request.sessions).await) })
    }

    fn window(&self, _caller: Caller, request: Goto) -> BoxFuture<'_, Result<Option<u64>, Failure>> {
        Box::pin(async move { Ok(Jumper::window(self, request).await) })
    }

    fn line(&self, _caller: Caller, request: Goto) -> BoxFuture<'_, Result<Line, Failure>> {
        Box::pin(async move { Ok(self.way_in(&request).await) })
    }

    fn type_words(&self, _caller: Caller, request: Words) -> BoxFuture<'_, Result<Option<Wire>, Failure>> {
        Box::pin(async move { Ok(self.say(request).await) })
    }

    fn escape(&self, _caller: Caller, request: Goto) -> BoxFuture<'_, Result<Option<Wire>, Failure>> {
        Box::pin(async move { Ok(self.stop(&request).await) })
    }
}
