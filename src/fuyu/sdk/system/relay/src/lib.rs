//! `relay/v1`: what `fuyu relay <channel> <args…>` hands in from AI agent hooks.
//!
//! A plugin says which channels of which agent it takes with `listen`. A request that waits
//! comes as `asked` and is answered once with `respond`, bound to the digest of what was shown;
//! a report comes as `told`. Call `pending` at start: what is still waiting comes back.

mod fake;
mod seal;

use std::collections::BTreeMap;

use fuyu_api::service;
use fuyu_system_base::Bytes;
use serde::{Deserialize, Serialize};

pub use fake::FakeRelay;

/// The service name.
pub const SERVICE: &str = "relay/v1";

/// Event names.
pub mod event {
    /// A hook waits for an answer.
    pub const ASKED: &str = "asked";
    /// A hook reported something.
    pub const TOLD: &str = "told";
    /// A request is over before it was answered here.
    pub const GONE: &str = "gone";
    /// Which plugin takes the hooks of an agent may have changed.
    pub const HOLDERS: &str = "holders";
}

/// Failure codes of `respond`.
pub mod code {
    /// Nothing of this id is waiting for this plugin.
    pub const UNKNOWN: &str = "unknown";
    /// The content is not what the digest was made of.
    pub const CHANGED: &str = "changed";
    /// The time to answer ran out.
    pub const LATE: &str = "late";
    /// This agent cannot be answered with `allow` or `deny`; send the bytes it expects.
    pub const UNSUPPORTED: &str = "unsupported";
    /// It was answered already.
    pub const SETTLED: &str = "settled";
    /// The hook is not connected any more, so nobody would get the answer.
    pub const AWAY: &str = "away";
    /// `listen`: another plugin takes this agent's hooks, or the manifest does not name the
    /// agent in `hooks`.
    pub const TAKEN: &str = "taken";
    /// The reply would allow, but the user did not just press the button sealed for exactly this
    /// answer, and this plugin was not chosen to answer for them. The request keeps waiting.
    /// `by_phone`: no paired phone the user ticked asked for just this.
    pub const NOT_USER: &str = "not-user";
    /// `by_phone`: the request is longer than a phone shows, so it is answered at the computer.
    pub const TOO_LONG: &str = "too-long";
    /// `by_phone`: the plugin that holds the request is not the one that came with Fuyu, so it is
    /// answered at the computer.
    pub const NOT_SHIPPED: &str = "not-shipped";
    /// The answer of a phone could not be written down, so it was not given.
    pub const NOT_NOTED: &str = "not-noted";
}

/// Which hooks a plugin takes. The main program names one plugin per agent: of those whose
/// manifest lists the agent in `hooks`, the first installed, or the one the user chose. `listen`
/// of any other fails with [`code::TAKEN`] and is remembered: when the choice changes, what still
/// waits moves over, `gone` to the one that had it and `asked` to the new one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Listen {
    /// Such as `approval` and `status`.
    pub channels: Vec<String>,
    /// The first argument, such as `claudeCode`.
    pub agent: String,
}

impl Listen {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Listen { with_channels => channels: Vec<String>, with_agent => agent: String });

/// A process above the hook.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Ancestor {
    /// Its number.
    pub pid: u32,
    /// The file name of its program.
    pub name: String,
    /// When it started, in the system's own count, as `process/v1` tells it.
    pub started: Option<u64>,
}

impl Ancestor {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Ancestor { with_pid => pid: u32, with_name => name: String, with_started => started: Option<u64> });

/// Whether a plugin may hand in the sessions of an agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Vouch {
    /// Such as `claudeCode`.
    pub agent: String,
    /// The plugin that wants to speak for it.
    pub plugin: String,
}

impl Vouch {
    pub const fn new(agent: String, plugin: String) -> Self {
        Self { agent, plugin }
    }
}

