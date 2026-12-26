use std::{collections::BTreeMap, sync::Arc};

use fuyu_contracts_planner::todos;
use fuyu_plugin::{Failure, api::Caller};
use fuyu_system_machine::secrets::{Get as SecretGet, List as SecretList};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    categories::{
        SecretStamps, SyncCategory, reconcile_plugin_secrets_doc, records_doc, records_from,
        secret_entry_id, tombstone_list,
    },
    clock::{Clock, Tombstone},
    config::{
        CategoryState, ENCRYPTION_DATA_KEY_SECRET, ErrorInfo, LOCAL_MIRROR_DIR, STAMPS_FILE,
        SyncPhase, SyncStatus, WEBDAV_PASSWORD_SECRET, load_config, load_or_create_device_id,
    },
    crypto::DataKey,
    e2ee::get_secret_opt,
    layout::Doc,
    round::RoundDeps,
    services::{Fs, Pace, Secrets},
    store::{
        LoadProblem, load_json_typed, load_lan_peers, read_bytes_chunked, set_aside_file,
        write_bytes_atomic,
    },
    todos_sync::{TodosLoad, load_todos_local, save_todos_local},
};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MirrorRecords {
    #[serde(default)]
    items: Vec<Value>,
    #[serde(default)]
    tombstones: Vec<Tombstone>,
}

pub enum LocalPayload {
    Todos {
        mirror: Value,
        live: Option<todos::Listing>,
    },
    PluginSecrets {
        stamps: SecretStamps,
    },
    MirrorRecords(Vec<Value>),
    MirrorDoc,
}

pub enum LocalLoad {
    Ready(Doc, LocalPayload),
    NotReady,
    Error(String),
}

pub fn mirror_path(cat: SyncCategory) -> String {
    format!("{LOCAL_MIRROR_DIR}/{}.json", cat.remote_name())
}

pub async fn inspect_secrets(
    secrets: &dyn Secrets,
) -> (Option<String>, Option<DataKey>, bool, Option<String>) {
    let mut err_msg = None;
    let webdav_pass = match get_secret_opt(secrets, WEBDAV_PASSWORD_SECRET).await {
        Ok(val) => val,
        Err(ErrorInfo::SecretsFailed { why }) => {
            err_msg = Some(why);
            None
        }
        Err(_) => None,
    };
    let (local_key, key_unreadable) =
        match get_secret_opt(secrets, ENCRYPTION_DATA_KEY_SECRET).await {
            Ok(Some(hex)) => (DataKey::from_hex(&hex), false),
            Ok(None) => (None, false),
            Err(ErrorInfo::SecretsFailed { why }) => {
                if err_msg.is_none() {
                    err_msg = Some(why);
                }
                (None, true)
            }
            Err(_) => (None, false),
        };
    (webdav_pass, local_key, key_unreadable, err_msg)
}

pub async fn refresh_overview(
    fs: Arc<dyn Fs>,
    secrets: Arc<dyn Secrets>,
    mut prev: SyncStatus,
    now_ms: u64,
) -> (SyncStatus, bool) {
    let (webdav_pass, local_key, _, _) = inspect_secrets(&*secrets).await;
    let config = match load_config(&*fs).await {
        Ok(cfg) => cfg,
        Err(LoadProblem::Unreadable(_)) => {
            prev.phase = SyncPhase::Error;
            prev.error = Some(ErrorInfo::ConfigUnreadable);
            return (prev, true);
        }
        Err(LoadProblem::Damaged(_)) | Err(LoadProblem::TooLarge(_)) => {
            prev.phase = SyncPhase::Error;
            prev.error = Some(ErrorInfo::ConfigDamaged);
            return (prev, false);
        }
    };
    match load_lan_peers(&*fs).await {
        Ok(peers) => prev.lan_peers_count = peers.peers.len() as u32,
        Err(LoadProblem::Unreadable(_)) => {
            prev.phase = SyncPhase::Error;
            prev.error = Some(ErrorInfo::LanPeersUnreadable);
            return (prev, true);
        }
        Err(LoadProblem::Damaged(_)) | Err(LoadProblem::TooLarge(_)) => {
            prev.phase = SyncPhase::Error;
            prev.error = Some(ErrorInfo::LanPeersDamaged);
            return (prev, false);
        }
    }
    if let Ok(dev_id) = load_or_create_device_id(&*fs, now_ms).await {
        prev.device_id = Some(dev_id);
    }
    prev.apply_config(&config, webdav_pass.is_some(), local_key.is_some());
    (prev, false)
}

