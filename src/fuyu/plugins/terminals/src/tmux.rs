use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_desktop::windows::Windows;
use fuyu_system_machine::process::{Process, Run, Which};

use crate::host::{self, Chain, app_of_path, apps_of_env};
use crate::matching::{self, Candidate};
use crate::orca;

pub const KEEP_MS: u64 = 2_000;
const TIMEOUT_MS: u64 = 1_000;
const USUAL: [&str; 3] = ["/opt/homebrew/bin/tmux", "/usr/local/bin/tmux", "/usr/bin/tmux"];
const ENV: [(&str, &str); 2] = [("LC_ALL", "en_US.UTF-8"), ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")];
const PANE: &str = "#{pane_tty}\t#{session_name}\t#{window_id}\t#{pane_id}\t#{pane_pid}\t#{window_active}";
const CLIENT: &str = "#{client_session}\t#{client_pid}\t#{client_tty}\t#{client_activity}\t#{session_id}";
const LIST: [&str; 8] = ["list-panes", "-a", "-F", PANE, ";", "list-clients", "-F", CLIENT];

pub fn socket_from_env(value: &str) -> Option<&str> {
    let socket = value.split(',').next()?.trim();
    (socket.len() > 1 && socket.starts_with('/')).then_some(socket)
}

fn popup_session(env: &BTreeMap<String, String>) -> Option<String> {
    let number = env.get("TMUX")?.split(',').nth(2)?.trim();
    Some(format!("${number}")).filter(|id| is_id(id, '$'))
}

fn is_id(id: &str, sigil: char) -> bool {
    id.strip_prefix(sigil).is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pane {
    pub sessions: Vec<String>,
    pub showing: Vec<String>,
    pub window: String,
    pub pane: String,
    pub pid: Option<u32>,
    pub on_tty: bool,
}

pub fn find_pane(list: &str, tty: Option<&str>, pids: &[u32]) -> Option<Pane> {
    let parts = |line| <[&str; 6]>::try_from(str::split(line, '\t').collect::<Vec<_>>()).ok();
    let rows: Vec<[&str; 6]> = list
        .lines()
        .filter_map(parts)
        .filter(|[_, session, window, pane, _, _]| !session.is_empty() && is_id(window, '@') && is_id(pane, '%'))
        .collect();
    let number = |pid: &str| pid.trim().parse::<u32>().ok();
    let by_tty = rows.iter().find(|row| !row[0].is_empty() && Some(row[0]) == tty);
    let found = by_tty.or_else(|| rows.iter().find(|row| number(row[4]).is_some_and(|pid| pids.contains(&pid))))?;
    let [_, _, window, pane, pid, _] = *found;
    let same = || rows.iter().filter(|row| row[3] == pane);
    Some(Pane {
        sessions: same().map(|row| row[1].to_string()).collect(),
        showing: same().filter(|row| row[5].trim() == "1").map(|row| row[1].to_string()).collect(),
        window: window.to_string(),
        pane: pane.to_string(),
        pid: number(pid),
        on_tty: by_tty.is_some(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    pub pid: u32,
    pub tty: Option<String>,
    session: String,
    session_id: String,
    active: u64,
}

fn clients(list: &str) -> Vec<Client> {
    let mut clients: Vec<Client> = list
        .lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split('\t').collect();
            let &[session, pid, tty, active, session_id] = parts.as_slice() else { return None };
            Some(Client {
                pid: pid.trim().parse::<u32>().ok().filter(|pid| *pid != 0)?,
                tty: Some(tty.trim().to_string()).filter(|tty| !tty.is_empty()),
                session: session.to_string(),
                session_id: session_id.trim().to_string(),
                active: active.trim().parse().unwrap_or(0),
            })
        })
        .collect();
    clients.sort_by_key(|client| std::cmp::Reverse(client.active));
    clients
}

pub fn clients_of(list: &str, sessions: &[String]) -> Vec<Client> {
    clients(list).into_iter().filter(|client| sessions.contains(&client.session)).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub program: String,
    pub lines: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told {
    pub listing: Option<Listing>,
    pub tried: Vec<String>,
    pub late: bool,
}

impl Told {
    async fn ask(&mut self, process: &dyn Process, program: &str, socket: Option<&str>) {
        if self.listing.is_some() || self.late || self.tried.iter().any(|tried| tried == program) {
            return;
        }
        self.tried.push(program.to_string());
        match run(process, program, socket, &LIST).await {
            Ok(Some(lines)) => self.listing = Some(Listing { program: program.to_string(), lines }),
            Err(failure) if failure.is(Failure::TIMEOUT) => self.late = true,
            _ => {}
        }
    }
}

#[derive(Debug)]
struct Kept {
    socket: Option<String>,
    at: u64,
    told: Told,
}

#[derive(Debug, Clone, Default)]
pub struct Recent(Arc<Mutex<Vec<Kept>>>);

impl Recent {
    pub fn get(&self, socket: Option<&str>, now: u64) -> Option<Told> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|one| now.checked_sub(one.at).is_some_and(|age| age < KEEP_MS));
        kept.iter().find(|one| one.socket.as_deref() == socket).map(|one| one.told.clone())
    }

    pub fn put(&self, socket: Option<&str>, now: u64, told: Told) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|one| one.socket.as_deref() != socket);
        kept.push(Kept { socket: socket.map(str::to_string), at: now, told });
    }
}

