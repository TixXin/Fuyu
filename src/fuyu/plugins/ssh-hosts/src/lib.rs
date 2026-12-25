pub mod hosts;
pub mod old;
pub mod page;
pub mod proxy;
pub mod services;
mod settings;
pub mod ssh_config;
pub mod tunnel;
mod upkeep;

use std::collections::{BTreeMap, BTreeSet};

use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Row, Surface, Texts, Watch};
use fuyu_system_base::timer::{After, Due, TURN_BYTES, TimerV1};
use fuyu_system_data::fs::{Changed as FsChanged, Watch as FsWatch};
use fuyu_system_machine::process::Output;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::hosts::{HostBook, HostProblem, format_custom_address};
use crate::old::{ImportedOld, OldProblem};
use crate::page::tunnel_port_key;
use crate::proxy::LocalProxy;
use crate::services::DiskV1;
use crate::tunnel::{
    LiveState, PortCheckProblem, PortQuestion, STABLE_MS, TunnelBook, TunnelProblem, TunnelRuntime,
    backoff_ms, export_line, summarize_tunnel_exit,
};
use crate::upkeep::{edit_on_surfaces, retry_timer_id};

pub const MAIN_PAGE: &str = "main";
pub const SETTINGS_PAGE: &str = "manage";
pub const LIST_ID: &str = "hosts";
pub const PROXY_TIMER: &str = "proxy-watch";
pub(crate) const RETRY_PREFIX: &str = "retry:";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ViewTab {
    #[default]
    All,
    Hosts,
    Tunnels,
}

