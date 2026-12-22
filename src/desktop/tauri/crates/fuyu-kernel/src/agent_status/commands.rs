use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use fuyu_base::user_error::UserError;
use serde::Deserialize;
use serde_json::json;

use crate::{
    commands::{CommandError, CommandTable},
    events::{EventSink, Target},
};

use super::{
    clear_agent_status_in, codex_oauth_usage, config_dirs, cost, editor_extension, env, external,
    focus, git_state, harness, host, host_icon, install_agent_status_hooks_in, may_auto_change_hooks,
    may_change_hook_files, mcp_config, merged_usage, per_agent_hooks, push_detail,
    quota::{alerts::QuotaWindowSub, runner as quota_runner}, read_agent_hooks_state_in,
    read_agent_status_in, remote_hosts, remote_sessions, reply_marker, session_scan, snapshot,
    scan_hub, sound_packs, third_party, tide, token_history, uninstall,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderParams {
    provider: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallAgentHooksParams {
    providers: Vec<String>,
    #[serde(default)]
    automatic: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallEditorExtensionParams {
    app: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionsInFrontParams {
    sessions: Vec<focus::SessionRef>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HostIconParams {
    path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListSessionsParams {
    #[serde(default)]
    window_hours: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushDetailParams {
    provider: String,
    session_id: String,
    #[serde(default)]
    remote_host: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetRemoteHostsParams {
    hosts: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddRemoteHostParams {
    host: remote_hosts::CustomHost,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoveRemoteHostParams {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CodexUsageParams {
    #[serde(default)]
    ask_openai: Option<bool>,
    #[serde(default)]
    refresh: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GitStateParams {
    cwd: String,
    #[serde(default)]
    since: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenPrParams {
    cwd: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplyMarkerParams {
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportSoundPackParams {
    pack: sound_packs::SoundPackImport,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SoundPackIdParams {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReadSoundPackFileParams {
    id: String,
    file: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct McpClientParams {
    client: mcp_config::McpClient,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetQuotaResetSubsParams {
    subs: Vec<QuotaWindowSub>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetConfigDirParams {
    provider: String,
    #[serde(default)]
    path: Option<String>,
}

pub type HomeDirResolver = Arc<dyn Fn() -> Result<PathBuf, String> + Send + Sync>;
pub type PreviewGuard = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

#[derive(Clone)]
pub struct AgentStatusCommandEnv {
    pub fuyu_home: PathBuf,
    pub agent_home: PathBuf,
    pub home_dir: HomeDirResolver,
    pub events: Arc<dyn EventSink>,
    pub refuse_in_preview: PreviewGuard,
}

impl AgentStatusCommandEnv {
    pub fn new(fuyu_home: PathBuf, agent_home: PathBuf, events: Arc<dyn EventSink>) -> Self {
        Self {
            fuyu_home,
            agent_home,
            home_dir: Arc::new(env::windows_home_dir),
            events,
            refuse_in_preview: Arc::new(|_| Ok(())),
        }
    }
}

fn read_status_ensuring_dir(agent_home: &Path) -> Result<snapshot::AgentStatusSnapshot, CommandError> {
    if may_change_hook_files() {
        fs::create_dir_all(agent_home)
            .map_err(|error| CommandError::failed(format!("Failed to create app data directory: {error}")))?;
    }
    Ok(read_agent_status_in(agent_home))
}

fn disabled_plugins(fuyu_home: &Path) -> std::collections::BTreeSet<String> {
    env::read_disabled_plugins(
        &fuyu_home
            .join(sound_packs::PLUGINS_V3_DIR)
            .join(sound_packs::PLUGINS_YML),
    )
}

fn run_async<T: Send>(
    label: &str,
    future: impl std::future::Future<Output = Result<T, String>> + Send,
) -> Result<T, CommandError> {
    thread::scope(|scope| {
        let joined = scope
            .spawn(|| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|error| {
                        CommandError::failed(format!("{label}: failed to start runtime: {error}"))
                    })?;
                runtime.block_on(future).map_err(CommandError::failed)
            })
            .join();
        match joined {
            Ok(result) => result,
            Err(_) => Err(CommandError::failed(format!("{label}: worker thread panicked"))),
        }
    })
}

pub fn register(table: &mut CommandTable, env: AgentStatusCommandEnv) -> Result<(), String> {
    let agent_home = env.agent_home.clone();
    table.register_typed("get_agent_status", move |_: EmptyParams, _| {
        read_status_ensuring_dir(&agent_home)
    })?;

    let fuyu_home = env.fuyu_home.clone();
    let agent_home = env.agent_home.clone();
    let refuse = Arc::clone(&env.refuse_in_preview);
    table.register_typed("clear_agent_status", move |params: ProviderParams, _| {
        let builtin = harness::with_status_light().any(|(id, _)| id == params.provider);
        if !builtin && !third_party::is_third_party_id(&params.provider) {
            return if external::clear_by_id(&params.provider) {
                host::notify_changed();
                read_status_ensuring_dir(&agent_home)
            } else {
                Err(CommandError::failed("Unsupported agent provider."))
            };
        }
        refuse("clear the agents' status").map_err(CommandError::failed)?;
        clear_agent_status_in(&fuyu_home, &params.provider).map_err(CommandError::failed)
    })?;

    let agent_home = env.agent_home.clone();
    table.register_typed("install_agent_status_hooks", move |_: EmptyParams, _| {
        install_agent_status_hooks_in(&agent_home).map_err(CommandError::failed)
    })?;

    let agent_home = env.agent_home.clone();
    let refuse = Arc::clone(&env.refuse_in_preview);
    table.register_typed("uninstall_agent_status_hooks", move |_: EmptyParams, _| {
        refuse("remove the agents' hooks").map_err(CommandError::failed)?;
        uninstall::uninstall_agent_status_hooks_now(&agent_home).map_err(CommandError::failed)
    })?;

    let agent_home = env.agent_home.clone();
    let home_dir = Arc::clone(&env.home_dir);
    table.register_typed("install_agent_hooks", move |params: InstallAgentHooksParams, _| {
        let automatic = params.automatic.unwrap_or(false);
        let allow_auto = may_auto_change_hooks();
        if automatic && !allow_auto {
            return Ok(per_agent_hooks::AgentHooksBatchResult {
                results: Vec::new(),
                dsh_bridge: None,
            });
        }
        let home = home_dir().map_err(CommandError::failed)?;
        per_agent_hooks::install_in_with_mode(
            &agent_home,
            &home,
            &params.providers,
            automatic,
            allow_auto,
        )
        .map_err(CommandError::failed)
    })?;

    let agent_home = env.agent_home.clone();
    let home_dir = Arc::clone(&env.home_dir);
    let refuse = Arc::clone(&env.refuse_in_preview);
    table.register_typed("uninstall_agent_hooks", move |params: ProviderParams, _| {
        refuse("remove the agents' hooks").map_err(CommandError::failed)?;
        let home = home_dir().map_err(CommandError::failed)?;
        per_agent_hooks::uninstall_in(&agent_home, &home, &params.provider)
            .map_err(CommandError::failed)
    })?;

    let agent_home = env.agent_home.clone();
    let home_dir = Arc::clone(&env.home_dir);
    table.register_typed("get_agent_hooks_state", move |_: EmptyParams, _| {
        let home = home_dir().map_err(CommandError::failed)?;
        Ok(read_agent_hooks_state_in(&agent_home, &home))
    })?;

    table.register_typed("get_editor_extension_states", move |_: EmptyParams, _| {
        Ok(editor_extension::states())
    })?;

    table.register_typed(
        "install_editor_extension",
        move |params: InstallEditorExtensionParams, _| {
            editor_extension::install(&params.app)?;
            Ok(())
        },
    )?;

    let agent_home = env.agent_home.clone();
    table.register_typed("agent_sessions_in_front", move |params: SessionsInFrontParams, _| {
        Ok(focus::sessions_in_front(Some(&agent_home), &params.sessions))
    })?;

    table.register_typed("get_agent_host_icon", move |params: HostIconParams, _| {
        Ok(host_icon::icon_data_url(&params.path))
    })?;

    let fuyu_home = env.fuyu_home.clone();
    let agent_home = env.agent_home.clone();
    let home_dir = Arc::clone(&env.home_dir);
    table.register_typed("list_agent_sessions", move |params: ListSessionsParams, _| {
        let window_ms = params.window_hours.map(|hours| i64::from(hours.clamp(1, 24)) * 60 * 60 * 1000).unwrap_or_else(host::session_window_ms);
        let home = home_dir().map_err(CommandError::failed)?;
        let read = scan_hub::read(&home, &fuyu_home, &agent_home, window_ms, host::SHARED_MAX_AGE_MS);
        if read.fresh {
            host::observe_scan(&read.scanned.raw, &agent_home, window_ms);
        }
        Ok(read.scanned.listed.clone())
    })?;

    table.register_typed("list_agent_effort_labels", move |_: EmptyParams, _| {
        Ok(BTreeMap::<String, BTreeMap<String, String>>::new())
    })?;

    let fuyu_home = env.fuyu_home.clone();
    let home_dir = Arc::clone(&env.home_dir);
    table.register_typed("get_agent_push_detail", move |params: PushDetailParams, _| {
        if params.provider != "claudeCode" {
            return Ok(push_detail::PushDetail::default());
        }
        let home = match params.remote_host {
            Some(host_name) => {
                remote_sessions::mirrored_home(&fuyu_home, &host_name).ok_or_else(|| {
                    UserError::new(
                        "remoteHosts.unknown",
                        format!("Unknown SSH computer {host_name}."),
                    )
                    .arg("host", host_name)
                })?
            }
            None => home_dir().map_err(|error| {
                UserError::new("internal", "Could not locate your home folder.").detail(error)
            })?,
        };
        Ok(push_detail::claude_transcript(&home, &params.session_id)
            .and_then(|path| session_scan::read_tail(&path))
            .map(|tail| push_detail::claude_push_detail(&tail))
            .unwrap_or_default())
    })?;

    let home_dir = Arc::clone(&env.home_dir);
    table.register_typed("list_ssh_hosts", move |_: EmptyParams, _| {
        let home = home_dir().map_err(|error| {
            UserError::new("internal", "Could not locate your home folder.").detail(error)
        })?;
        let config = fs::read_to_string(home.join(".ssh").join("config")).unwrap_or_default();
        Ok(remote_hosts::ssh_config_hosts(&config))
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("get_agent_remote_hosts", move |_: EmptyParams, _| {
        Ok(remote_sessions::statuses(&fuyu_home))
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("set_agent_remote_hosts", move |params: SetRemoteHostsParams, _| {
        let saved = remote_hosts::write(&fuyu_home, &params.hosts)?;
        remote_sessions::refresh_soon();
        Ok(saved)
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("get_agent_custom_hosts", move |_: EmptyParams, _| {
        Ok(remote_hosts::custom(&fuyu_home))
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("add_agent_remote_host", move |params: AddRemoteHostParams, _| {
        let added = remote_hosts::add_custom(&fuyu_home, &params.host)?;
        remote_sessions::refresh_soon();
        Ok(added)
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("remove_agent_remote_host", move |params: RemoveRemoteHostParams, _| {
        let remaining = remote_hosts::remove_custom(&fuyu_home, &params.name)?;
        remote_sessions::refresh_soon();
        Ok(remaining)
    })?;

    table.register_typed("refresh_agent_remote_hosts", move |_: EmptyParams, _| {
        remote_sessions::refresh_soon();
        Ok(())
    })?;

    let home_dir = Arc::clone(&env.home_dir);
    table.register_typed("get_codex_usage", move |params: CodexUsageParams, _| {
        let home = home_dir().map_err(CommandError::failed)?;
        let ask_openai = params.ask_openai.unwrap_or(false);
        let refresh = params.refresh.unwrap_or(false);
        run_async("get_codex_usage", async move {
            codex_oauth_usage::read_merged(&home, ask_openai, refresh).await
        })
    })?;

    let fuyu_home = env.fuyu_home.clone();
    let home_dir = Arc::clone(&env.home_dir);
    table.register_typed("get_agent_cost", move |_: EmptyParams, _| {
        let home = home_dir().map_err(CommandError::failed)?;
        let now_ms = chrono::Utc::now().timestamp_millis();
        Ok(cost::read(&home, Some(&fuyu_home), now_ms))
    })?;

    let fuyu_home = env.fuyu_home.clone();
    let home_dir = Arc::clone(&env.home_dir);
    table.register_typed("get_agent_token_history", move |_: EmptyParams, _| {
        let home = home_dir().map_err(CommandError::failed)?;
        let now_ms = chrono::Utc::now().timestamp_millis();
        Ok(token_history::read(&home, Some(&fuyu_home), now_ms))
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("get_agent_tide", move |_: EmptyParams, _| {
        let (today, _) = tide::local_day_and_slot(chrono::Utc::now().timestamp_millis());
        Ok(tide::load_tide(&fuyu_home, &today))
    })?;

    table.register_typed("get_agent_session_git_state", move |params: GitStateParams, _| {
        Ok(git_state::cached_state(&params.cwd, params.since))
    })?;

    table.register_typed("open_agent_session_pr", move |params: OpenPrParams, _| {
        git_state::open_pr(&params.cwd).map_err(CommandError::failed)
    })?;

    table.register_typed("get_reply_marker_state", move |_: EmptyParams, _| {
        reply_marker::read_state_now().map_err(CommandError::failed)
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("set_reply_marker", move |params: ReplyMarkerParams, _| {
        reply_marker::set_state_in(Some(&fuyu_home), params.enabled).map_err(CommandError::failed)
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("list_sound_packs", move |_: EmptyParams, _| {
        let disabled = disabled_plugins(&fuyu_home);
        Ok(sound_packs::list_packs_in_home(&fuyu_home, &disabled))
    })?;

    let fuyu_home = env.fuyu_home.clone();
    let events = Arc::clone(&env.events);
    table.register_typed("import_sound_pack", move |params: ImportSoundPackParams, _| {
        let pack = sound_packs::import_pack_in_home(&fuyu_home, params.pack)?;
        events.send(Target::PluginHost, "sounds.packsChanged", json!({}));
        Ok(pack)
    })?;

    let fuyu_home = env.fuyu_home.clone();
    let events = Arc::clone(&env.events);
    table.register_typed("remove_sound_pack", move |params: SoundPackIdParams, _| {
        sound_packs::remove_pack_in_home(&fuyu_home, &params.id)?;
        events.send(Target::PluginHost, "sounds.packsChanged", json!({}));
        Ok(())
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("read_sound_pack_file", move |params: ReadSoundPackFileParams, _| {
        let disabled = disabled_plugins(&fuyu_home);
        Ok(sound_packs::read_pack_file_in_home(
            &fuyu_home,
            &disabled,
            &params.id,
            &params.file,
        )?)
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("get_mcp_setup", move |_: EmptyParams, _| {
        mcp_config::get_setup_in(Some(&fuyu_home)).map_err(CommandError::failed)
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("install_mcp_client", move |params: McpClientParams, _| {
        mcp_config::install_client_in(Some(&fuyu_home), params.client).map_err(CommandError::failed)
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("uninstall_mcp_client", move |params: McpClientParams, _| {
        mcp_config::uninstall_client_in(Some(&fuyu_home), params.client)
            .map_err(CommandError::failed)
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("get_agent_config_dirs", move |_: EmptyParams, _| {
        Ok(config_dirs::get_in(Some(&fuyu_home))?)
    })?;

    let fuyu_home = env.fuyu_home.clone();
    let agent_home = env.agent_home.clone();
    table.register_typed("set_agent_config_dir", move |params: SetConfigDirParams, ctx| {
        Ok(config_dirs::set_in(
            ctx.caller.as_deref().unwrap_or_default(),
            &fuyu_home,
            &agent_home,
            params.provider,
            params.path,
        )?)
    })?;

    let fuyu_home = env.fuyu_home.clone();
    let agent_home = env.agent_home.clone();
    table.register_typed("reset_agent_config_dirs", move |_: EmptyParams, ctx| {
        Ok(config_dirs::reset_in(
            ctx.caller.as_deref().unwrap_or_default(),
            &fuyu_home,
            &agent_home,
        )?)
    })?;

    let home_dir = Arc::clone(&env.home_dir);
    let agent_home = env.agent_home.clone();
    table.register_typed("get_agent_usage", move |_: EmptyParams, _| {
        let home_dir = home_dir().map_err(CommandError::failed)?;
        run_async("get_agent_usage", merged_usage::claude_usage(&home_dir, Some(&agent_home)))
    })?;

    let fuyu_home = env.fuyu_home.clone();
    table.register_typed("get_quota_reset_subs", move |_: EmptyParams, _| Ok(quota_runner::window_subs(&fuyu_home)))?;

    let fuyu_home = env.fuyu_home.clone();
    let events = Arc::clone(&env.events);
    table.register_typed("set_quota_reset_subs", move |params: SetQuotaResetSubsParams, _| {
        let normalized = quota_runner::set_window_subs(&fuyu_home, params.subs).map_err(CommandError::failed)?;
        events.send(Target::Everywhere, quota_runner::QUOTA_RESET_SUBS_UPDATED_EVENT, json!(normalized));
        Ok(normalized)
    })?;

    Ok(())
}
