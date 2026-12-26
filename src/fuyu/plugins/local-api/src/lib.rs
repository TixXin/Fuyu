pub mod activities;
pub mod ask;
pub mod clipboard_api;
pub mod config;
mod dispatch;
pub mod external_agents;
pub mod manage;
pub mod mcp_config;
pub mod notify;
pub mod old;
pub mod page;
pub mod plugin_tools;
pub mod routes;
pub mod services;
pub mod switches;
pub mod types;

use std::collections::BTreeSet;
use std::sync::Arc;

use fuyu_contracts_island::{Open, Settings};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Closed, Cx, Env, Node, Plugin, Point, Surface, Texts, export};
use fuyu_system_base::timer::{After, Cancel, Wait};
use fuyu_system_input::clipboard::{Content as ClipContent, Write as ClipWrite};
use fuyu_system_integration::shell::Reveal;
use fuyu_system_net::http_server::{Close, Listen, Mount, Respond, Response, Unmount};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::activities::WaitResolution;
use crate::ask::{AskKind, AskSettlement, caller_key};
use crate::clipboard_api::{ClipboardAction, PreparedChange};
use crate::config::{
    Allowed, ConfigPaths, LocalApiConfig, MAX_CONFIG_BYTES, PREFERRED_PORT, ReadText, TurnPace,
    generate_token, is_valid_token, normalize_loaded, read_text_bounded, save_config,
};
use crate::dispatch::{err_response, json_http_response, ok_response};
use crate::mcp_config::McpServer;
use crate::plugin_tools::{Choices, Tool, catalog};
use crate::routes::ApiError;
use crate::services::{
    ClipboardV1, CommandsV1, FsV1, HarnessV1, HistoryV1, HttpServerV1, IslandV1, LegacyV1, RelayV1,
    ShellIntegrationV1, TimerV1,
};
pub use crate::types::{
    Act, BootData, CopyKind, Feedback, ListenPhase, McpClientStatusMsg, McpSetupMsg,
    PreparedChangeMsg, Runtime, ServerMount,
};

const MOUNT_PATH: &str = "/v1";
const MOUNT_HOLD_MS: u32 = 610_000;
const TIMER_TAG: &str = "local-api-tick";
const PENDING_BATCH: usize = 8;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalApi {
    pub imported_legacy: bool,
    pub preferred_port: u16,
    pub muted_sources: BTreeSet<String>,
    pub allowed_callers: BTreeSet<String>,
    pub tools_on: BTreeSet<String>,
    pub tools_off: BTreeSet<String>,
    #[serde(skip)]
    pub runtime: Runtime,
}

impl LocalApi {
    pub fn allowed_from(&self, env: &Env) -> Allowed {
        Allowed {
            write: env.setting::<bool>("allowWrite"),
            notify: env.setting::<bool>("allowNotify"),
            activities: env.setting::<bool>("allowActivities"),
            clipboard_read: env.setting::<bool>("allowClipboardRead"),
        }
    }

    pub fn listening_port(&self) -> u16 {
        self.runtime
            .listening_port
            .unwrap_or(if self.runtime.config.port == 0 {
                PREFERRED_PORT
            } else {
                self.runtime.config.port
            })
    }

    pub fn listening_url(&self) -> String {
        format!("http://127.0.0.1:{}{MOUNT_PATH}", self.listening_port())
    }

    pub fn config_display_path(&self) -> String {
        if self.runtime.paths.primary.is_empty() {
            config::CONFIG_FILE_NAME.to_owned()
        } else {
            self.runtime.paths.primary.clone()
        }
    }

    pub fn tool_choices(&self) -> Choices {
        Choices {
            on: self.tools_on.clone(),
            off: self.tools_off.clone(),
        }
    }

    pub fn current_tools(&self) -> Vec<Tool> {
        catalog(&self.runtime.raw_plugin_tools, &self.tool_choices())
    }

    pub fn set_raw_plugin_tools(&mut self, raw: Vec<Value>) {
        self.runtime.raw_plugin_tools = raw;
    }

    fn dev_lane(&self) -> bool {
        self.runtime
            .known_dirs
            .data
            .as_deref()
            .is_some_and(|dir| dir.contains("com.tixxin.fuyu-next.dev"))
    }