impl ViewTab {
    pub fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Hosts => "hosts",
            Self::Tunnels => "tunnels",
        }
    }

    pub fn from_id(raw: &str) -> Self {
        match raw {
            "hosts" => Self::Hosts,
            "tunnels" => Self::Tunnels,
            _ => Self::All,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiProblem {
    Host(HostProblem),
    Tunnel(TunnelProblem),
    ConfigFailed { host: String, reason: String },
    CopyFailed(String),
}

impl UiProblem {
    pub fn words(&self, env: &Env) -> String {
        match self {
            Self::Host(problem) => problem.words(env),
            Self::Tunnel(problem) => problem.words(env),
            Self::ConfigFailed { host, reason } => {
                env.tf("error.configFailed", &[("host", host), ("reason", reason)])
            }
            Self::CopyFailed(reason) => env.tf("error.copyFailed", &[("reason", reason)]),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiNotice {
    Copied,
    ConfigWritten { host: String, path: String },
    Reloaded(usize),
    Added(String),
    Removed(String),
}

impl UiNotice {
    pub fn words(&self, env: &Env) -> String {
        match self {
            Self::Copied => env.t("notice.copied").to_owned(),
            Self::ConfigWritten { host, path } => {
                env.tf("notice.configWritten", &[("host", host), ("path", path)])
            }
            Self::Reloaded(count) => env.tf("notice.reloaded", &[("count", count)]),
            Self::Added(name) => env.tf("notice.added", &[("name", name)]),
            Self::Removed(name) => env.tf("notice.removed", &[("name", name)]),
        }
    }
}

#[derive(Debug)]
pub struct LoadedConfig {
    pub seq: u64,
    pub announce: bool,
    pub ssh_dir: Option<String>,
    pub result: Result<Vec<String>, String>,
}

#[derive(Debug, Default)]
pub struct Screen {
    pub config_hosts: Vec<String>,
    pub config_loaded: bool,
    pub config_error: Option<String>,
    pub old_problem: Option<OldProblem>,
    pub adopted_settings: BTreeMap<String, Value>,
    pub proxy: Option<LocalProxy>,
    pub proxy_timer_on: bool,
    pub ssh_watch: Option<Watch>,
    pub watched_ssh_dir: Option<String>,
    pub runtime: BTreeMap<String, TunnelRuntime>,
    pub tab: ViewTab,
    pub query: String,
    pub adding: bool,
    pub draft_host: String,
    pub draft_port: String,
    pub draft_user: String,
    pub draft_name: String,
    pub problem: Option<UiProblem>,
    pub notice: Option<UiNotice>,
    pub visible: BTreeSet<Surface>,
    pub load_seq: u64,
    pub proxy_seq: u64,
    pub importing: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SshHosts {
    pub hosts: HostBook,
    pub tunnels: TunnelBook,
    pub imported: bool,
    #[serde(skip)]
    pub screen: Screen,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Act {
    Refresh,
    RetryImport,
    DismissNotice,
    SwitchTab,
    Search,
    ClearSearch,
    OpenAdd,
    CancelAdd,
    DraftHost,
    DraftPort,
    DraftUser,
    DraftName,
    SaveCustom,
    RemoveCustom(String),
    ToggleHost(String),
    WriteConfig(String),
    TunnelPortTyped(String),
    TunnelPortSubmit(String),
    ClearTunnelPort(String),
    ToggleTunnel(String),
    ConfirmTunnel(String),
    CancelTunnelQuestion(String),
    CopyProxy,
    CopyExport(String),
    FormChanged,
    #[serde(skip)]
    ConfigLoaded(LoadedConfig),
    #[serde(skip)]
    SshDirChanged(FsChanged),
    #[serde(skip)]
    ProxyDetected(u64, LocalProxy),
    #[serde(skip)]
    OldImported(Result<Option<ImportedOld>, OldProblem>),
    #[serde(skip)]
    ConfigWritten {
        host: String,
        result: Result<String, String>,
    },
    #[serde(skip)]
    PortChecked {
        host: String,
        seq: u64,
        port: u16,
        result: Result<bool, PortCheckProblem>,
    },
    #[serde(skip)]
    TunnelExited {
        host: String,
        seq: u64,
        result: Result<Output, String>,
    },
    #[serde(skip)]
    Copied(Result<(), Failure>),
    #[serde(skip)]
    TimerDue(Due),
}

impl SshHosts {
    pub fn all_host_names(&self) -> Vec<String> {
        self.hosts
            .all_names(&self.screen.config_hosts, &self.tunnels.names())
    }

    pub fn filtered_host_names(&self) -> Vec<String> {
        let needle = self.screen.query.trim().to_ascii_lowercase();
        let all = self.all_host_names();
        if needle.is_empty() {
            return all;
        }
        all.into_iter()
            .filter(|host| {
                if host.to_ascii_lowercase().contains(&needle) {
                    return true;
                }
                if let Some(custom) = self.hosts.custom_of(host)
                    && format_custom_address(custom)
                        .to_ascii_lowercase()
                        .contains(&needle)
                {
                    return true;
                }
                self.tunnels
                    .get(host)
                    .is_some_and(|item| item.remote_port.to_string().contains(&needle))
            })
            .collect()
    }
}

impl Plugin for SshHosts {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.hosts.tidy();
        self.tunnels.tidy();
        cx.watch(TimerV1::due(), (), Act::TimerDue);
        self.reload_ssh_config(false, cx);
        self.refresh_proxy(cx);
        if !self.imported {
            self.start_import(cx);
        }
        self.reconcile_tunnels(false, cx);
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        page::render(self, surface, env)
    }

    fn rows(&self, _surface: &Surface, list: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
        page::rows(self, list, from, to, env)
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible {
            self.screen.visible.insert(surface.clone());
            if !self.screen.config_loaded {
                self.reload_ssh_config(false, cx);
            }
            if self.screen.proxy.is_none() {
                self.refresh_proxy(cx);
            }
        } else {
            self.screen.visible.remove(surface);
            if self.screen.visible.is_empty() {
                self.screen.notice = None;
            }
        }
        self.sync_proxy_timer(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.screen.adopted_settings.clear();
        self.refresh_proxy(cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "refresh" {
            self.reload_ssh_config(true, cx);
            self.refresh_proxy(cx);
        }
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        if let Some(watch) = self.screen.ssh_watch.take() {
            cx.unwatch(watch);
        }
        self.screen.watched_ssh_dir = None;
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Refresh => {
                self.reload_ssh_config(true, cx);
                self.refresh_proxy(cx);
            }
            Act::RetryImport => {
                self.screen.old_problem = None;
                self.start_import(cx);
            }
            Act::DismissNotice => self.screen.notice = None,
            Act::SwitchTab => {
                if let Some(picked) = cx.value::<String>() {
                    self.screen.tab = ViewTab::from_id(&picked);
                }
            }
            Act::Search => self.screen.query = cx.value::<String>().unwrap_or_default(),
            Act::ClearSearch => {
                self.screen.query.clear();
                edit_on_surfaces(cx, "search-hosts", Edit::Clear);
            }
            Act::OpenAdd => {
                self.screen.adding = true;
                self.screen.problem = None;
            }
            Act::CancelAdd => {
                self.screen.adding = false;
                self.screen.problem = None;
            }
            Act::DraftHost => self.screen.draft_host = cx.value::<String>().unwrap_or_default(),
            Act::DraftPort => self.screen.draft_port = cx.value::<String>().unwrap_or_default(),
            Act::DraftUser => self.screen.draft_user = cx.value::<String>().unwrap_or_default(),
            Act::DraftName => self.screen.draft_name = cx.value::<String>().unwrap_or_default(),
            Act::SaveCustom => self.save_custom_host(cx),
            Act::RemoveCustom(name) => self.remove_custom_host(&name, cx),
            Act::ToggleHost(host) => {
                let on = cx.value::<bool>().unwrap_or(!self.hosts.is_enabled(&host));
                match self.hosts.toggle_enabled(&host, on) {
                    Ok(()) => self.screen.problem = None,
                    Err(problem) => self.screen.problem = Some(UiProblem::Host(problem)),
                }
            }
            Act::WriteConfig(host) => self.write_host_config(&host, cx),
            Act::TunnelPortTyped(host) | Act::TunnelPortSubmit(host) => {
                let raw = cx.value::<String>().unwrap_or_default();
                self.handle_port_text(&host, raw, cx);
            }
            Act::ClearTunnelPort(host) => {
                let _ = self.tunnels.set(&host, false, None);
                {
                    let rt = self.screen.runtime.entry(host.clone()).or_default();
                    rt.check_seq = rt.check_seq.saturating_add(1);
                    rt.checking = None;
                    rt.question = None;
                    rt.draft_port = None;
                    rt.invalid_port = false;
                }
                edit_on_surfaces(cx, &tunnel_port_key(&host), Edit::Clear);
                self.screen.problem = None;
                self.stop_tunnel(&host, cx);
            }
            Act::ToggleTunnel(host) => {
                let current = self.tunnels.get(&host).is_some_and(|item| item.enabled);
                let on = cx.value::<bool>().unwrap_or(!current);
                self.handle_tunnel_toggle(&host, on, cx);
            }
            Act::ConfirmTunnel(host) => {
                if let Some(question) = self
                    .screen
                    .runtime
                    .get_mut(&host)
                    .and_then(|rt| rt.question.take())
                {
                    self.enable_and_launch_tunnel(&host, question.port, cx);
                }
            }
            Act::CancelTunnelQuestion(host) => {
                if let Some(rt) = self.screen.runtime.get_mut(&host) {
                    rt.question = None;
                }
            }
            Act::CopyProxy => {
                if let Some(found) = self.screen.proxy {
                    self.copy_text(format!("127.0.0.1:{}", found.port), cx);
                }
            }
            Act::CopyExport(host) => {
                if let Some(entry) = self.tunnels.get(&host).filter(|item| item.enabled) {
                    self.copy_text(export_line(entry.remote_port), cx);
                }
            }
            Act::FormChanged => self.handle_form_changed(cx),
            Act::ConfigLoaded(loaded) => {
                if loaded.seq != self.screen.load_seq {
                    return;
                }
                self.screen.config_loaded = true;
                if let Some(dir) = loaded.ssh_dir
                    && self.screen.watched_ssh_dir.as_deref() != Some(dir.as_str())
                {
                    if let Some(old_watch) = self.screen.ssh_watch.take() {
                        cx.unwatch(old_watch);
                    }
                    let watch = cx.watch(
                        DiskV1::changed(),
                        FsWatch {
                            path: dir.clone(),
                            recursive: false,
                        },
                        Act::SshDirChanged,
                    );
                    self.screen.ssh_watch = Some(watch);
                    self.screen.watched_ssh_dir = Some(dir);
                }
                match loaded.result {
                    Ok(hosts) => {
                        self.screen.config_hosts = hosts;
                        self.screen.config_error = None;
                        if loaded.announce {
                            self.screen.notice =
                                Some(UiNotice::Reloaded(self.all_host_names().len()));
                        }
                    }
                    Err(reason) => self.screen.config_error = Some(reason),
                }
            }
            Act::SshDirChanged(changed) => {
                if changed.gone {
                    self.screen.ssh_watch = None;
                    self.screen.watched_ssh_dir = None;
                }
                let touches_config = changed.gone
                    || changed.changes.is_empty()
                    || changed.changes.iter().any(|change| {
                        let clean = change.path.replace('\\', "/");
                        clean.ends_with("/config") || clean == "config"
                    });
                if touches_config {
                    self.reload_ssh_config(false, cx);
                }
            }
            Act::ProxyDetected(seq, found) => {
                if seq != self.screen.proxy_seq {
                    return;
                }
                let port_changed = self.screen.proxy.map(|old| old.port) != Some(found.port);
                self.screen.proxy = Some(found);
                if port_changed {
                    self.reconcile_tunnels(true, cx);
                }
            }
            Act::OldImported(result) => {
                self.screen.importing = false;
                match result {
                    Ok(None) => {}
                    Ok(Some(found)) => {
                        self.screen.old_problem = None;
                        let big = found.bytes_read >= TURN_BYTES;
                        let adopted = found.settings.clone();
                        old::merge_into(&mut self.hosts, &mut self.tunnels, found);
                        self.imported = true;
                        if !adopted.is_empty() {
                            self.screen.adopted_settings = adopted;
                            self.refresh_proxy(cx);
                        }
                        self.reconcile_tunnels(false, cx);
                        if big {
                            cx.start_afresh(true);
                        }
                    }
                    Err(problem) => self.screen.old_problem = Some(problem),
                }
            }
            Act::ConfigWritten { host, result } => match result {
                Ok(path) => {
                    self.screen.problem = None;
                    self.screen.notice = Some(UiNotice::ConfigWritten { host, path });
                }
                Err(reason) => self.screen.problem = Some(UiProblem::ConfigFailed { host, reason }),
            },
            Act::PortChecked {
                host,
                seq,
                port,
                result,
            } => {
                let matches = self
                    .screen
                    .runtime
                    .get(&host)
                    .is_some_and(|rt| rt.check_seq == seq && rt.checking == Some(port));
                if !matches {
                    return;
                }
                if let Some(rt) = self.screen.runtime.get_mut(&host) {
                    rt.checking = None;
                }
                match result {
                    Ok(false) => self.enable_and_launch_tunnel(&host, port, cx),
                    Ok(true) => {
                        let rt = self.screen.runtime.entry(host).or_default();
                        rt.question = Some(PortQuestion {
                            port,
                            unchecked: None,
                        });
                    }
                    Err(problem) => {
                        let rt = self.screen.runtime.entry(host).or_default();
                        rt.question = Some(PortQuestion {
                            port,
                            unchecked: Some(problem),
                        });
                    }
                }
            }
            Act::TunnelExited { host, seq, result } => {
                if !self.tunnels.get(&host).is_some_and(|item| item.enabled) {
                    return;
                }
                let Some(rt) = self.screen.runtime.get_mut(&host) else {
                    return;
                };
                if rt.run_seq != seq {
                    return;
                }
                let elapsed = cx.now_ms().saturating_sub(rt.started_ms);
                let (next_state, was_up) = match result {
                    Ok(output) => summarize_tunnel_exit(&output),
                    Err(reason) => (LiveState::Failed(reason), false),
                };
                if was_up && elapsed >= STABLE_MS {
                    rt.failures = 1;
                } else {
                    rt.failures = rt.failures.saturating_add(1);
                }
                let delay_ms = backoff_ms(rt.failures);
                rt.state = next_state;
                let retry_id = retry_timer_id(&host);
                let timer = cx.service::<TimerV1>();
                cx.send(async move {
                    timer
                        .after(
                            Caller::default(),
                            After {
                                id: retry_id,
                                millis: delay_ms,
                                notice: None,
                            },
                        )
                        .await
                });
            }
            Act::Copied(result) => match result {
                Ok(()) => {
                    self.screen.problem = None;
                    self.screen.notice = Some(UiNotice::Copied);
                }
                Err(failure) => {
                    self.screen.problem = Some(UiProblem::CopyFailed(failure.message));
                }
            },
            Act::TimerDue(due) => {
                if due.id == PROXY_TIMER {
                    self.refresh_proxy(cx);
                } else if let Some(host) = due.id.strip_prefix(RETRY_PREFIX)
                    && self.tunnels.get(host).is_some_and(|item| item.enabled)
                {
                    let host = host.to_owned();
                    self.launch_tunnel(&host, cx);
                }
            }
        }
    }
}

fuyu_plugin::export!(SshHosts);
