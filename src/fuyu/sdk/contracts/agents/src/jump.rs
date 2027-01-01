//! `terminals/v1`: go to where an agent session runs, its terminal tab, editor window or desktop
//! app. The terminals plugin provides it.

use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "terminals/v1";

/// The longest id a desktop app link takes from a session.
const MAX_LINK_ID: usize = 128;

/// The environment variables of an agent that tell where it runs.
pub const ENV: [&str; 9] = [
    "ORCA_AGENT_SESSION_ID",
    "ORCA_PANE_KEY",
    "ORCA_TERMINAL_HANDLE",
    "TERM_PROGRAM",
    "TMUX",
    "VSCODE_GIT_ASKPASS_NODE",
    "WEZTERM_EXECUTABLE",
    "WEZTERM_PANE",
    "WT_SESSION",
];

/// A process above the hook of an agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Proc {
    /// Its number.
    pub pid: u32,
    /// The file name of its program.
    pub name: String,
    /// When it started, in the system's own count, as `process/v1` tells it.
    pub started: Option<u64>,
}

impl Proc {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Proc { with_pid => pid: u32, with_name => name: String, with_started => started: Option<u64> });

/// What the hooks of a session tell about where it runs. A harness plugin keeps the latest one
/// with the session and hands it back to jump there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Host {
    /// The processes above the hook, the nearest first.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub processes: Vec<Proc>,
    /// The variables of [`ENV`] the agent has.
    pub env: BTreeMap<String, String>,
}

impl Host {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Host { with_processes => processes: Vec<Proc>, with_env => env: BTreeMap<String, String> });

impl Host {
    /// Whether nothing is known.
    pub fn is_empty(&self) -> bool {
        self.processes.is_empty() && self.env.is_empty()
    }
}

/// The session to go to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Goto {
    /// Such as `claudeCode`, as hooks name it.
    pub agent: String,
    /// The agent's id of the conversation.
    pub session: String,
    /// The folder it works in.
    pub folder: String,
    /// The title shown for it; tabs and windows are looked for by it.
    pub title: String,
    /// The end of what the agent said last, to tell apart chats that share a title.
    pub reply: String,
    /// Where it runs. Ignored for a remote session.
    pub host: Host,
    /// It runs on another computer: only the local window connected to it can be found, by title
    /// and folder.
    pub remote: bool,
    /// The address that opens this very conversation in its desktop app; see
    /// [`claude_desktop_link`], [`cursor_link`] and [`workbuddy_link`].
    pub link: String,
    /// The programs the agent's desktop app runs as, the most likely first, used when nothing else
    /// tells where the session is. Empty takes what the terminals plugin knows of the agent.
    pub apps: Vec<String>,
}

impl Goto {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Goto {
    with_agent => agent: String,
    with_session => session: String,
    with_folder => folder: String,
    with_title => title: String,
    with_reply => reply: String,
    with_host => host: Host,
    with_remote => remote: bool,
    with_link => link: String,
    with_apps => apps: Vec<String>,
});

/// How close a jump came.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Reach {
    /// Nothing came forward.
    #[default]
    Nowhere,
    /// The window of its program; the user has to pick the session there.
    Window,
    /// The very tab, pane or conversation.
    Session,
    #[serde(other)]
    Unknown,
}

/// Why a jump fell short.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Why {
    /// The processes of the session are gone; it was probably closed.
    Ended,
    /// The desktop app is not running.
    NotRunning,
    /// The desktop app sits in the tray and could not be brought out.
    Hidden,
    /// The system refused to bring the window forward.
    Refused,
    #[serde(other)]
    Unknown,
}

/// Where a jump ended up.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Landed {
    /// How close it came.
    pub reach: Reach,
    /// The name of the program that came forward, such as `Windows Terminal`; empty when unknown.
    pub app: String,
    /// Set when the jump fell short and the reason is known. With [`Reach::Nowhere`] it says why
    /// nothing came forward; [`Why::Refused`] also comes with a reach, when the window was found
    /// but the system kept it behind.
    pub why: Option<Why>,
    /// The editor that came forward and lacks the Fuyu extension, so its terminal could not be
    /// shown; empty otherwise.
    pub extension: String,
}

