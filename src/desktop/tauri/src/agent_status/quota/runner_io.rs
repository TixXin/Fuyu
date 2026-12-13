use std::path::Path;

use chrono::{Local, Timelike};
use tauri::AppHandle;

use crate::{
    kernel::{self, outlet},
    plugin_kernel::builtins,
};

use super::super::{
    codex_oauth_usage, cost,
    usage::{self, AgentUsage},
};
use super::{
    alerts::{QuotaAgent, ReminderTarget, UsageSnapshot},
    prefs::{
        cc_connect_notice_text, is_away, AgentPushChannel, AgentPushSettings, AgentSoundSettings,
        QuotaSoundEvent,
    },
    runner_eval::PushDispatch,
};

const PUSH_GROUP: &str = "Fuyu";
const QUOTA_LOW_WAV: &[u8] = include_bytes!("../../../../ui/assets/sounds/thumb-piano/quotaLow.wav");
const QUOTA_RESET_WAV: &[u8] = include_bytes!("../../../../ui/assets/sounds/thumb-piano/quotaReset.wav");

pub(super) fn play_quota_sound(sound_settings: &AgentSoundSettings, event: QuotaSoundEvent) {
    if outlet::paused() || kernel::shell::game_quiet() {
        return;
    }
    let local_now = Local::now();
    let minute = local_now.hour() * 60 + local_now.minute();
    if !sound_settings.allows(event, minute) {
        return;
    }
    let wav = match event {
        QuotaSoundEvent::QuotaLow => QUOTA_LOW_WAV,
        QuotaSoundEvent::QuotaReset => QUOTA_RESET_WAV,
    };
    let _ = crate::platform::sound::play(wav);
}

pub(super) fn dispatch_pushes(pushes: Vec<PushDispatch>, push_settings: AgentPushSettings) {
    if pushes.is_empty() || !push_settings.enabled {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let mut away_checked: Option<bool> = None;
        for notice in pushes {
            if !notice.immediate {
                let away = *away_checked.get_or_insert_with(|| {
                    is_away(
                        push_settings.away_minutes,
                        crate::platform::session::is_locked(),
                        crate::platform::session::idle_seconds(),
                    )
                });
                if !away {
                    continue;
                }
            }
            match push_settings.channel {
                AgentPushChannel::Bark => {
                    if let Err(error) = crate::phone_push::send_bark_push(
                        push_settings.server.clone(),
                        notice.title,
                        notice.body,
                        PUSH_GROUP.to_owned(),
                    )
                    .await
                    {
                        eprintln!("failed to push quota notice via Bark: {error}");
                    }
                }
                AgentPushChannel::CcConnect => {
                    if !builtins::is_enabled("cc-connect") {
                        continue;
                    }
                    let cc_path = builtins::config("cc-connect")
                        .get("path")
                        .and_then(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                        .map(str::to_owned);
                    let targets = push_settings.notice_cc_targets();
                    for (host, chat) in targets {
                        let platform = chat.key.split(':').next().unwrap_or_default();
                        let text = cc_connect_notice_text(&notice.title, &notice.body, platform);
                        let result = if host.is_empty() {
                            crate::cc_connect::local::send_cc_connect_message(
                                cc_path.clone(),
                                chat.project,
                                chat.key,
                                text,
                            )
                            .await
                        } else {
                            crate::cc_connect::remote::send_cc_connect_remote_message(
                                host,
                                cc_path.clone(),
                                chat.project,
                                chat.key,
                                text,
                            )
                            .await
                        };
                        if let Err(error) = result {
                            eprintln!("failed to push quota notice via cc-connect: {error}");
                        }
                    }
                }
            }
        }
    });
}

pub(super) async fn fetch_usage_snapshot(
    home_dir: &Path,
    fuyu_home: &Path,
    agent_dir: &Path,
    hidden_providers: &[String],
    with_cost: bool,
    ask_codex_openai: bool,
    now: i64,
) -> UsageSnapshot {
    let is_hidden = |id: &str| hidden_providers.iter().any(|item| item == id);
    let claude = if is_hidden("claudeCode") {
        None
    } else {
        usage::claude_usage(home_dir, Some(agent_dir)).await.ok().flatten()
    };
    let codex = if is_hidden("codex") {
        None
    } else {
        codex_oauth_usage::read_merged(home_dir, ask_codex_openai, false).await.ok().flatten()
    };
    let antigravity = if is_hidden("antigravity") {
        None
    } else {
        Some(crate::claude_usage::antigravity_usage(false).await)
    };
    let cost_val = if with_cost {
        let home_owned = home_dir.to_path_buf();
        let fuyu_owned = fuyu_home.to_path_buf();
        tauri::async_runtime::spawn_blocking(move || cost::read(&home_owned, Some(&fuyu_owned), now))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    UsageSnapshot { claude, codex, antigravity, cost: cost_val, read_at: chrono::Utc::now().timestamp_millis() }
}

pub(super) async fn fetch_provider_usage(
    agent: QuotaAgent,
    home_dir: &Path,
    agent_dir: &Path,
    ask_codex_openai: bool,
) -> Option<AgentUsage> {
    match agent {
        QuotaAgent::Claude => usage::claude_usage(home_dir, Some(agent_dir)).await.ok().flatten(),
        QuotaAgent::Codex => codex_oauth_usage::read_merged(home_dir, ask_codex_openai, true).await.ok().flatten(),
        QuotaAgent::Antigravity => Some(crate::claude_usage::antigravity_usage(true).await),
    }
}

pub(super) fn execute_reminder_target(app: &AppHandle, target: ReminderTarget) {
    match target {
        ReminderTarget::OpenUrl(url) => {
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) = tauri_plugin_opener::open_url(&url, None::<&str>) {
                    eprintln!("failed to open agent reset link: {error}");
                }
            });
        }
        ReminderTarget::OpenAgentsPage => {
            let _ = crate::island::entry::open(app, crate::island::entry::Reveal::Show, "agent-notification-opened", "quota");
        }
        ReminderTarget::OpenAgentConnectSettings => {
            if let Err(error) = crate::settings_window::open_section(app, "agentConnect") {
                eprintln!("failed to open agent connect settings: {error}");
            }
        }
    }
}