async fn run(process: &dyn Process, program: &str, socket: Option<&str>, args: &[&str]) -> Result<Option<String>, Failure> {
    let socket = socket.map(|socket| ["-S", socket]);
    let request = Run {
        program: program.to_string(),
        args: socket.iter().flatten().chain(args).map(|arg| (*arg).to_string()).collect(),
        env: ENV.iter().map(|(name, value)| ((*name).to_string(), (*value).to_string())).collect(),
        timeout_ms: Some(TIMEOUT_MS),
        ..Run::default()
    };
    let done = process.run(Caller::default(), request).await?;
    Ok((done.code == Some(0)).then_some(done.stdout))
}

fn socket_of(env: &BTreeMap<String, String>) -> Option<&str> {
    env.get("TMUX").and_then(|value| socket_from_env(value))
}

fn may_be_in_tmux(chain: &Chain) -> bool {
    !chain.pids.is_empty() && (chain.tmux.is_some() || socket_of(&chain.env).is_some())
}

fn below_tmux(chain: &Chain) -> impl Iterator<Item = u32> {
    let server = chain.tmux.as_ref().map(|server| server.pid);
    chain.pids.iter().copied().take_while(move |pid| Some(*pid) != server)
}

async fn chain_of(process: &dyn Process, client: &Client) -> Option<Chain> {
    let found = host::info(process, client.pid).await?;
    let tty = client.tty.clone().or_else(|| found.tty.clone());
    let mut chain = Chain { pids: vec![found.pid], env: found.env.clone(), tty, ..Chain::default() };
    host::extend(process, &found, &mut chain).await;
    Some(chain)
}

#[derive(Debug, Clone)]
pub struct Target {
    program: String,
    socket: Option<String>,
    pane: Pane,
}

impl Target {
    pub fn program(&self) -> &str {
        &self.program
    }

    pub fn id(&self) -> &str {
        &self.pane.pane
    }

    pub fn args<'a>(&'a self, args: &[&'a str]) -> Vec<&'a str> {
        let socket = self.socket.as_deref().map(|socket| ["-S", socket]);
        socket.into_iter().flatten().chain(args.iter().copied()).collect()
    }

    pub async fn select(&self, process: &dyn Process) -> bool {
        let args = ["select-window", "-t", &self.pane.window, ";", "select-pane", "-t", &self.pane.pane];
        matches!(run(process, &self.program, self.socket.as_deref(), &args).await, Ok(Some(_)))
    }
}

#[derive(Debug)]
struct Terminal {
    chain: Chain,
    owner: Option<u32>,
    targets: Vec<Target>,
}

impl Terminal {
    fn is_open(&self, open: &[Candidate]) -> bool {
        let apps = apps_of_env(&self.chain.env);
        open.iter().any(|window| self.chain.pids.contains(&window.pid) || apps.contains(&window.app))
    }

    fn shows(&self, pid: u32, app: &str) -> bool {
        match self.owner {
            Some(owner) => owner == pid,
            None => self.chain.pids.contains(&pid) || (app == orca::APP && apps_of_env(&self.chain.env) == [orca::APP]),
        }
    }
}

enum Place {
    Unknown,
    Apart(u32),
    Inside(Option<Target>, Vec<Client>),
}

struct Search<'a> {
    process: &'a dyn Process,
    windows: &'a dyn Windows,
    recent: &'a Recent,
    now: fn() -> u64,
    jumping: bool,
    open: Option<Vec<Candidate>>,
}