    pub(crate) fn mcp_server(&self) -> Option<McpServer> {
        let program = self.runtime.program_path.as_deref()?;
        let cfg = (!self.runtime.paths.primary.is_empty()).then_some(self.runtime.paths.primary.as_str());
        McpServer::for_program(program, cfg, self.dev_lane())
    }

    pub(crate) fn send_http(&self, cx: &mut Cx<Act>, request_id: u64, response: Response) {
        let http = cx.service::<HttpServerV1>();
        cx.send(async move {
            let _ = http
                .respond(
                    Caller::default(),
                    Respond {
                        id: request_id,
                        response,
                    },
                )
                .await;
            Ok(())
        });
    }

    pub(crate) fn send_wait_resolutions(&self, cx: &mut Cx<Act>, resolutions: Vec<WaitResolution>) {
        for item in resolutions {
            self.send_http(cx, item.request_id, ok_response(item.body));
        }
    }

    pub(crate) fn apply_ask_settlement(&mut self, cx: &mut Cx<Act>, settlement: AskSettlement) {
        match settlement {
            AskSettlement::Respond { request_id, outcome } => match outcome {
                Ok(data) => self.send_http(cx, request_id, ok_response(data)),
                Err(error) => self.send_http(cx, request_id, err_response(&error)),
            },
            AskSettlement::ExecuteClipboard {
                request_id,
                entry_id,
                action,
            } => {
                let history = cx.service::<HistoryV1>();
                let allow_read = self.allowed_from(cx).clipboard_read;
                cx.run(
                    async move {
                        clipboard_api::apply_change(history.as_ref(), allow_read, &entry_id, action)
                            .await
                            .map(|val| (200, val))
                            .map_err(|err| (err.status, err.message))
                    },
                    move |outcome| Act::RouteAnswered { request_id, outcome },
                );
            }
        }
    }

    pub(crate) fn sync_island_surfaces(&mut self, cx: &mut Cx<Act>) {
        let activities = self.runtime.activities.list();
        match page::build_activity_trail(&activities, cx) {
            Some(trail) => cx.trail("activity", &trail),
            None => cx.hide_trail("activity"),
        }
        match page::build_activity_banner(&activities) {
            Some(banner) => cx.banner("activity", &banner),
            None => cx.hide_banner("activity"),
        }
        match self.runtime.asks.entries().first() {
            Some(first) => {
                let banner = page::build_ask_banner(first, cx);
                cx.banner("ask", &banner);
            }
            None => cx.hide_banner("ask"),
        }
    }

    pub(crate) fn sync_timer(&mut self, cx: &mut Cx<Act>) {
        let next_act = self.runtime.activities.next_wakeup_ms();
        let next_ask = self.runtime.asks.next_wakeup_ms();
        let wanted = match (next_act, next_ask) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        if wanted == self.runtime.scheduled_timer_ms {
            return;
        }
        self.runtime.scheduled_timer_ms = wanted;
        let timer = cx.service::<TimerV1>();
        match wanted {
            Some(target_ms) => {
                let millis = target_ms.saturating_sub(cx.now_ms()).max(1);
                cx.send(async move {
                    let _ = timer
                        .after(
                            Caller::default(),
                            After {
                                id: TIMER_TAG.into(),
                                millis,
                                notice: None,
                            },
                        )
                        .await;
                    Ok(())
                });
            }
            None => {
                cx.send(async move {
                    let _ = timer
                        .cancel(
                            Caller::default(),
                            Cancel {
                                id: TIMER_TAG.into(),
                            },
                        )
                        .await;
                    Ok(())
                });
            }
        }
    }

    pub(crate) fn push_harness_sessions(&self, cx: &mut Cx<Act>) {
        let sessions = self.runtime.external_agents.to_harness_sessions(cx.now_ms());
        let harness = cx.service::<HarnessV1>();
        cx.send(async move {
            let _ = harness.put(Caller::default(), sessions).await;
            Ok(())
        });
    }