#[allow(clippy::too_many_arguments)]
pub async fn load_category_local(
    deps: &RoundDeps,
    cat: SyncCategory,
    device_id: &str,
    remote_has_cat: bool,
    has_base: bool,
    clock: &mut Clock,
    now_ms: u64,
    pace: &mut Pace,
) -> LocalLoad {
    match cat {
        SyncCategory::Todos => {
            match load_todos_local(&*deps.fs, &*deps.todos, &*deps.notes, clock, now_ms, pace).await
            {
                TodosLoad::Ready { mirror, live } => {
                    let doc = crate::todos_sync::todos_to_doc(&mirror, device_id);
                    LocalLoad::Ready(doc, LocalPayload::Todos { mirror, live })
                }
                TodosLoad::NotReady => LocalLoad::NotReady,
                TodosLoad::Error(why) => LocalLoad::Error(why),
            }
        }
        SyncCategory::PluginSecrets => {
            let mut stamps = match load_json_typed::<SecretStamps>(&*deps.fs, STAMPS_FILE).await {
                Ok(Some(s)) => s,
                Ok(None) => SecretStamps::default(),
                Err(LoadProblem::Unreadable(why)) => return LocalLoad::Error(why),
                Err(LoadProblem::Damaged(_)) | Err(LoadProblem::TooLarge(_)) => {
                    set_aside_file(&*deps.fs, STAMPS_FILE, &format!("bad-{now_ms}")).await;
                    SecretStamps::default()
                }
            };
            let mut listed_map: BTreeMap<String, String> = BTreeMap::new();
            let mirror = mirror_path(cat);
            match read_bytes_chunked(&*deps.fs, &mirror, Some(pace)).await {
                Ok(Some(bytes)) => {
                    let stripped = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
                    if let Ok(map) = serde_json::from_slice::<BTreeMap<String, String>>(stripped) {
                        listed_map.extend(map);
                    }
                }
                Ok(None) => {}
                Err(LoadProblem::Unreadable(why)) => return LocalLoad::Error(why),
                Err(LoadProblem::TooLarge(s)) => {
                    return LocalLoad::Error(format!("{mirror} too large ({s})"));
                }
                Err(LoadProblem::Damaged(_)) => {
                    set_aside_file(&*deps.fs, &mirror, &format!("bad-{now_ms}")).await;
                }
            }
            if let Ok(names) = deps
                .secrets
                .list(Caller::default(), SecretList { plugin: None })
                .await
            {
                for name in names.names {
                    if name == WEBDAV_PASSWORD_SECRET || name == ENCRYPTION_DATA_KEY_SECRET {
                        continue;
                    }
                    if let Ok(sec) = deps
                        .secrets
                        .get(
                            Caller::default(),
                            SecretGet {
                                name: name.clone(),
                                plugin: None,
                            },
                        )
                        .await
                        && !sec.value.is_empty()
                    {
                        listed_map.insert(secret_entry_id("@fuyu/sync", &name), sec.value);
                    }
                }
            }
            let mut vault_cache: BTreeMap<String, Option<String>> = BTreeMap::new();
            for id in stamps.entries.keys() {
                if listed_map.contains_key(id) {
                    continue;
                }
                if let Some((plugin, name)) = id.split_once('#') {
                    let plugin_opt = (plugin != "@fuyu/sync").then(|| plugin.to_owned());
                    match deps
                        .secrets
                        .get(
                            Caller::default(),
                            SecretGet {
                                name: name.to_owned(),
                                plugin: plugin_opt,
                            },
                        )
                        .await
                    {
                        Ok(sec) => {
                            vault_cache.insert(id.clone(), Some(sec.value));
                        }
                        Err(f) if f.code == Failure::NOT_FOUND => {
                            vault_cache.insert(id.clone(), None);
                        }
                        Err(f) => return LocalLoad::Error(f.message),
                    }
                }
            }
            let doc = match reconcile_plugin_secrets_doc(
                &listed_map,
                &|plugin, name| {
                    let key = secret_entry_id(plugin, name);
                    Ok(vault_cache.get(&key).cloned().flatten())
                },
                &mut stamps,
                &mut || clock.tick(now_ms),
            ) {
                Ok(doc) => doc,
                Err(why) => return LocalLoad::Error(why),
            };
            if doc.entries.is_empty() && doc.tombstones.is_empty() && !remote_has_cat && !has_base {
                return LocalLoad::NotReady;
            }
            LocalLoad::Ready(doc, LocalPayload::PluginSecrets { stamps })
        }
        _ => {
            let path = mirror_path(cat);
            let bytes = match read_bytes_chunked(&*deps.fs, &path, Some(pace)).await {
                Ok(Some(b)) => b,
                Ok(None) => {
                    if remote_has_cat || has_base {
                        return LocalLoad::Ready(Doc::default(), LocalPayload::MirrorDoc);
                    }
                    return LocalLoad::NotReady;
                }
                Err(LoadProblem::Unreadable(why)) => return LocalLoad::Error(why),
                Err(LoadProblem::TooLarge(s)) => {
                    return LocalLoad::Error(format!("{path} exceeds limit ({s} bytes)"));
                }
                Err(LoadProblem::Damaged(_)) => {
                    set_aside_file(&*deps.fs, &path, &format!("bad-{now_ms}")).await;
                    if remote_has_cat || has_base {
                        return LocalLoad::Ready(Doc::default(), LocalPayload::MirrorDoc);
                    }
                    return LocalLoad::NotReady;
                }
            };
            let stripped = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
            let val: Value = match serde_json::from_slice(stripped) {
                Ok(v) => v,
                Err(_) => {
                    set_aside_file(&*deps.fs, &path, &format!("bad-{now_ms}")).await;
                    return LocalLoad::Ready(Doc::default(), LocalPayload::MirrorDoc);
                }
            };
            if val.get("items").is_some() {
                let parsed: MirrorRecords =
                    serde_json::from_value(val).unwrap_or(MirrorRecords {
                        items: Vec::new(),
                        tombstones: Vec::new(),
                    });
                let doc = records_doc(&parsed.items, &parsed.tombstones, device_id);
                LocalLoad::Ready(doc, LocalPayload::MirrorRecords(parsed.items))
            } else {
                let doc: Doc = serde_json::from_value(val).unwrap_or_default();
                LocalLoad::Ready(doc, LocalPayload::MirrorDoc)
            }
        }
    }
}

