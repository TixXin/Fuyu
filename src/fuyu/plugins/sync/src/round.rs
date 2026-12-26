use std::sync::Arc;

use crate::{
    categories::SyncCategory,
    clock::Clock,
    config::{
        CategoryState, ConfirmReason, ErrorInfo, SyncBackendKind, SyncConfirm, SyncPhase,
        SyncStatus, UNKNOWN_KEY_ID, load_config, load_or_create_device_id,
    },
    crypto::{DataKey, Keys},
    layout::{
        Cipher, Doc, DocFile, SCHEMA_VERSION, category_path, decode, encode, is_sealed, parse,
        peek_schema_version,
    },
    local_data::{
        LocalLoad, inspect_secrets, load_category_local, save_category_local, set_cat_status,
    },
    merge::{Rules, merge, needs_brake, prune, removed, restamp_edits},
    remote_stage::{PrepareStop, prepare_remote_and_devices},
    services::{Fs, Net, Pace, Secrets, Timer},
    store::{
        LoadProblem, base_doc_path, load_base_doc, load_lan_peers, save_base_doc, save_state,
        set_aside_file, state_at_target,
    },
    transport::{FolderTransport, RemoteBackend, TransportError},
    webdav::WebdavTransport,
    webdav_proto::RateBudget,
};
pub use crate::local_data::refresh_overview;

#[derive(Debug, Clone, Copy, Default)]
pub struct RoundOptions {
    pub allow_deletions: bool,
    pub allow_reset: bool,
    pub allow_plain: bool,
}

pub struct RoundDeps {
    pub fs: Arc<dyn Fs>,
    pub net: Arc<dyn Net>,
    pub secrets: Arc<dyn Secrets>,
    pub timer: Arc<dyn Timer>,
    pub keys: Arc<Keys>,
}

pub struct RoundOutput {
    pub status: SyncStatus,
    pub clock: Clock,
    pub budget: RateBudget,
    pub retry_needed: bool,
}

#[allow(clippy::too_many_arguments)]
pub async fn run_sync_round(
    deps: RoundDeps,
    clock: Clock,
    status: SyncStatus,
    budget: RateBudget,
    now_ms: u64,
    device_name: String,
    system: String,
    options: RoundOptions,
) -> RoundOutput {
    let keys = Arc::clone(&deps.keys);
    let output =
        one_round(deps, clock, status, budget, now_ms, device_name, system, options).await;
    keys.release().await;
    output
}