impl Search<'_> {
    async fn open(&mut self) -> &[Candidate] {
        if self.open.is_none() {
            self.open = Some(matching::candidates(self.windows).await);
        }
        self.open.as_deref().unwrap_or_default()
    }

    async fn listing(&self, chain: &Chain) -> Option<Listing> {
        let socket = socket_of(&chain.env);
        let mut told = self.recent.get(socket, (self.now)()).unwrap_or_default();
        let tried = told.tried.len();
        let running = chain.tmux.as_ref().map(|server| server.path.as_str());
        let running = running.filter(|path| path.starts_with('/') && app_of_path(path) == "tmux");
        for program in running.into_iter().chain(USUAL) {
            told.ask(self.process, program, socket).await;
        }
        if self.jumping && told.listing.is_none() && !told.late {
            let found = self.process.which(Caller::default(), Which { name: "tmux".to_string() }).await;
            if let Some(found) = found.ok().flatten() {
                told.ask(self.process, &found, socket).await;
            }
        }
        if told.tried.len() > tried {
            self.recent.put(socket, (self.now)(), told.clone());
        }
        told.listing
    }

    async fn place(&mut self, chain: &Chain) -> Place {
        let Some(Listing { program, lines }) = self.listing(chain).await else { return Place::Unknown };
        let below: Vec<u32> = below_tmux(chain).collect();
        let pane = find_pane(&lines, chain.tty.as_deref(), &below);
        if pane.is_none() && chain.tmux.is_none() {
            return Place::Unknown;
        }
        if !pane.as_ref().is_some_and(|pane| pane.on_tty) {
            let shell = pane.as_ref().and_then(|pane| pane.pid);
            let open = self.open().await;
            let mut own = below.into_iter().take_while(|pid| Some(*pid) != shell);
            if let Some(owner) = own.find(|pid| open.iter().any(|window| window.pid == *pid)) {
                return Place::Apart(owner);
            }
        }
        let Some(pane) = pane else {
            let Some(session) = popup_session(&chain.env) else { return Place::Unknown };
            return Place::Inside(None, clients(&lines).into_iter().filter(|one| one.session_id == session).collect());
        };
        let clients = clients_of(&lines, if self.jumping { &pane.sessions } else { &pane.showing });
        let socket = socket_of(&chain.env).map(str::to_string);
        Place::Inside(Some(Target { program, socket, pane }), clients)
    }

    async fn terminals(&mut self, target: Option<Target>, clients: Vec<Client>) -> Vec<Terminal> {
        let targets: Vec<Target> = target.into_iter().collect();
        let mut waiting: Vec<_> = clients.into_iter().rev().map(|client| (client, targets.clone())).collect();
        let mut known = BTreeSet::new();
        let mut terminals = Vec::new();
        while let Some((client, mut targets)) = waiting.pop() {
            if !known.insert(client.pid) {
                continue;
            }
            let Some(chain) = chain_of(self.process, &client).await else { continue };
            let place = if chain.tmux.is_some() { Some(self.place(&chain).await) } else { None };
            let owner = match place {
                None => None,
                Some(Place::Apart(owner)) => Some(owner),
                Some(Place::Unknown) => continue,
                Some(Place::Inside(target, clients)) => {
                    targets.extend(target);
                    waiting.extend(clients.into_iter().rev().map(|client| (client, targets.clone())));
                    continue;
                }
            };
            let terminal = Terminal { chain, owner, targets };
            let enough = self.jumping && terminal.is_open(self.open().await);
            terminals.push(terminal);
            if enough {
                break;
            }
        }
        terminals
    }
}

pub async fn pane(process: &dyn Process, windows: &dyn Windows, chain: &Chain) -> Option<Target> {
    if !may_be_in_tmux(chain) {
        return None;
    }
    let recent = Recent::default();
    let mut search = Search { process, windows, recent: &recent, now: || 0, jumping: true, open: None };
    match search.place(chain).await {
        Place::Inside(target, _) => target,
        Place::Unknown | Place::Apart(_) => None,
    }
}

pub async fn follow(process: &dyn Process, windows: &dyn Windows, chain: &mut Chain) -> Vec<Target> {
    if !may_be_in_tmux(chain) {
        return Vec::new();
    }
    let recent = Recent::default();
    let mut search = Search { process, windows, recent: &recent, now: || 0, jumping: true, open: None };
    let Place::Inside(target, clients) = search.place(chain).await else { return Vec::new() };
    let mut terminals = search.terminals(target.clone(), clients).await;
    let open = search.open().await;
    let shown = terminals.iter().position(|one| one.is_open(open));
    let Some(at) = shown.or_else(|| terminals.iter().position(|one| !apps_of_env(&one.chain.env).is_empty())) else {
        return target.into_iter().collect();
    };
    let Terminal { chain: now, targets, .. } = terminals.swap_remove(at);
    let recorded = std::mem::take(&mut chain.pids);
    chain.pids = now.pids;
    if shown.is_none() {
        chain.pids.extend(recorded);
    }
    (chain.env, chain.tty) = (now.env, now.tty.or(chain.tty.take()));
    targets
}

pub async fn watching(
    process: &dyn Process,
    windows: &dyn Windows,
    recent: &Recent,
    chain: &Chain,
    front: (u32, &str),
    now: fn() -> u64,
) -> Option<bool> {
    if !may_be_in_tmux(chain) {
        return None;
    }
    if chain.tmux.is_some() && below_tmux(chain).any(|pid| pid == front.0) {
        return Some(true);
    }
    let mut search = Search { process, windows, recent, now, jumping: false, open: None };
    match search.place(chain).await {
        Place::Unknown => chain.tmux.is_some().then_some(false),
        Place::Apart(owner) => Some(owner == front.0),
        Place::Inside(target, clients) => {
            let terminals = search.terminals(target, clients).await;
            Some(terminals.iter().any(|one| one.shows(front.0, front.1)))
        }
    }
}
