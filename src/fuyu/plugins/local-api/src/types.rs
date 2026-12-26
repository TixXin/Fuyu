use std::collections::BTreeMap;

use fuyu_contracts_plugins::commands::Plugin as InstalledPlugin;
use fuyu_system_base::timer::Due;
use fuyu_system_data::fs::KnownDirs;
use fuyu_system_net::http_server::{Gone, Request};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::activities::ActivityStore;
use crate::ask::AskStore;
use crate::config::{ConfigPaths, LocalApiConfig};
use crate::external_agents::ExternalAgentsStore;
use crate::mcp_config::{self, McpClient, McpSetup};
use crate::notify::Senders;
use crate::old::ImportedLegacy;
use crate::switches::FeatureRoster;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CopyKind {
    Url,
    Token,
    Command,
    Example,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Feedback {
    UrlCopied,
    TokenCopied,
    CommandCopied,
    ExampleCopied,
    TokenReset,
    TokenCopyOutdated(String),
    McpUpdated(McpClient),
    McpRemoved(McpClient),
    Failed(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ListenPhase {
    #[default]
    Starting,
    Running,
    Failed(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerMount {
    pub port: u16,
    pub url: String,
    pub host_token: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BootData {
    pub known_dirs: KnownDirs,
    pub raw_config: Option<String>,
    pub legacy: Option<ImportedLegacy>,
    pub plugins: Vec<InstalledPlugin>,
    pub program_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparedChangeMsg {
    pub entry_id: String,
    pub action: String,
    pub source: String,
    pub name: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpClientStatusMsg {
    pub client: McpClient,
    pub config_path: String,
    pub detected: bool,
    pub state: mcp_config::McpState,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpSetupMsg {
    pub command: Option<String>,
    pub clients: Vec<McpClientStatusMsg>,
}

impl From<McpSetup> for McpSetupMsg {
    fn from(setup: McpSetup) -> Self {
        Self {
            command: setup.command,
            clients: setup
                .clients
                .into_iter()
                .map(|item| McpClientStatusMsg {
                    client: item.client,
                    config_path: item.config_path,
                    detected: item.detected,
                    state: item.state,
                })
                .collect(),
        }
    }
}

impl From<McpSetupMsg> for McpSetup {
    fn from(msg: McpSetupMsg) -> Self {
        Self {
            command: msg.command,
            clients: msg
                .clients
                .into_iter()
                .map(|item| mcp_config::McpClientStatus {
                    client: item.client,
                    config_path: item.config_path,
                    detected: item.detected,
                    state: item.state,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Act {
    Booted(Box<BootData>),
    ServerMounted(Result<ServerMount, String>),
    StartupSaved {
        saved: Result<Option<String>, String>,
        pending: Vec<Request>,
    },
    PendingLoaded(Vec<Request>),
    HttpRequest(Request),
    HttpGone(Gone),
    RouteAnswered {
        request_id: u64,
        outcome: Result<(u16, Value), (u16, String)>,
    },
    ClipboardPrepared {
        request_id: u64,
        outcome: Result<PreparedChangeMsg, (u16, String)>,
    },
    CommandsChanged,
    PluginsUpdated(Vec<InstalledPlugin>),
    HarnessWanted,
    TimerDue(Due),
    McpInspected(McpSetupMsg),
    McpChanged {
        client: McpClient,
        installed: bool,
        outcome: Result<McpSetupMsg, String>,
    },
    TokenRegenerated(Result<(String, Option<String>), String>),
    ClipboardCopied {
        kind: CopyKind,
        outcome: Result<(), String>,
    },
    Revealed(Result<(), String>),
    RetryStart,
    OpenManage,
    OpenFeatureSettings {
        plugin: String,
    },
    CopyUrl,
    CopyToken,
    CopyCommand,
    CopyExample,
    RevealConfig,
    RegenerateToken,
    RefreshMcp,
    InstallMcp {
        client: McpClient,
    },
    RemoveMcp {
        client: McpClient,
    },
    PressActivity {
        id: String,
        button: String,
    },
    RemoveActivity {
        id: String,
    },
    DraftReply {
        id: u64,
    },
    AnswerAsk {
        id: u64,
        option: Option<String>,
    },
    SubmitAskReply {
        id: u64,
    },
    AllowCallerAlways {
        id: u64,
    },
    DeclineAsk {
        id: u64,
    },
    DismissAsk {
        id: u64,
    },
    ToggleMuteSender {
        source: String,
    },
    ForgetCaller {
        caller: String,
    },
    TogglePluginTool {
        key: String,
        official: bool,
    },
    ToastGone,
}

#[derive(Default)]
pub struct Runtime {
    pub booted: bool,
    pub phase: ListenPhase,
    pub known_dirs: KnownDirs,
    pub paths: ConfigPaths,
    pub config: LocalApiConfig,
    pub outdated_copy: Option<String>,
    pub listening_port: Option<u16>,
    pub host_token_active: bool,
    pub renewing: bool,
    pub seen: crate::kept::Seen,
    pub program_path: Option<String>,
    pub mcp_setup: McpSetup,
    pub features: FeatureRoster,
    pub senders: Senders,
    pub activities: ActivityStore,
    pub asks: AskStore,
    pub external_agents: ExternalAgentsStore,
    pub raw_plugin_tools: Vec<Value>,
    pub draft_replies: BTreeMap<u64, String>,
    pub scheduled_timer_ms: Option<u64>,
    pub feedback: Option<Feedback>,
}