#[allow(clippy::too_many_arguments)]
async fn one_round(
    deps: RoundDeps,
    mut clock: Clock,
    mut status: SyncStatus,
    budget: RateBudget,
    now_ms: u64,
    device_name: String,
    system: String,
    options: RoundOptions,
) -> RoundOutput {
    let mut pace = Pace::new(Arc::clone(&deps.timer));
    status.skipped_files = 0;

    let (webdav_pass, local_key, key_unreadable, secrets_err) =
        inspect_secrets(&*deps.secrets, &deps.keys).await;

    let config = match load_config(&*deps.fs).await {
        Ok(cfg) => cfg,
        Err(LoadProblem::Unreadable(_)) => {
            status.phase = SyncPhase::Error;
            status.error = Some(ErrorInfo::ConfigUnreadable);
            return RoundOutput { status, clock, budget, retry_needed: true };
        }
        Err(LoadProblem::Damaged(_)) | Err(LoadProblem::TooLarge(_)) => {
            status.phase = SyncPhase::Error;
            status.error = Some(ErrorInfo::ConfigDamaged);
            return RoundOutput { status, clock, budget, retry_needed: false };
        }
    };

    match load_lan_peers(&*deps.fs).await {
        Ok(peers) => status.lan_peers_count = peers.peers.len() as u32,
        Err(LoadProblem::Unreadable(_)) => {
            status.phase = SyncPhase::Error;
            status.error = Some(ErrorInfo::LanPeersUnreadable);
            return RoundOutput { status, clock, budget, retry_needed: true };
        }
        Err(LoadProblem::Damaged(_)) | Err(LoadProblem::TooLarge(_)) => {
            status.phase = SyncPhase::Error;
            status.error = Some(ErrorInfo::LanPeersDamaged);
            return RoundOutput { status, clock, budget, retry_needed: false };
        }
    }

    let device_id = match load_or_create_device_id(&*deps.fs, now_ms).await {
        Ok(id) => id,
        Err(_) => {
            status.phase = SyncPhase::Error;
            status.error = Some(ErrorInfo::DeviceUnreadable);
            return RoundOutput { status, clock, budget, retry_needed: true };
        }
    };
    clock.set_device(&device_id);
    status.device_id = Some(device_id.clone());
    status.apply_config(&config, webdav_pass.is_some(), local_key.is_some());

    match config.active_backend() {
        SyncBackendKind::Off => {
            status.phase = SyncPhase::Off;
            status.error = None;
            status.confirm = None;
            return RoundOutput { status, clock, budget, retry_needed: false };
        }
        SyncBackendKind::Lan => {
            status.phase = SyncPhase::Idle;
            status.error = None;
            status.confirm = None;
            return RoundOutput { status, clock, budget, retry_needed: false };
        }
        SyncBackendKind::Folder | SyncBackendKind::Webdav => {}
    }

    let Some(target) = config.target_key() else {
        status.phase = SyncPhase::Off;
        return RoundOutput { status, clock, budget, retry_needed: false };
    };

    let mut remote = match config.active_backend() {
        SyncBackendKind::Folder => {
            let Some(folder) = config.folder.as_deref() else {
                status.phase = SyncPhase::Error;
                status.error = Some(ErrorInfo::BadFolder);
                return RoundOutput { status, clock, budget, retry_needed: false };
            };
            RemoteBackend::Folder(FolderTransport::new(Arc::clone(&deps.fs), folder))
        }
        SyncBackendKind::Webdav => {
            if let Some(why) = secrets_err.clone()
                && webdav_pass.is_none()
            {
                status.phase = SyncPhase::Error;
                status.error = Some(ErrorInfo::SecretsFailed { why });
                return RoundOutput { status, clock, budget, retry_needed: true };
            }
            let Some(dav_cfg) = config.webdav.as_ref() else {
                status.phase = SyncPhase::Error;
                status.error = Some(ErrorInfo::WebdavUrl);
                return RoundOutput { status, clock, budget, retry_needed: false };
            };
            let Some(pass) = webdav_pass.as_deref() else {
                status.phase = SyncPhase::Error;
                status.error = Some(ErrorInfo::WebdavNeedPass);
                return RoundOutput { status, clock, budget, retry_needed: false };
            };
            match WebdavTransport::new(
                Arc::clone(&deps.net),
                Arc::clone(&deps.fs),
                Arc::clone(&deps.timer),
                &dav_cfg.url,
                &dav_cfg.username,
                pass,
                now_ms,
                budget.clone(),
            ) {
                Ok(dav) => RemoteBackend::Webdav(Box::new(dav)),
                Err(err) => {
                    status.phase = SyncPhase::Error;
                    status.error = Some(err);
                    return RoundOutput { status, clock, budget, retry_needed: false };
                }
            }
        }
        SyncBackendKind::Off | SyncBackendKind::Lan => unreachable!(),
    };

    let finish = |status: SyncStatus, clock: Clock, remote: &RemoteBackend, retry_needed: bool| {
        RoundOutput {
            status,
            clock,
            budget: remote.take_budget().unwrap_or_else(|| budget.clone()),
            retry_needed,
        }
    };

    let fallback_key_id = if key_unreadable {
        Some(UNKNOWN_KEY_ID.to_owned())
    } else {
        local_key.as_ref().map(DataKey::key_id)
    };
    let mut state =
        match state_at_target(&*deps.fs, &target, fallback_key_id.as_deref(), now_ms).await {
            Ok(s) => s,
            Err(why) => {
                status.phase = SyncPhase::Error;
                status.error = Some(ErrorInfo::IoFailed { why });
                return finish(status, clock, &remote, true);
            }
        };

    let prepared = match prepare_remote_and_devices(
        &deps,
        &mut remote,
        &target,
        &device_id,
        &device_name,
        &system,
        now_ms,
        local_key,
        key_unreadable,
        secrets_err,
        options,
        &mut state,
        &mut status,
        &mut pace,
    )
    .await
    {
        Ok(p) => p,
        Err(PrepareStop::Done { retry_needed }) => {
            return finish(status, clock, &remote, retry_needed);
        }
    };

    let cipher = prepared.cipher;
    let remote_device_ids = prepared.remote_device_ids;
    let remote_device_listings = prepared.remote_device_listings;
    let mut remote_files_cache = prepared.remote_files_cache;

    let mut paused_confirm: Option<SyncConfirm> = None;
    let mut saw_cat_error: Option<String> = None;
    let mut saw_cat_newer = false;
    let mut retry_needed = false;

    for cat in SyncCategory::ALL {
        let enabled = config.enabled(cat)
            && (!cat.needs_encryption() || matches!(cipher, Cipher::Encrypted(_)));
        if !enabled {
            let own_cat_path = category_path(&device_id, cat.remote_name());
            if remote_device_listings
                .get(&device_id)
                .is_some_and(|set| set.contains(&format!("{}.json", cat.remote_name())))
            {
                let _ = remote.delete(&own_cat_path, &mut pace).await;
            }
            set_cat_status(&mut status, cat, CategoryState::Off, None, None);
            continue;
        }

        let base = match load_base_doc(&*deps.fs, cat, &mut pace).await {
            Ok(b) => b,
            Err(LoadProblem::Unreadable(why)) => {
                set_cat_status(&mut status, cat, CategoryState::Error, Some(why.clone()), None);
                if saw_cat_error.is_none() {
                    saw_cat_error = Some(why);
                }
                retry_needed = true;
                continue;
            }
            Err(LoadProblem::Damaged(_)) | Err(LoadProblem::TooLarge(_)) => {
                set_aside_file(&*deps.fs, &base_doc_path(cat), &format!("bad-{now_ms}")).await;
                state.restarted.insert(cat.id().to_owned());
                None
            }
        };

        let cat_file_name = format!("{}.json", cat.remote_name());
        let remote_has_cat = remote_device_listings
            .iter()
            .any(|(dev, set)| dev != &device_id && set.contains(&cat_file_name));

        let (mut local_doc, payload) = match load_category_local(
            &deps,
            cat,
            &device_id,
            remote_has_cat,
            base.is_some(),
            now_ms,
            &mut pace,
        )
        .await
        {
            LocalLoad::Ready(doc, payload) => (doc, payload),
            LocalLoad::NotReady => {
                set_cat_status(&mut status, cat, CategoryState::NotReady, None, None);
                continue;
            }
            LocalLoad::Error(why) => {
                set_cat_status(&mut status, cat, CategoryState::Error, Some(why.clone()), None);
                if saw_cat_error.is_none() {
                    saw_cat_error = Some(why);
                }
                retry_needed = true;
                continue;
            }
        };

        let own_cat_path = category_path(&device_id, cat.remote_name());
        let mut own_uploaded: Option<Doc> = None;
        if remote_device_listings
            .get(&device_id)
            .is_some_and(|set| set.contains(&cat_file_name))
        {
            let own_bytes = match remote_files_cache.remove(&own_cat_path) {
                Some(b) => Some(b),
                None => remote.read(&own_cat_path, &mut pace).await.ok().flatten(),
            };
            if let Some(bytes) = own_bytes
                && !(matches!(cipher, Cipher::Plain) && is_sealed(&bytes))
                && let Ok(val) = decode(&own_cat_path, &bytes, &cipher, &deps.keys).await
                && peek_schema_version(&val).unwrap_or(0) <= u64::from(SCHEMA_VERSION)
                && let Ok(df) = parse::<DocFile>(&val)
            {
                own_uploaded = Some(df.into_doc());
            }
        }

        let mut peer_docs: Vec<Doc> = Vec::new();
        let mut cat_newer = false;
        let mut next_seen = state.seen_writes.clone();

        for peer_id in &remote_device_ids {
            if peer_id == &device_id {
                continue;
            }
            if !remote_device_listings
                .get(peer_id)
                .is_some_and(|set| set.contains(&cat_file_name))
            {
                continue;
            }
            let peer_path = category_path(peer_id, cat.remote_name());
            let bytes = match remote_files_cache.remove(&peer_path) {
                Some(b) => b,
                None => match remote.read(&peer_path, &mut pace).await {
                    Ok(Some(b)) => b,
                    Ok(None) => continue,
                    Err(TransportError::Unavailable(info)) => {
                        status.phase = SyncPhase::FolderMissing;
                        status.error = Some(info);
                        return finish(status, clock, &remote, true);
                    }
                    Err(TransportError::Failed(_)) => {
                        status.skipped_files += 1;
                        continue;
                    }
                },
            };
            if matches!(cipher, Cipher::Plain) && is_sealed(&bytes) {
                continue;
            }
            if peek_schema_version(&bytes).is_some_and(|v| v > u64::from(SCHEMA_VERSION)) {
                cat_newer = true;
                break;
            }
            let val = match decode(&peer_path, &bytes, &cipher, &deps.keys).await {
                Ok(v) => v,
                Err(_) => {
                    status.skipped_files += 1;
                    continue;
                }
            };
            if peek_schema_version(&val).is_some_and(|v| v > u64::from(SCHEMA_VERSION)) {
                cat_newer = true;
                break;
            }
            let df: DocFile = match parse(&val) {
                Ok(d) => d,
                Err(_) => {
                    status.skipped_files += 1;
                    continue;
                }
            };
            let seen_key = format!("{peer_id}/{}", cat.remote_name());
            if df.written_at > 0 {
                if state
                    .seen_writes
                    .get(&seen_key)
                    .is_some_and(|&prev| df.written_at < prev)
                {
                    status.skipped_files += 1;
                    continue;
                }
                next_seen.insert(seen_key, df.written_at);
            }
            let doc = df.into_doc();
            for stamp in doc.stamps() {
                clock.observe(stamp, now_ms);
            }
            peer_docs.push(doc);
        }

        if cat_newer {
            saw_cat_newer = true;
            set_cat_status(&mut status, cat, CategoryState::NewerVersion, None, None);
            continue;
        }

        for stamp in local_doc.stamps() {
            clock.observe(stamp, now_ms);
        }
        if let Some(base_doc) = &base {
            restamp_edits(
                &mut local_doc,
                base_doc,
                own_uploaded.as_ref(),
                &device_id,
                now_ms,
            );
        }

        let first = base.is_none();
        let keeps_pinned = state.restarted.contains(cat.id()) || state.synced_once;
        let pinned_fn = |entry_id: &str| cat.is_pinned_entry(entry_id);
        let rules = Rules {
            first,
            keeps_pinned,
            pinned: &pinned_fn,
        };

        let mut merged = local_doc.clone();
        for peer_doc in &peer_docs {
            pace.spend(peer_doc.entries.len().saturating_mul(128)).await;
            merged = merge(&merged, peer_doc, base.as_ref(), &rules, &mut || {
                clock.tick(now_ms)
            });
        }
        cat.tidy(&mut merged, &mut || clock.tick(now_ms));
        prune(&mut merged, now_ms);

        let removed_count = removed(&local_doc, &merged);
        if !options.allow_deletions && needs_brake(&local_doc, removed_count) {
            set_cat_status(&mut status, cat, CategoryState::NeedsConfirm, None, None);
            if paused_confirm.is_none() {
                paused_confirm = Some(SyncConfirm {
                    reason: ConfirmReason::ManyDeletions,
                    category: Some(cat),
                    removed: removed_count,
                    total: local_doc.entries.len(),
                });
            }
            continue;
        }

        if let Err(why) = save_category_local(&deps, cat, payload, &merged, &mut pace).await {
            set_cat_status(&mut status, cat, CategoryState::Error, Some(why.clone()), None);
            if saw_cat_error.is_none() {
                saw_cat_error = Some(why);
            }
            retry_needed = true;
            continue;
        }

        let base_to_save = cat.base_doc(&merged);
        if let Err(why) = save_base_doc(&*deps.fs, cat, &base_to_save, &mut pace).await {
            set_cat_status(&mut status, cat, CategoryState::Error, Some(why.clone()), None);
            if saw_cat_error.is_none() {
                saw_cat_error = Some(why);
            }
            retry_needed = true;
            continue;
        }
        state.restarted.remove(cat.id());

        if own_uploaded.as_ref() != Some(&merged) {
            let doc_file = DocFile {
                schema_version: SCHEMA_VERSION,
                category: cat.remote_name().into(),
                device_id: device_id.clone(),
                written_at: now_ms,
                entries: merged.entries,
                tombstones: merged.tombstones,
                notes: merged.notes,
            };
            match encode(&own_cat_path, SCHEMA_VERSION, &doc_file, &cipher, &deps.keys).await {
                Ok(bytes) => {
                    if let Err(err) = remote.write(&own_cat_path, &bytes, &mut pace).await {
                        match err {
                            TransportError::Unavailable(info) => {
                                status.phase = SyncPhase::FolderMissing;
                                status.error = Some(info);
                                return finish(status, clock, &remote, true);
                            }
                            TransportError::Failed(info) => {
                                set_cat_status(&mut status, cat, CategoryState::Error, None, None);
                                status.phase = SyncPhase::Error;
                                status.error = Some(info);
                                return finish(status, clock, &remote, false);
                            }
                        }
                    }
                }
                Err(why) => {
                    set_cat_status(&mut status, cat, CategoryState::Error, Some(why.clone()), None);
                    if saw_cat_error.is_none() {
                        saw_cat_error = Some(why);
                    }
                    continue;
                }
            }
        }

        state.seen_writes = next_seen;
        set_cat_status(&mut status, cat, CategoryState::Ok, None, Some(now_ms));
    }

    if paused_confirm.is_none() {
        state.synced_once = true;
        state.last_sync_at = now_ms;
    }
    let _ = save_state(&*deps.fs, &state).await;

    if let Some(confirm) = paused_confirm {
        status.phase = SyncPhase::NeedsConfirm;
        status.confirm = Some(confirm);
        status.error = None;
    } else if saw_cat_newer {
        status.phase = SyncPhase::NewerVersion;
        status.confirm = None;
        status.error = None;
    } else if let Some(why) = saw_cat_error {
        status.phase = SyncPhase::Error;
        status.confirm = None;
        status.error = Some(ErrorInfo::IoFailed { why });
    } else {
        status.phase = SyncPhase::Idle;
        status.confirm = None;
        status.error = None;
        status.last_sync_at = Some(now_ms);
    }

    finish(status, clock, &remote, retry_needed)
}