impl Landed {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Landed {
    with_reach => reach: Reach,
    with_app => app: String,
    with_why => why: Option<Why>,
    with_extension => extension: String,
});

/// A way words can be typed where a session runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Wire {
    /// Its tmux pane.
    Tmux,
    /// Its WezTerm pane.
    Wezterm,
    /// Its editor terminal, through the Fuyu extension.
    Editor,
    #[serde(other)]
    Unknown,
}

/// Whether words can be typed where a session runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Line {
    /// The way there; none when nothing reaches it.
    pub wire: Option<Wire>,
    /// A program of the session still runs on this computer.
    pub alive: bool,
    /// The editor it runs in lacks the Fuyu extension, which would be the way there.
    pub needs_extension: bool,
}

impl Line {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Line {
    with_wire => wire: Option<Wire>,
    with_alive => alive: bool,
    with_needs_extension => needs_extension: bool,
});

/// Words to type into a session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Words {
    /// The session.
    pub goto: Goto,
    /// Typed as it is and followed by Enter; lines are separated by `\n`, and there are no other
    /// control characters but tabs.
    pub text: String,
}

impl Words {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Words { with_goto => goto: Goto, with_text => text: String });

/// Sessions to look at.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Sessions {
    /// As they would be jumped to.
    pub sessions: Vec<Goto>,
}

impl Sessions {
    pub const fn new(sessions: Vec<Goto>) -> Self {
        Self { sessions }
    }
}

service! {
    /// Going to where agent sessions run.
    pub trait Terminals as TerminalsV1 = "terminals/v1" {
        /// Bring the session to the front. Call it for something the user just did.
        async fn jump(Goto) -> Landed;
        /// The ids of those sessions whose window is in front right now.
        async fn in_front(Sessions) -> Vec<String>, items;
        /// The number, as `windows/v1` counts, of the window the session runs in; none when it is not
        /// certain, such as one of several alike terminal windows, a remote session or an ended one.
        /// Nothing comes forward.
        async fn window(Goto) -> Option<u64>;
        /// Whether words can be typed where the session runs.
        async fn line(Goto) -> Line;
        /// Type the words there and press Enter. Answers the way they took, none when they did
        /// not arrive. Call it for something the user just did, and not for a session that waits
        /// for an answer or an approval.
        async fn type_words(Words) -> Option<Wire>;
        /// Press Escape there. Answers the way it took, none when it did not arrive.
        async fn escape(Goto) -> Option<Wire>;
    }
}