pub async fn save_category_local(
    deps: &RoundDeps,
    cat: SyncCategory,
    payload: LocalPayload,
    merged: &Doc,
    pace: &mut Pace,
) -> Result<(), String> {
    match payload {
        LocalPayload::Todos { mirror, live } => {
            save_todos_local(
                &*deps.fs,
                &*deps.todos,
                &*deps.notes,
                &mirror,
                merged,
                live.as_ref(),
                pace,
            )
            .await
        }
        LocalPayload::PluginSecrets { mut stamps } => {
            stamps.tombstones.clone_from(&merged.tombstones);
            let mut mirror_secrets: BTreeMap<String, String> = BTreeMap::new();
            let salt = stamps.salt.clone();
            for (id, entry) in &merged.entries {
                if let Some(val) = entry.value.get("value").and_then(Value::as_str) {
                    mirror_secrets.insert(id.clone(), val.to_owned());
                    if !salt.is_empty() {
                        stamps.entries.insert(
                            id.clone(),
                            crate::categories::SecretStamp {
                                digest: crate::categories::salted_digest(&salt, val),
                                updated_at: entry.updated_at.clone(),
                            },
                        );
                    }
                }
            }
            stamps
                .entries
                .retain(|id, _| merged.entries.contains_key(id));
            let stamps_bytes = serde_json::to_vec(&stamps).map_err(|e| e.to_string())?;
            write_bytes_atomic(&*deps.fs, STAMPS_FILE, &stamps_bytes, Some(pace))
                .await
                .map_err(|e| e.message)?;
            let mirror_bytes = serde_json::to_vec(&mirror_secrets).map_err(|e| e.to_string())?;
            write_bytes_atomic(&*deps.fs, &mirror_path(cat), &mirror_bytes, Some(pace))
                .await
                .map_err(|e| e.message)
        }
        LocalPayload::MirrorRecords(local_items) => {
            let next_items = records_from(merged, &local_items);
            let tombstones = tombstone_list(&merged.tombstones);
            let wrapped = MirrorRecords {
                items: next_items,
                tombstones,
            };
            let bytes = serde_json::to_vec(&wrapped).map_err(|e| e.to_string())?;
            write_bytes_atomic(&*deps.fs, &mirror_path(cat), &bytes, Some(pace))
                .await
                .map_err(|e| e.message)
        }
        LocalPayload::MirrorDoc => {
            let bytes = serde_json::to_vec(merged).map_err(|e| e.to_string())?;
            write_bytes_atomic(&*deps.fs, &mirror_path(cat), &bytes, Some(pace))
                .await
                .map_err(|e| e.message)
        }
    }
}

pub fn set_cat_status(
    status: &mut SyncStatus,
    cat: SyncCategory,
    state: CategoryState,
    message: Option<String>,
    synced_at: Option<u64>,
) {
    if let Some(slot) = status.categories.iter_mut().find(|c| c.category == cat) {
        slot.state = state;
        slot.message = message;
        if let Some(at) = synced_at {
            slot.last_sync_at = Some(at);
        }
    }
}
