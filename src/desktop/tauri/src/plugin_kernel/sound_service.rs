use std::path::{Path, PathBuf};

use plugin_base::{host_service, ServeError};
use serde::Serialize;

use crate::{
    agent_status::sound_packs::{self, PACKS_DIR, PLUGINS_V3_DIR, PLUGINS_YML},
    kernel::{self, outlet},
};

const ACK: &[u8] = include_bytes!("../../../ui/assets/sounds/thumb-piano/ack.wav");
const APPROVAL: &[u8] = include_bytes!("../../../ui/assets/sounds/thumb-piano/approval.wav");
const COMPACT: &[u8] = include_bytes!("../../../ui/assets/sounds/thumb-piano/compact.wav");
const COMPLETE: &[u8] = include_bytes!("../../../ui/assets/sounds/thumb-piano/complete.wav");
const ERROR: &[u8] = include_bytes!("../../../ui/assets/sounds/thumb-piano/error.wav");
const IDLE: &[u8] = include_bytes!("../../../ui/assets/sounds/thumb-piano/idle.wav");
const QUESTION: &[u8] = include_bytes!("../../../ui/assets/sounds/thumb-piano/question.wav");
const QUOTA_LOW: &[u8] = include_bytes!("../../../ui/assets/sounds/thumb-piano/quotaLow.wav");
const QUOTA_RESET: &[u8] = include_bytes!("../../../ui/assets/sounds/thumb-piano/quotaReset.wav");
const START: &[u8] = include_bytes!("../../../ui/assets/sounds/thumb-piano/start.wav");

const BUILTIN_PACK_ID: &str = "thumb-piano";
const DEFAULT_VOLUME: f32 = 0.7;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostSoundPlayed {
    pub(crate) played: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostSoundPackSummary {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) name_en: Option<String>,
    pub(crate) events: Vec<String>,
}

pub(crate) fn builtin_wav(event: &str) -> Option<&'static [u8]> {
    match event {
        "start" => Some(START),
        "complete" => Some(COMPLETE),
        "error" => Some(ERROR),
        "approval" | "warning" => Some(APPROVAL),
        "question" => Some(QUESTION),
        "ack" | "notify" => Some(ACK),
        "compact" => Some(COMPACT),
        "idle" => Some(IDLE),
        "quotaLow" => Some(QUOTA_LOW),
        "quotaReset" => Some(QUOTA_RESET),
        _ => None,
    }
}

pub(crate) fn resolve_pack_sound_in(home: &Path, pack_id: &str, event: &str) -> Option<PathBuf> {
    if pack_id == BUILTIN_PACK_ID {
        return None;
    }
    let local_root = home.join(PACKS_DIR);
    let plugins_root = home.join(PLUGINS_V3_DIR);
    let disabled = crate::plugin_kernel::builtins::read_disabled(&plugins_root.join(PLUGINS_YML));
    let (pack, dir) = sound_packs::resolve_pack_in(&local_root, &plugins_root, &disabled, pack_id).ok()?;
    let rel_file = pack.sounds.get(event)?;
    let root = dir.canonicalize().ok()?;
    let path = root.join(rel_file).canonicalize().ok()?;
    (path.starts_with(&root) && path.is_file()).then_some(path)
}

pub(crate) fn local_pack_summaries_in(home: &Path) -> Vec<HostSoundPackSummary> {
    sound_packs::list_local_packs_in(&home.join(PACKS_DIR))
        .into_iter()
        .filter(|pack| !pack.from_plugin)
        .map(|pack| HostSoundPackSummary {
            id: pack.id,
            name: pack.name,
            name_en: pack.name_en,
            events: pack.sounds.into_keys().collect(),
        })
        .collect()
}

pub(crate) fn play_with(
    home: Option<&Path>,
    name: &str,
    pack: Option<&str>,
    volume: Option<f32>,
    quiet: bool,
    play_file: impl FnOnce(&Path, f32) -> Result<(), String>,
    play_bytes: impl FnOnce(&[u8], f32) -> Result<(), String>,
) -> Result<HostSoundPlayed, ServeError> {
    let wav = builtin_wav(name).ok_or_else(|| ServeError::new("bad-params", "The sound is not known."))?;
    let gain = match volume {
        Some(value) if !value.is_finite() || !(0.0..=1.0).contains(&value) => {
            return Err(ServeError::new("bad-params", "The sound volume must be between 0 and 1."));
        }
        Some(value) => value,
        None => DEFAULT_VOLUME,
    };
    if quiet {
        return Ok(HostSoundPlayed { played: false, reason: Some("quiet-hours".into()) });
    }
    let pack = pack.map(str::trim).filter(|id| !id.is_empty());
    if let (Some(home), Some(pack_id)) = (home, pack) {
        if let Some(path) = resolve_pack_sound_in(home, pack_id, name) {
            if play_file(&path, gain).is_ok() {
                return Ok(HostSoundPlayed { played: true, reason: None });
            }
        }
    }
    play_bytes(wav, gain).map_err(|message| ServeError::new("failed", message))?;
    Ok(HostSoundPlayed { played: true, reason: None })
}