fn plain_id(id: &str) -> bool {
    (1..=MAX_LINK_ID).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The link to a Code session of the Claude desktop app by its `local_…` id; none for an id that
/// could change the address.
pub fn claude_desktop_link(local_id: &str) -> Option<String> {
    let rest = local_id.strip_prefix("local_")?;
    (plain_id(rest) && rest.len() <= 64).then(|| format!("claude://claude.ai/epitaxy/{local_id}"))
}

/// The link to a conversation of Cursor.
pub fn cursor_link(session: &str) -> Option<String> {
    plain_id(session).then(|| format!("cursor://anysphere.cursor-deeplink/agent?id={session}"))
}

/// The link to a chat of WorkBuddy; `scheme` is `workbuddy` or `workbuddy-ai`, by the edition
/// that holds the session.
pub fn workbuddy_link(scheme: &str, session: &str) -> Option<String> {
    let known = matches!(scheme, "workbuddy" | "workbuddy-ai");
    (known && plain_id(session)).then(|| format!("{scheme}://chat/{session}"))
}

/// For tests of plugins that jump: it records what was asked and answers what the test set.
#[derive(Default)]
pub struct FakeTerminals {
    held: Mutex<Held>,
}

#[derive(Default)]
struct Held {
    jumped: Vec<Goto>,
    answer: Landed,
    front: Vec<String>,
    window: Option<u64>,
    line: Line,
    typed: Vec<Words>,
    escaped: Vec<Goto>,
    refuses: bool,
}

impl FakeTerminals {
    /// Every jump asked for so far.
    pub fn jumped(&self) -> Vec<Goto> {
        self.lock().jumped.clone()
    }

    /// What every jump answers from here on.
    pub fn answer(&self, landed: Landed) {
        self.lock().answer = landed;
    }

    /// The sessions that are in front from here on.
    pub fn set_front(&self, sessions: Vec<String>) {
        self.lock().front = sessions;
    }

    /// The window every session is in from here on.
    pub fn set_window(&self, window: Option<u64>) {
        self.lock().window = window;
    }

    /// What [`Terminals::line`] answers from here on; typing and Escape take its way.
    pub fn set_line(&self, line: Line) {
        self.lock().line = line;
    }

    /// Typing and Escape do not arrive from here on, though the way is told.
    pub fn refuse_words(&self) {
        self.lock().refuses = true;
    }

    /// Everything asked to be typed.
    pub fn typed(&self) -> Vec<Words> {
        self.lock().typed.clone()
    }

    /// Every Escape asked for.
    pub fn escaped(&self) -> Vec<Goto> {
        self.lock().escaped.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Terminals for FakeTerminals {
    fn jump(&self, _caller: Caller, request: Goto) -> BoxFuture<'_, Result<Landed, Failure>> {
        let mut held = self.lock();
        held.jumped.push(request);
        let answer = held.answer.clone();
        Box::pin(async move { Ok(answer) })
    }

    fn in_front(&self, _caller: Caller, request: Sessions) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        let front = self.lock().front.clone();
        let asked = request.sessions.into_iter().map(|one| one.session);
        let answer: Vec<String> = asked.filter(|id| front.contains(id)).collect();
        Box::pin(async move { Ok(answer) })
    }

    fn window(&self, _caller: Caller, _request: Goto) -> BoxFuture<'_, Result<Option<u64>, Failure>> {
        let window = self.lock().window;
        Box::pin(async move { Ok(window) })
    }

    fn line(&self, _caller: Caller, _request: Goto) -> BoxFuture<'_, Result<Line, Failure>> {
        let line = self.lock().line.clone();
        Box::pin(async move { Ok(line) })
    }

    fn type_words(&self, _caller: Caller, request: Words) -> BoxFuture<'_, Result<Option<Wire>, Failure>> {
        let mut held = self.lock();
        held.typed.push(request);
        let wire = held.line.wire.filter(|_| !held.refuses);
        Box::pin(async move { Ok(wire) })
    }

    fn escape(&self, _caller: Caller, request: Goto) -> BoxFuture<'_, Result<Option<Wire>, Failure>> {
        let mut held = self.lock();
        held.escaped.push(request);
        let wire = held.line.wire.filter(|_| !held.refuses);
        Box::pin(async move { Ok(wire) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_link_is_only_made_from_an_id_that_cannot_change_it() {
        assert_eq!(
            claude_desktop_link("local_c53b7eb2-ce7e-4775-8be7-2987158d3f19").as_deref(),
            Some("claude://claude.ai/epitaxy/local_c53b7eb2-ce7e-4775-8be7-2987158d3f19")
        );
        assert_eq!(
            cursor_link("c728c934-d1a8-4404-b510-ff4e9dbe6797").as_deref(),
            Some("cursor://anysphere.cursor-deeplink/agent?id=c728c934-d1a8-4404-b510-ff4e9dbe6797")
        );
        assert_eq!(workbuddy_link("workbuddy-ai", "ac1de220-1ff3").as_deref(), Some("workbuddy-ai://chat/ac1de220-1ff3"));
        let long = "a".repeat(MAX_LINK_ID + 1);
        for id in ["", "a&b", "../x", "a b", "a?x=1", "id#frag", "ä", long.as_str()] {
            assert_eq!(cursor_link(id), None, "{id}");
            assert_eq!(workbuddy_link("workbuddy", id), None, "{id}");
            assert_eq!(claude_desktop_link(&format!("local_{id}")), None, "{id}");
        }
        assert_eq!(claude_desktop_link("c53b7eb2"), None);
        assert_eq!(claude_desktop_link(&format!("local_{}", "a".repeat(65))), None);
        assert_eq!(workbuddy_link("file", "a"), None);
    }
}