/// A hook that waits for an answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Asked {
    /// Random, made by the hook's process and kept across reconnects.
    pub id: String,
    /// The channel.
    pub channel: String,
    /// The arguments after the channel.
    pub args: Vec<String>,
    /// The hook's input, as text.
    pub body: String,
    /// Where the agent runs.
    pub cwd: String,
    /// The few environment variables the relay keeps.
    pub env: BTreeMap<String, String>,
    /// The processes above the hook, the nearest first.
    pub ancestors: Vec<Ancestor>,
    /// When it came.
    pub arrived_ms: u64,
    /// After this the agent asks the user itself.
    pub deadline_ms: u64,
    /// Send it back with the answer.
    pub digest: String,
}

impl Asked {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Asked {
    with_id => id: String,
    with_channel => channel: String,
    with_args => args: Vec<String>,
    with_body => body: String,
    with_cwd => cwd: String,
    with_env => env: BTreeMap<String, String>,
    with_ancestors => ancestors: Vec<Ancestor>,
    with_arrived_ms => arrived_ms: u64,
    with_deadline_ms => deadline_ms: u64,
    with_digest => digest: String,
});

/// A hook that only reports.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Told {
    /// The channel.
    pub channel: String,
    /// The arguments after the channel.
    pub args: Vec<String>,
    /// The hook's input, as text.
    pub body: String,
    /// Where the agent runs.
    pub cwd: String,
    /// The few environment variables the relay keeps.
    pub env: BTreeMap<String, String>,
    /// The processes above the hook, the nearest first.
    pub ancestors: Vec<Ancestor>,
    /// When it came, or 0 when it came while Fuyu was closed.
    pub arrived_ms: u64,
}

impl Told {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Told {
    with_channel => channel: String,
    with_args => args: Vec<String>,
    with_body => body: String,
    with_cwd => cwd: String,
    with_env => env: BTreeMap<String, String>,
    with_ancestors => ancestors: Vec<Ancestor>,
    with_arrived_ms => arrived_ms: u64,
});

/// Nobody waits for this request any more.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Gone {
    /// The request.
    pub id: String,
}

impl Gone {
    pub const fn new(id: String) -> Self {
        Self { id }
    }
}

/// What to tell the agent. Everything but `HandBack`, `Silent` and `Deny` counts as allowing, and is taken
/// only when the user pressed the button that carries [`Respond::seal`] of this very answer, or
/// when the plugin is the one the user chose to answer for them. It is also taken once after
/// [`Relay::by_press`]. `Allow`, and only that, is also taken after [`Relay::by_phone`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reply {
    /// Let the agent ask the user itself: for a card the user saw. Some agents then ask even when
    /// they would have gone on without asking.
    #[default]
    HandBack,
    /// Say nothing, as if the hook were not installed: the agent follows its own rules. For a
    /// request that never became a card, such as while approving on the island is switched off.
    Silent,
    /// Allow this one; Fuyu writes it the way the agent reads it.
    Allow,
    /// Refuse, with the reason the agent is told.
    Deny(Option<String>),
    /// What the hook prints, when the plugin writes the agent's reply itself.
    Answer(String),
}

impl Reply {
    /// Whether the agent gets a go-ahead.
    pub fn allows(&self) -> bool {
        !matches!(self, Self::HandBack | Self::Silent | Self::Deny(_))
    }
}

/// The answer to one request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Respond {
    /// The request.
    pub id: String,
    /// The digest that came with it.
    pub digest: String,
    /// The answer.
    pub reply: Reply,
}

impl Respond {
    pub const fn new(id: String, digest: String, reply: Reply) -> Self {
        Self { id, digest, reply }
    }
}

fuyu_api::setters!(Respond { with_digest => digest: String, with_reply => reply: Reply });

/// The longest request a phone may allow, in bytes.
pub const LONGEST_BY_PHONE: usize = 60_000;

/// Numbers for phones stay below this.
pub const NUMBERS_BELOW: u64 = 1_000_000_000_000;

/// A phone that is paired.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Phone {
    /// Its lasting public key, 65 bytes. Another key is another phone.
    pub public: Bytes,
    /// What it calls itself.
    pub name: String,
}

