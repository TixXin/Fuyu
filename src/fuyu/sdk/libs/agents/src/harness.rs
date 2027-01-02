use std::{future::Future, sync::Arc};

use fuyu_plugin::{Movable, Texts};
use fuyu_system_data::fs::Fs;
use fuyu_system_relay::Relay;

use crate::{
    card::Verdict,
    files::Found,
    hook::Body,
    scan::{Chat, Recorded},
};

/// What an agent's desktop app records about one CLI session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Desktop {
    /// The address that opens this conversation in the desktop app; empty when there is none.
    pub link: String,
    /// The CLI session id of the conversation in the desktop app that spawned this one; empty when
    /// it stands on its own.
    pub parent_id: String,
    /// What the desktop app calls it; empty when it does not say.
    pub title: String,
}

/// 检查或写入钩子需要的上下文。
#[non_exhaustive]
pub struct HookContext {
    pub fs: Arc<dyn Fs>,
    pub relay: Arc<dyn Relay>,
    pub path: String,
    pub program: String,
}

impl HookContext {
    pub fn new(fs: Arc<dyn Fs>, relay: Arc<dyn Relay>, path: String, program: String) -> Self {
        Self { fs, relay, path, program }
    }
}

/// 移除钩子。kept 是安装时留下的恢复信息。
#[non_exhaustive]
pub struct Uninstall {
    pub fs: Arc<dyn Fs>,
    pub path: String,
    pub program: String,
    pub kept: Vec<String>,
}

impl Uninstall {
    pub fn new(fs: Arc<dyn Fs>, path: String, program: String, kept: Vec<String>) -> Self {
        Self { fs, path, program, kept }
    }
}

/// What the record of a conversation says of it; what is empty is not known.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Known {
    /// The name the user or the agent gave it.
    pub title: String,
    /// What people call its model, with its effort after ` · ` when the part that was read says it.
    pub model: String,
    /// The tokens its context holds; 0 when not known.
    pub context_used: u64,
    /// The tokens its context has room for; 0 when not known.
    pub context_window: u64,
    /// How many tokens a second its latest answers came at; 0 when not known.
    pub speed: u32,
}

/// What the agent keeps of a helper that runs under a conversation.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Helper {
    /// What it was sent to do, in a few words; empty when not known.
    pub title: String,
    /// It has finished its work.
    pub over: bool,
}