    fn persist_config(&self, cx: &mut Cx<Act>) {
        if self.runtime.paths.primary.is_empty() {
            return;
        }
        let fs = cx.service::<FsV1>();
        let paths = self.runtime.paths.clone();
        let cfg = self.runtime.config.clone();
        cx.send(async move {
            let _ = save_config(fs.as_ref(), &paths, &cfg).await;
            Ok(())
        });
    }

    fn spawn_mount(&mut self, cx: &mut Cx<Act>) {
        self.runtime.phase = ListenPhase::Starting;
        let http = cx.service::<HttpServerV1>();
        let preferred = if self.runtime.config.port == 0 {
            PREFERRED_PORT
        } else {
            self.runtime.config.port
        };
        let old_port = self.runtime.listening_port;
        cx.run(
            async move {
                if let Some(prev) = old_port {
                    let _ = http
                        .unmount(
                            Caller::default(),
                            Unmount {
                                port: prev,
                                path: MOUNT_PATH.into(),
                            },
                        )
                        .await;
                    if prev != preferred {
                        let _ = http.close(Caller::default(), Close { port: prev }).await;
                    }
                }
                let listening = match http.listen(Caller::default(), Listen { port: preferred }).await {
                    Ok(ok) => ok,
                    Err(_) => http
                        .listen(Caller::default(), Listen { port: 0 })
                        .await
                        .map_err(|failure| failure.message)?,
                };
                let fallback = json_http_response(
                    504,
                    &json!({ "ok": false, "error": "The local API did not answer in time." }),
                );
                let mounted = http
                    .mount(
                        Caller::default(),
                        Mount {
                            port: listening.port,
                            path: MOUNT_PATH.into(),
                            hold_ms: MOUNT_HOLD_MS,
                            fallback,
                        },
                    )
                    .await
                    .map_err(|failure| failure.message)?;
                Ok(ServerMount {
                    port: mounted.port,
                    url: mounted.url,
                    host_token: mounted.token,
                })
            },
            Act::ServerMounted,
        );
    }

    fn spawn_mcp_inspect(&self, cx: &mut Cx<Act>) {
        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        let timer_dyn: Arc<dyn crate::services::Timer> = timer;
        let home = self.runtime.known_dirs.home.clone();
        let server = self.mcp_server();
        cx.run(
            async move {
                mcp_config::inspect_all(fs.as_ref(), Some(timer_dyn), home.as_deref(), server.as_ref())
                    .await
                    .into()
            },
            Act::McpInspected,
        );
    }

    fn copy_text(&self, cx: &mut Cx<Act>, text: String, unrecorded: bool, kind: CopyKind) {
        let clip = cx.service::<ClipboardV1>();
        cx.run(
            async move {
                clip.write(
                    Caller::default(),
                    ClipWrite {
                        content: ClipContent::text(text),
                        unrecorded,
                    },
                )
                .await
                .map_err(|failure| failure.message)
            },
            move |outcome| Act::ClipboardCopied { kind, outcome },
        );
    }
}

impl Plugin for LocalApi {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Self::Act>) {
        cx.watch(HttpServerV1::request(), (), Act::HttpRequest);
        cx.watch(HttpServerV1::gone(), (), Act::HttpGone);
        cx.watch(TimerV1::due(), (), Act::TimerDue);
        cx.watch(CommandsV1::changed(), (), |()| Act::CommandsChanged);
        cx.watch(HarnessV1::wanted(), (), |()| Act::HarnessWanted);

        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        let legacy = cx.service::<LegacyV1>();
        let commands = cx.service::<CommandsV1>();
        let relay = cx.service::<RelayV1>();
        let need_legacy = !self.imported_legacy;