pub(crate) fn play_from_host(name: String, pack: Option<String>, volume: Option<f32>) -> Result<HostSoundPlayed, ServeError> {
    let quiet = outlet::paused() || kernel::shell::game_quiet();
    let home = crate::home_dir::current();
    play_with(
        home,
        &name,
        pack.as_deref(),
        volume,
        quiet,
        crate::platform::sound::play_file,
        crate::platform::sound::play_bytes,
    )
}

#[host_service("sounds.packs")]
fn host_sound_packs() -> Vec<HostSoundPackSummary> {
    crate::home_dir::current().map(local_pack_summaries_in).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::{builtin_wav, local_pack_summaries_in, play_with, resolve_pack_sound_in, COMPLETE};

    fn temp_home(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fuyu-sound-service-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_semantic_sound_event_resolves_to_a_valid_wave_file() {
        for event in ["start", "complete", "error", "approval", "question", "ack", "compact", "idle", "quotaLow", "quotaReset", "notify", "warning"] {
            let wav = builtin_wav(event).expect(event);
            assert_eq!((&wav[..4], &wav[8..12]), (&b"RIFF"[..], &b"WAVE"[..]), "{event}");
        }
        assert!(builtin_wav("unknown").is_none());
    }

    #[test]
    fn plays_installed_sound_pack_file_and_falls_back_to_builtin_when_missing() {
        let home = temp_home("pack");
        let pack_dir = home.join("sound-packs").join("lofi");
        fs::create_dir_all(&pack_dir).unwrap();
        fs::write(pack_dir.join("complete.wav"), COMPLETE).unwrap();
        fs::write(
            pack_dir.join("pack.json"),
            r#"{"id":"lofi","name":"Lo-Fi","author":"a","license":"MIT","sounds":{"complete":"complete.wav"}}"#,
        )
        .unwrap();

        let summaries = local_pack_summaries_in(&home);
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].id, "lofi");
        assert_eq!(summaries[0].events, vec!["complete".to_string()]);
        assert!(resolve_pack_sound_in(&home, "lofi", "complete").is_some());
        assert!(resolve_pack_sound_in(&home, "lofi", "error").is_none());

        let mut used_file = None;
        let mut used_bytes = None;
        let played = play_with(
            Some(&home),
            "complete",
            Some("lofi"),
            Some(0.5),
            false,
            |path, vol| {
                used_file = Some((path.to_path_buf(), vol));
                Ok(())
            },
            |_, _| {
                used_bytes = Some(true);
                Ok(())
            },
        )
        .unwrap();
        assert!(played.played);
        assert!(used_file.is_some());
        assert_eq!(used_file.unwrap().1, 0.5);
        assert!(used_bytes.is_none());

        let mut fell_back = false;
        let played_fallback = play_with(
            Some(&home),
            "error",
            Some("lofi"),
            None,
            false,
            |_, _| panic!("missing event should not call play_file"),
            |bytes, vol| {
                fell_back = bytes == builtin_wav("error").unwrap() && (vol - 0.7).abs() < 1e-6;
                Ok(())
            },
        )
        .unwrap();
        assert!(played_fallback.played);
        assert!(fell_back);

        let quiet = play_with(
            Some(&home),
            "complete",
            Some("lofi"),
            Some(0.8),
            true,
            |_, _| panic!("quiet mode must not play"),
            |_, _| panic!("quiet mode must not play"),
        )
        .unwrap();
        assert!(!quiet.played);
        assert_eq!(quiet.reason.as_deref(), Some("quiet-hours"));

        assert!(play_with(Some(&home), "complete", None, Some(1.5), false, |_, _| Ok(()), |_, _| Ok(())).is_err());
        let _ = fs::remove_dir_all(&home);
    }
}