impl Phone {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Phone { with_public => public: Bytes, with_name => name: String });

/// One request, by its content.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Shown {
    /// The request.
    pub id: String,
    /// The digest that came with it.
    pub digest: String,
}

impl Shown {
    pub const fn new(id: String, digest: String) -> Self {
        Self { id, digest }
    }
}

fuyu_api::setters!(Shown { with_id => id: String, with_digest => digest: String });

/// The arguments of a hook command, such as `approval claudeCode`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HookLine {
    /// What follows `fuyu relay`.
    pub args: Vec<String>,
}

impl HookLine {
    pub const fn new(args: Vec<String>) -> Self {
        Self { args }
    }
}

/// A command line to put into an agent's configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HookCommand {
    /// The command.
    pub command: String,
    /// It is written for Git Bash, so the hook must say to run it with bash.
    pub bash: bool,
}

impl HookCommand {
    pub const fn new(command: String, bash: bool) -> Self {
        Self { command, bash }
    }
}

/// The relay program hooks start.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Program {
    /// Its full path with forward slashes; every hook command of Fuyu contains it.
    pub path: String,
    /// Whether the file is there.
    pub installed: bool,
}

impl Program {
    pub const fn new(path: String, installed: bool) -> Self {
        Self { path, installed }
    }
}

service! {
    /// Requests and reports of AI agent hooks.
    pub trait Relay as RelayV1 = "relay/v1" {
        /// Take the hooks of one agent.
        async fn listen(Listen) -> ();
        /// The requests still waiting for this plugin.
        async fn pending(()) -> Vec<Asked>;
        /// Answer one request.
        async fn respond(Respond) -> ();
        /// The command line of one hook.
        async fn hook_line(HookLine) -> HookCommand;
        /// The relay program.
        async fn program(()) -> Program;
        /// Whether `plugin` may speak for `agent`, by the same choice as [`Listen`]: true when no
        /// plugin takes the agent's hooks or `plugin` is the one that does. A refusal is recorded
        /// for the calling plugin.
        async fn vouch(Vouch) -> bool;
        /// Whether `plugin` is the one that takes the agent's hooks. Unlike [`Relay::vouch`] it is
        /// false while no plugin does: ask this before acting on what only the holder of the hooks
        /// can have.
        async fn holds(Vouch) -> bool;
        /// The phones that are paired now, all of them. Only for the phone remote that came with
        /// Fuyu, when nobody else set it off. The user ticks at the computer which of them may
        /// allow; a phone left out here loses its tick.
        async fn phones(Vec<Phone>) -> ();
        /// The number a phone answers this request by. Only for the phone remote that came with
        /// Fuyu. The same request keeps its number until Fuyu is started again.
        async fn number(Shown) -> u64;
        /// Whether this very call was set off by the phone remote that came with Fuyu calling the
        /// plugin that asks, and by nobody else. Ask it inside the call that came in.
        async fn is_phone(()) -> bool;
        /// Let the plugin that holds this request answer it once with [`Reply::Allow`], within ten
        /// seconds. It takes a tap the main program itself read from a ticked phone, and the calls
        /// have to come one after the other: the phone remote, the plugin that lists the requests,
        /// then the plugin that holds it. The answer is the name of the phone.
        async fn by_phone(Shown) -> String;
        /// Let the plugin that holds this request answer it once, within ten seconds, because the
        /// user just pressed a button that carries [`Shown::seal`]. Only for the plugin that the
        /// holder is `part_of`, straight from the press. It fails with [`code::NOT_USER`]
        /// otherwise.
        async fn by_press(Shown) -> ();
        /// A hook waits for an answer.
        event asked -> Asked;
        /// A hook reported something.
        event told -> Told;
        /// A request is over before it was answered here.
        event gone -> Gone;
        /// Which plugin takes the hooks of an agent may have changed: ask [`Relay::vouch`] again.
        event holders -> ();
    }
}