        cx.run(
            async move {
                let known_dirs = fs.known_dirs(Caller::default(), ()).await.unwrap_or_default();
                let paths = ConfigPaths::from_known(&known_dirs);
                let timer_dyn: Arc<dyn crate::services::Timer> = timer;
                let mut pace = TurnPace::new(Some(Arc::clone(&timer_dyn)));
                let raw_config =
                    match read_text_bounded(fs.as_ref(), &paths.primary, MAX_CONFIG_BYTES, &mut pace).await {
                        Ok(ReadText::Content(raw)) => Some(raw),
                        _ => None,
                    };
                let imported = if need_legacy {
                    Some(old::import_once(legacy.as_ref(), fs.as_ref(), Some(Arc::clone(&timer_dyn))).await)
                } else {
                    None
                };
                let plugins = commands.plugins(Caller::default(), ()).await.unwrap_or_default();
                let program = relay.program(Caller::default(), ()).await.ok();
                let program_path = program
                    .filter(|prog| prog.installed && !prog.path.trim().is_empty())
                    .map(|prog| prog.path);
                BootData {
                    known_dirs,
                    raw_config,
                    legacy: imported,
                    plugins,
                    program_path,
                }
            },
            |data| Act::Booted(Box::new(data)),
        );
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        match (surface.point, surface.id.as_str()) {
            (Point::Settings, "manage") => manage::render_manage(self, env),
            _ => page::render_main(self, env),
        }
    }

    fn act(&mut self, act: Self::Act, cx: &mut Cx<Self::Act>) {
        match act {
            Act::Booted(data) => {
                self.runtime.booted = true;
                self.runtime.known_dirs = data.known_dirs;
                self.runtime.paths = ConfigPaths::from_known(&self.runtime.known_dirs);
                self.runtime.program_path = data.program_path;
                self.runtime.features.update(&data.plugins);

                let mut legacy_token = String::new();
                if let Some(imported) = data.legacy {
                    if let Some(port) = imported.preferred_port
                        && self.preferred_port == 0
                    {
                        self.preferred_port = port;
                    }
                    if let Some(tok) = imported.legacy_token {
                        legacy_token = tok;
                    }
                    self.muted_sources.extend(imported.muted_sources);
                    self.allowed_callers.extend(imported.allowed_callers);
                    self.tools_on.extend(imported.tools_on);
                    self.tools_off.extend(imported.tools_off);
                    if imported.complete {
                        self.imported_legacy = true;
                    }
                }

                let fallback_port = if self.preferred_port == 0 {
                    PREFERRED_PORT
                } else {
                    self.preferred_port
                };
                match normalize_loaded(data.raw_config.as_deref(), fallback_port, &legacy_token) {
                    Ok((mut cfg, _)) => {
                        cfg.apply(self.allowed_from(cx));
                        self.preferred_port = cfg.port;
                        self.runtime.config = cfg;
                        self.spawn_mount(cx);
                    }
                    Err(why) => {
                        self.runtime.phase = ListenPhase::Failed(why);
                    }
                }
                self.spawn_mcp_inspect(cx);
            }
            Act::ServerMounted(result) => match result {
                Ok(mounted) => {
                    self.runtime.phase = ListenPhase::Running;
                    self.runtime.listening_port = Some(mounted.port);
                    self.runtime.config.enabled = true;
                    self.runtime.config.port = mounted.port;
                    self.runtime.config.apply(self.allowed_from(cx));
                    self.preferred_port = mounted.port;
                    if is_valid_token(&mounted.host_token) {
                        self.runtime.host_token_active = true;
                        self.runtime.config.token = mounted.host_token;
                    } else {
                        self.runtime.host_token_active = false;
                    }
                    let fs = cx.service::<FsV1>();
                    let paths = self.runtime.paths.clone();
                    let cfg = self.runtime.config.clone();
                    let http = cx.service::<HttpServerV1>();
                    cx.run(
                        async move {
                            let outdated_copy = save_config(fs.as_ref(), &paths, &cfg).await.ok().flatten();
                            let pending = http.pending(Caller::default(), ()).await.unwrap_or_default();
                            (outdated_copy, pending)
                        },
                        |(outdated_copy, pending)| Act::StartupSaved {
                            outdated_copy,
                            pending,
                        },
                    );
                }
                Err(why) => {
                    self.runtime.phase = ListenPhase::Failed(why);
                }
            },
            Act::StartupSaved {
                outdated_copy,
                pending,
            } => {
                if outdated_copy.is_some() {
                    self.runtime.outdated_copy = outdated_copy;
                }
                cx.post(Act::PendingLoaded(pending));
            }
            Act::PendingLoaded(mut pending) => {
                if pending.is_empty() {
                    return;
                }
                let rest = if pending.len() > PENDING_BATCH {
                    pending.split_off(PENDING_BATCH)
                } else {
                    Vec::new()
                };
                for req in pending {
                    self.handle_http_request(req, cx);
                }
                if !rest.is_empty() {
                    let timer = cx.service::<TimerV1>();
                    cx.run(
                        async move {
                            let _ = timer.wait(Caller::default(), Wait { millis: 0 }).await;
                            rest
                        },
                        Act::PendingLoaded,
                    );
                }
            }
            Act::HttpRequest(req) => {
                self.handle_http_request(req, cx);
            }
            Act::HttpGone(gone) => {
                let act_changed = self.runtime.activities.gone(gone.id);
                let ask_changed = self.runtime.asks.gone(gone.id);
                if act_changed || ask_changed {
                    self.sync_island_surfaces(cx);
                    self.sync_timer(cx);
                }
            }
            Act::RouteAnswered { request_id, outcome } => match outcome {
                Ok((status, data)) => {
                    self.send_http(
                        cx,
                        request_id,
                        json_http_response(status, &json!({ "ok": true, "data": data })),
                    );
                }
                Err((status, message)) => {
                    self.send_http(cx, request_id, err_response(&ApiError::new(status, message)));
                }
            },
            Act::ClipboardPrepared { request_id, outcome } => match outcome {
                Err((status, message)) => {
                    self.send_http(cx, request_id, err_response(&ApiError::new(status, message)));
                }
                Ok(msg) => {
                    let Some(action) = ClipboardAction::parse(&msg.action) else {
                        self.send_http(cx, request_id, err_response(&ApiError::new(400, "Unknown action.")));
                        return;
                    };
                    let prepared = PreparedChange {
                        entry_id: msg.entry_id.clone(),
                        action,
                        source: msg.source,
                        name: msg.name.clone(),
                        summary: msg.summary,
                    };
                    let title_key = match action {
                        ClipboardAction::Copy => "ask.copyTitle",
                        ClipboardAction::Pin => "ask.pinTitle",
                        ClipboardAction::Unpin => "ask.unpinTitle",
                        ClipboardAction::Delete => "ask.deleteTitle",
                    };
                    let question = clipboard_api::build_prompt_question(
                        &prepared,
                        cx.tf(title_key, &[("name", &msg.name)]),
                        cx.t("ask.allow").to_owned(),
                        cx.t("ask.deny").to_owned(),
                    );
                    let now_ms = cx.now_ms();
                    for expired in self.runtime.asks.expire(now_ms) {
                        self.apply_ask_settlement(cx, expired);
                    }
                    match self.runtime.asks.push(
                        request_id,
                        question,
                        AskKind::Clipboard {
                            entry_id: msg.entry_id,
                            action,
                        },
                        now_ms,
                    ) {
                        Ok(_) => {
                            self.sync_island_surfaces(cx);
                            self.sync_timer(cx);
                            let island = cx.service::<IslandV1>();
                            cx.send(async move {
                                let _ = island
                                    .open(Caller::default(), Open { page: "main".into() })
                                    .await;
                                Ok(())
                            });
                        }
                        Err(error) => self.send_http(cx, request_id, err_response(&error)),
                    }
                }
            },
            Act::CommandsChanged => {
                let commands = cx.service::<CommandsV1>();
                cx.run(
                    async move { commands.plugins(Caller::default(), ()).await.unwrap_or_default() },
                    Act::PluginsUpdated,
                );
            }
            Act::PluginsUpdated(plugins) => {
                self.runtime.features.update(&plugins);
            }
            Act::HarnessWanted => {
                self.push_harness_sessions(cx);
            }
            Act::TimerDue(due) => {
                if due.id != TIMER_TAG {
                    return;
                }
                self.runtime.scheduled_timer_ms = None;
                let now_ms = cx.now_ms();
                let act_expired = self.runtime.activities.expire(now_ms);
                let ready_waits = self.runtime.activities.drain_ready(now_ms);
                let expired_asks = self.runtime.asks.expire(now_ms);
                let changed = act_expired || !ready_waits.is_empty() || !expired_asks.is_empty();
                self.send_wait_resolutions(cx, ready_waits);
                for settlement in expired_asks {
                    self.apply_ask_settlement(cx, settlement);
                }
                if changed {
                    self.sync_island_surfaces(cx);
                }
                self.sync_timer(cx);
            }
            Act::McpInspected(msg) => {
                self.runtime.mcp_setup = msg.into();
            }
            Act::McpChanged {
                client,
                installed,
                outcome,
            } => match outcome {
                Ok(msg) => {
                    self.runtime.mcp_setup = msg.into();
                    self.runtime.feedback = Some(if installed {
                        Feedback::McpUpdated(client)
                    } else {
                        Feedback::McpRemoved(client)
                    });
                }
                Err(why) => {
                    self.runtime.feedback = Some(Feedback::Failed(why));
                    self.spawn_mcp_inspect(cx);
                }
            },
            Act::TokenRegenerated(outcome) => match outcome {
                Ok((new_token, outdated_copy)) => {
                    self.runtime.config.token = new_token;
                    self.runtime.outdated_copy = outdated_copy.clone();
                    self.runtime.feedback = Some(match outdated_copy {
                        Some(path) => Feedback::TokenCopyOutdated(path),
                        None => Feedback::TokenReset,
                    });
                }
                Err(why) => {
                    self.runtime.feedback = Some(Feedback::Failed(why));
                }
            },
            Act::ClipboardCopied { kind, outcome } => {
                self.runtime.feedback = Some(match outcome {
                    Ok(()) => match kind {
                        CopyKind::Url => Feedback::UrlCopied,
                        CopyKind::Token => Feedback::TokenCopied,
                        CopyKind::Command => Feedback::CommandCopied,
                        CopyKind::Example => Feedback::ExampleCopied,
                    },
                    Err(why) => Feedback::Failed(why),
                });
            }
            Act::Revealed(outcome) => {
                if let Err(why) = outcome {
                    self.runtime.feedback = Some(Feedback::Failed(why));
                }
            }
            Act::RetryStart => {
                self.spawn_mount(cx);
            }
            Act::OpenManage => {
                let island = cx.service::<IslandV1>();
                cx.send(async move {
                    island
                        .settings(
                            Caller::default(),
                            Settings {
                                plugin: String::new(),
                            },
                        )
                        .await
                });
            }
            Act::OpenFeatureSettings { plugin } => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.settings(Caller::default(), Settings { plugin }).await });
            }
            Act::CopyUrl => {
                self.copy_text(cx, self.listening_url(), false, CopyKind::Url);
            }
            Act::CopyToken => {
                let token = self.runtime.config.token.clone();
                if token.is_empty() {
                    self.runtime.feedback =
                        Some(Feedback::Failed("The local API has no access token yet.".into()));
                } else {
                    self.copy_text(cx, token, true, CopyKind::Token);
                }
            }
            Act::CopyCommand => {
                if let Some(cmd) = self.runtime.mcp_setup.command.clone() {
                    self.copy_text(cx, cmd, false, CopyKind::Command);
                }
            }
            Act::CopyExample => {
                let (_, snippet) = manage::example_snippet(cx.system(), &self.config_display_path());
                self.copy_text(cx, snippet, false, CopyKind::Example);
            }
            Act::RevealConfig => {
                let path = self.config_display_path();
                let shell = cx.service::<ShellIntegrationV1>();
                cx.run(
                    async move {
                        shell
                            .reveal(Caller::default(), Reveal { paths: vec![path] })
                            .await
                            .map_err(|failure| failure.message)
                    },
                    Act::Revealed,
                );
            }
            Act::RegenerateToken => {
                if self.runtime.paths.primary.is_empty() {
                    return;
                }
                let fs = cx.service::<FsV1>();
                let paths = self.runtime.paths.clone();
                let current = self.runtime.config.clone();
                cx.run(
                    async move {
                        let next_token = generate_token()?;
                        let renewed = LocalApiConfig {
                            token: next_token.clone(),
                            ..current
                        };
                        let outdated = save_config(fs.as_ref(), &paths, &renewed).await?;
                        Ok((next_token, outdated))
                    },
                    Act::TokenRegenerated,
                );
            }
            Act::RefreshMcp => {
                self.spawn_mcp_inspect(cx);
            }
            Act::InstallMcp { client } => {
                let Some(home) = self.runtime.known_dirs.home.clone() else {
                    self.runtime.feedback = Some(Feedback::Failed("Home directory is unavailable.".into()));
                    return;
                };
                let Some(server) = self.mcp_server() else {
                    self.runtime.feedback = Some(Feedback::Failed(cx.t("manage.mcpMissing").to_owned()));
                    return;
                };
                let fs = cx.service::<FsV1>();
                let timer = cx.service::<TimerV1>();
                let timer_dyn: Arc<dyn crate::services::Timer> = timer;
                cx.run(
                    async move {
                        mcp_config::install_client(
                            fs.as_ref(),
                            Some(Arc::clone(&timer_dyn)),
                            &home,
                            client,
                            &server,
                        )
                        .await?;
                        Ok(
                            mcp_config::inspect_all(fs.as_ref(), Some(timer_dyn), Some(&home), Some(&server))
                                .await
                                .into(),
                        )
                    },
                    move |outcome| Act::McpChanged {
                        client,
                        installed: true,
                        outcome,
                    },
                );
            }
            Act::RemoveMcp { client } => {
                let Some(home) = self.runtime.known_dirs.home.clone() else {
                    return;
                };
                let server = self.mcp_server();
                let fs = cx.service::<FsV1>();
                let timer = cx.service::<TimerV1>();
                let timer_dyn: Arc<dyn crate::services::Timer> = timer;
                cx.run(
                    async move {
                        mcp_config::uninstall_client(
                            fs.as_ref(),
                            Some(Arc::clone(&timer_dyn)),
                            &home,
                            client,
                        )
                        .await?;
                        Ok(
                            mcp_config::inspect_all(
                                fs.as_ref(),
                                Some(timer_dyn),
                                Some(&home),
                                server.as_ref(),
                            )
                            .await
                            .into(),
                        )
                    },
                    move |outcome| Act::McpChanged {
                        client,
                        installed: false,
                        outcome,
                    },
                );
            }
            Act::PressActivity { id, button } => {
                if self.runtime.activities.press(&id, &button).is_ok() {
                    let ready = self.runtime.activities.drain_ready(cx.now_ms());
                    self.send_wait_resolutions(cx, ready);
                    self.sync_island_surfaces(cx);
                    self.sync_timer(cx);
                }
            }
            Act::RemoveActivity { id } => {
                if self.runtime.activities.remove(&id).is_ok() {
                    let ready = self.runtime.activities.drain_ready(cx.now_ms());
                    self.send_wait_resolutions(cx, ready);
                    self.sync_island_surfaces(cx);
                    self.sync_timer(cx);
                }
            }
            Act::DraftReply { id } => {
                if let Some(val) = cx.value::<String>() {
                    self.runtime.draft_replies.insert(id, val);
                }
            }
            Act::AnswerAsk { id, option } => {
                let draft = self.runtime.draft_replies.remove(&id);
                let text = draft.as_deref().filter(|txt| !txt.trim().is_empty());
                if let Ok(settlement) = self.runtime.asks.answer(id, option.as_deref(), text) {
                    self.apply_ask_settlement(cx, settlement);
                    self.sync_island_surfaces(cx);
                    self.sync_timer(cx);
                }
            }
            Act::SubmitAskReply { id } => {
                let draft = cx
                    .value::<String>()
                    .or_else(|| self.runtime.draft_replies.remove(&id))
                    .unwrap_or_default();
                if draft.trim().is_empty() {
                    return;
                }
                self.runtime.draft_replies.remove(&id);
                if let Ok(settlement) = self.runtime.asks.answer(id, None, Some(&draft)) {
                    self.apply_ask_settlement(cx, settlement);
                    self.sync_island_surfaces(cx);
                    self.sync_timer(cx);
                }
            }
            Act::AllowCallerAlways { id } => {
                if let Some(entry) = self.runtime.asks.find(id) {
                    let key = caller_key(&entry.ask.source, entry.ask.cwd.as_deref());
                    self.allowed_callers.insert(key);
                }
            }
            Act::DeclineAsk { id } => {
                self.runtime.draft_replies.remove(&id);
                if let Ok(settlement) = self.runtime.asks.decline(id) {
                    self.apply_ask_settlement(cx, settlement);
                    self.sync_island_surfaces(cx);
                    self.sync_timer(cx);
                }
            }
            Act::DismissAsk { id } => {
                self.runtime.draft_replies.remove(&id);
                if let Ok(settlement) = self.runtime.asks.dismiss(id) {
                    self.apply_ask_settlement(cx, settlement);
                    self.sync_island_surfaces(cx);
                    self.sync_timer(cx);
                }
            }
            Act::ToggleMuteSender { source } => {
                let enabled = cx.value::<bool>().unwrap_or(self.muted_sources.contains(&source));
                if enabled {
                    self.muted_sources.remove(&source);
                } else {
                    self.muted_sources.insert(source);
                }
            }
            Act::ForgetCaller { caller } => {
                self.allowed_callers.remove(&caller);
            }
            Act::TogglePluginTool { key, official } => {
                let mut choices = self.tool_choices();
                let current_on = choices.allows(&key, official);
                let enabled = cx.value::<bool>().unwrap_or(!current_on);
                choices.set_enabled(&key, official, enabled);
                self.tools_on = choices.on;
                self.tools_off = choices.off;
            }
            Act::ToastGone => {
                self.runtime.feedback = None;
            }
        }
    }

    fn banner_closed(&mut self, id: &str, why: Closed, cx: &mut Cx<Self::Act>) {
        if id == "ask"
            && matches!(why, Closed::Dismissed | Closed::Expired)
            && let Some(first_id) = self.runtime.asks.entries().first().map(|entry| entry.ask.id)
            && let Ok(settlement) = self.runtime.asks.dismiss(first_id)
        {
            self.runtime.draft_replies.remove(&first_id);
            self.apply_ask_settlement(cx, settlement);
            self.sync_island_surfaces(cx);
            self.sync_timer(cx);
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Self::Act>) {
        let allowed = self.allowed_from(cx);
        let dropped_activities = self.runtime.config.allow_activities && !allowed.activities;
        self.runtime.config.apply(allowed);
        if dropped_activities {
            let ended = self.runtime.activities.clear_all();
            self.send_wait_resolutions(cx, ended);
            self.sync_island_surfaces(cx);
            self.sync_timer(cx);
        }
        if self.runtime.booted {
            self.persist_config(cx);
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Self::Act>) {
        match command {
            "open" => {
                let island = cx.service::<IslandV1>();
                cx.send(async move {
                    island
                        .open(Caller::default(), Open { page: "main".into() })
                        .await
                });
            }
            "copy-token" if !self.runtime.config.token.is_empty() => {
                self.copy_text(cx, self.runtime.config.token.clone(), true, CopyKind::Token);
            }
            _ => {}
        }
    }

    fn stop(&mut self, cx: &mut Cx<Self::Act>) {
        let ended_waits = self.runtime.activities.clear_all();
        self.send_wait_resolutions(cx, ended_waits);
        let settled_asks = self.runtime.asks.clear_all();
        for settlement in settled_asks {
            self.apply_ask_settlement(cx, settlement);
        }
        self.runtime.senders.clear();
        if self.runtime.external_agents.clear_all() {
            let harness = cx.service::<HarnessV1>();
            cx.send(async move {
                let _ = harness.put(Caller::default(), Vec::new()).await;
                Ok(())
            });
        }
        cx.hide_trail("activity");
        cx.hide_banner("activity");
        cx.hide_banner("ask");
        cx.hide_banner("notice");

        if let Some(port) = self.runtime.listening_port.take() {
            let http = cx.service::<HttpServerV1>();
            cx.send(async move {
                let _ = http
                    .unmount(
                        Caller::default(),
                        Unmount {
                            port,
                            path: MOUNT_PATH.into(),
                        },
                    )
                    .await;
                let _ = http.close(Caller::default(), Close { port }).await;
                Ok(())
            });
        }

        if self.runtime.scheduled_timer_ms.take().is_some() {
            let timer = cx.service::<TimerV1>();
            cx.send(async move {
                let _ = timer
                    .cancel(
                        Caller::default(),
                        Cancel {
                            id: TIMER_TAG.into(),
                        },
                    )
                    .await;
                Ok(())
            });
        }

        self.runtime.config.enabled = false;
        self.persist_config(cx);
    }
}

export!(LocalApi);