/// What differs from one agent to the next. [`Desk`](crate::Desk) does the rest.
pub trait Harness: Default + 'static {
    /// The agent's name in `relay/v1` and in the manifest's `hooks`.
    const AGENT: &'static str;
    /// The relay channels its hooks use.
    const CHANNELS: &'static [&'static str];
    /// The environment variable that moves its configuration folder.
    const CONFIG_ENV: &'static str;
    /// Its name in the old Fuyu's file of chosen configuration folders, when it was in there.
    const OLD_FOLDER: Option<&'static str> = None;
    /// The words of the plugin.
    const TEXT: Texts;
    /// The agent skips hooks until the user trusts them: the page says so until one has called.
    const TRUST_NOTE: bool = false;
    /// A tool result can arrive after the turn ended and must not reopen it.
    const LATE_RESULTS: bool = false;
    /// The request says in its `description` why the agent asks.
    const SHOWS_REASON: bool = false;
    /// The agent rewrites the file with the hooks itself: look at it again when a session starts.
    const REWRITES_CONFIG: bool = false;
    /// Its desktop app has a link to a conversation: [`Harness::desktop`] is asked for it.
    const LINKS: bool = false;
    /// Hooks carry an `agent_id` for subagents that run under the parent session.
    const SUBAGENTS: bool = false;
    /// Its record says more of a conversation than its hooks: [`Harness::known`] is asked for it.
    const KNOWS: bool = false;
    /// Its permission requests are answered on a card. Without it a session only says that it waits.
    const APPROVES: bool = true;
    /// The folder under [`Harness::folder`] that holds what it records of its conversations; empty
    /// reads none.
    const RECORDS: &'static str = "";
    /// Its records are read again whenever they change. Without it they are read when the plugin
    /// starts, for what its hooks never said.
    const FOLLOWS: bool = true;
    /// The agents of a plugin that takes more than one; empty is [`Harness::AGENT`] alone. Such a
    /// plugin gets several paths from [`Harness::path`] in one text and reads its records when the
    /// page is shown.
    const AGENTS: &'static [&'static str] = &[];
    /// Environment variables besides [`Harness::CONFIG_ENV`] that move a configuration folder.
    const MORE_ENVS: &'static [&'static str] = &[];
    /// Folder settings besides `configDir`.
    const MORE_SETTINGS: &'static [&'static str] = &[];
    /// Its permission requests are answered with what a script of the plugin reads:
    /// `{"reply":"once"|"reject","message"?}` or `{"answers":[[…]]}`.
    const OWN_ANSWERS: bool = false;

    /// What people call one of [`Harness::AGENTS`], or [`Harness::AGENT`].
    fn name(agent: &str) -> &'static str;

    /// What the record of a conversation says of it: its name, model and how full its context is.
    fn known(fs: Arc<dyn Fs>, record: String) -> impl Future<Output = Known> + Movable + 'static {
        drop((fs, record));
        std::future::ready(Known::default())
    }

    /// What the agent's desktop app calls the conversation at `link` now; empty when it does not say.
    fn called(fs: Arc<dyn Fs>, link: String) -> impl Future<Output = String> + Movable + 'static {
        drop((fs, link));
        std::future::ready(String::new())
    }

    /// What the agent keeps of the helper `id` under the conversation that `record` holds; `None` when
    /// it keeps nothing. Asked for its name, and when its end may have been missed; `ended` says that
    /// only the name is wanted.
    fn helper(fs: Arc<dyn Fs>, record: String, id: String, ended: bool) -> impl Future<Output = Option<Helper>> + Movable + 'static {
        drop((fs, record, id, ended));
        std::future::ready(None)
    }

    /// What the hook prints for this answer, for an agent Fuyu does not know how to answer; its own
    /// way is used when this gives nothing. [`like_claude`](crate::like_claude) writes it for the
    /// agents that read what Claude Code reads.
    fn answer(body: &Body, verdict: Verdict, message: &str) -> Option<String> {
        let _ = (body, verdict, message);
        None
    }

    /// What one hook call said, in the names Claude Code uses.
    fn body(text: &str) -> Option<Body> {
        Body::read(text)
    }

    /// The configuration folder, from the chosen one, the environment's and the home.
    fn folder(configured: &str, from_env: &str, home: &str) -> String {
        let _ = (configured, from_env, home);
        String::new()
    }

    /// The conversations kept under the configuration folder.
    fn chats(fs: Arc<dyn Fs>, folder: String) -> impl Future<Output = Vec<Chat>> + Movable + 'static {
        drop((fs, folder));
        std::future::ready(Vec::new())
    }

    /// What one of them says now.
    fn record(fs: Arc<dyn Fs>, chat: Chat) -> impl Future<Output = Option<Recorded>> + Movable + 'static {
        drop((fs, chat));
        std::future::ready(None)
    }

    /// The address that opens this conversation in the agent's desktop app, looked for in what
    /// the app wrote since `since_ms`; empty when it is not one of the app's.
    fn link(fs: Arc<dyn Fs>, session: String, since_ms: u64) -> impl Future<Output = String> + Movable + 'static {
        drop((fs, session, since_ms));
        std::future::ready(String::new())
    }

    /// What the agent's desktop app wrote about `session` since `since_ms`.
    fn desktop(fs: Arc<dyn Fs>, session: String, since_ms: u64) -> impl Future<Output = Desktop> + Movable + 'static {
        async move {
            Desktop {
                link: Self::link(fs, session, since_ms).await,
                ..Desktop::default()
            }
        }
    }

    /// The file the hooks go into, from the chosen folder, the environment's and the home.
    fn path(configured: &str, from_env: &str, home: &str) -> String;

    /// What that file says about the hooks now.
    fn check(context: HookContext) -> impl Future<Output = Found> + Movable + 'static;

    /// Writes the hooks. Returns what it took out that [`Harness::uninstall`] has to give back and
    /// the undo of `fs/v1` cannot.
    fn install(context: HookContext) -> impl Future<Output = Result<Vec<String>, String>> + Movable + 'static;

    /// Takes the hooks out again and gives back what [`Harness::install`] returned.
    fn uninstall(context: Uninstall) -> impl Future<Output = Result<(), String>> + Movable + 'static;
}
