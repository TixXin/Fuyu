use std::path::Path;

use chrono::{Local, Timelike};

use fuyu_base::user_error::UserError;

use crate::{builtins, cc_connect, outlet};

use super::super::{codex_oauth_usage, cost, env, merged_usage::{self, AgentUsage}, usage};
use super::{
    alerts::{QuotaAgent, UsageSnapshot},
    prefs::{
        cc_connect_notice_text, is_away, AgentPushChannel, AgentPushSettings, AgentSoundSettings,
        QuotaSoundEvent,
    },
    runner_eval::PushDispatch,
};

pub const CC_CONNECT_PLUGIN: &str = "cc-connect";
const QUOTA_LOW_WAV: &[u8] = include_bytes!("../../../../../../ui/assets/sounds/thumb-piano/quotaLow.wav");
const QUOTA_RESET_WAV: &[u8] = include_bytes!("../../../../../../ui/assets/sounds/thumb-piano/quotaReset.wav");

pub fn play_quota_sound(sound_settings: &AgentSoundSettings, event: QuotaSoundEvent) {
    if outlet::paused() || env::game_quiet() {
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
    let _ = fuyu_platform::platform::sound::play(wav);
}

pub fn send_cc_connect(host: &str, project: String, key: String, text: String) -> Result<(), UserError> {
    let path = builtins::config(CC_CONNECT_PLUGIN)
        .get("path")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    if host.is_empty() {
        cc_connect::local::send_message(path, project, key, text)
    } else {
        cc_connect::remote::send_message(host, path.as_deref(), &project, &key, &text)
    }
}

pub fn dispatch_pushes(pushes: Vec<PushDispatch>, push_settings: AgentPushSettings) {
    if pushes.is_empty() || !push_settings.enabled {
        return;
    }
    let spawned = std::thread::Builder::new().name("agent-quota-push".into()).spawn(move || {
        let mut away_checked: Option<bool> = None;
        for notice in pushes {
            if !notice.immediate {
                let away = *away_checked.get_or_insert_with(|| {
                    is_away(
                        push_settings.away_minutes,
                        fuyu_platform::platform::session::is_locked(),
                        fuyu_platform::platform::session::idle_seconds(),
                    )
                });
                if !away {
                    continue;
                }
            }
            match push_settings.channel {
                AgentPushChannel::Bark => {
                    if let Err(error) = env::send_bark(&push_settings, notice.title, notice.body) {
                        eprintln!("failed to push quota notice via Bark: {error}");
                    }
                }
                AgentPushChannel::CcConnect => {
                    if !builtins::is_enabled(CC_CONNECT_PLUGIN) {
                        continue;
                    }
                    for (host, chat) in push_settings.notice_cc_targets() {
                        let platform = chat.key.split(':').next().unwrap_or_default();
                        let text = cc_connect_notice_text(&notice.title, &notice.body, platform);
                        if let Err(error) = send_cc_connect(&host, chat.project, chat.key, text) {
                            eprintln!("failed to push quota notice via cc-connect: {error}");
                        }
                    }
                }
            }
        }
    });
    if let Err(error) = spawned {
        eprintln!("quota notices could not be pushed: {error}");
    }
}

pub async fn fetch_usage_snapshot(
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
        merged_usage::claude_usage(home_dir, Some(agent_dir)).await.ok().flatten()
    };
    let codex = if is_hidden("codex") {
        None
    } else {
        codex_oauth_usage::read_merged(home_dir, ask_codex_openai, false)
            .await
            .ok()
            .flatten()
            .map(usage::AgentUsage::into_typed)
    };
    let antigravity = if is_hidden("antigravity") {
        None
    } else {
        Some(crate::claude_usage::antigravity_usage(false).await)
    };
    let cost_val = if with_cost {
        let home_owned = home_dir.to_path_buf();
        let fuyu_owned = fuyu_home.to_path_buf();
        tokio::task::spawn_blocking(move || cost::read(&home_owned, Some(&fuyu_owned), now))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    UsageSnapshot { claude, codex, antigravity, cost: cost_val, read_at: chrono::Utc::now().timestamp_millis() }
}

pub async fn fetch_provider_usage(
    agent: QuotaAgent,
    home_dir: &Path,
    agent_dir: &Path,
    ask_codex_openai: bool,
) -> Option<AgentUsage> {
    match agent {
        QuotaAgent::Claude => {
            let usage = merged_usage::claude_usage(home_dir, Some(agent_dir)).await.ok().flatten();
            if !usage::needs_fallback(usage.as_ref(), chrono::Utc::now().timestamp_millis()) {
                return usage;
            }
            crate::claude_usage::refresh_claude_usage_within(crate::claude_usage::REFRESH_WAIT).await;
            merged_usage::claude_usage(home_dir, Some(agent_dir)).await.ok().flatten()
        }
        QuotaAgent::Codex => codex_oauth_usage::read_merged(home_dir, ask_codex_openai, true)
            .await
            .ok()
            .flatten()
            .map(usage::AgentUsage::into_typed),
        QuotaAgent::Antigravity => Some(crate::claude_usage::antigravity_usage(true).await),
    }
}
