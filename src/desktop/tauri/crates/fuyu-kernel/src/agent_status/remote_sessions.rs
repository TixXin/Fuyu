use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    path::{Component, Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, UNIX_EPOCH},
};

use serde::Serialize;

use super::remote_fetch::{write_island_config, Connection, Forward, RemoteFile, Reply, TAIL_BYTES};
use super::notifications::saved_notifications_in;
use super::remote_hosts::{self, SshTarget};
use super::remote_setup::{LEGACY_REMOTE_NOTIFICATIONS_DIR, REMOTE_NOTIFICATIONS_DIR};
use super::session_host::SessionHost;
use super::session_scan;
use super::sessions::AgentSessionSummary;
use super::snapshot::current_unix_millis;
use crate::agent_approval::remote_hooks;

pub const MIRROR_DIR: &str = "remote-sessions";
const REFRESH_MS: i64 = 3_000;
const RETRY_AFTER_ERROR_MS: i64 = 60_000;
pub const HOOKS_OUTDATED: &str = "The approval hooks on the remote host are outdated";
pub const CLOCK_OFF: &str = "The clock on the remote host is more than 5 minutes off";

#[derive(Default)]
struct HostState {
    files: HashMap<String, MirroredFile>,
    registry: Option<HashSet<String>>,
    in_flight: bool,
    attempted_at: i64,
    fetched_at: Option<i64>,
    error: Option<String>,
    approval_error: Option<String>,
    sessions: usize,
}

struct MirroredFile {
    remote: RemoteFile,
    head: Vec<u8>,
}

static HOSTS: Mutex<Option<HashMap<String, HostState>>> = Mutex::new(None);
static CONNECTIONS: Mutex<Option<HashMap<String, Connection>>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RemoteHostStatus {
    host: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "number | null"))]
    fetched_at: Option<i64>,
    error: Option<String>,
    fetching: bool,
    sessions: usize,
    approval_error: Option<String>,
}

pub fn sessions(app_dir: &Path, window_ms: i64) -> Vec<AgentSessionSummary> {
    if !super::env::agent_switched_on() {
        return Vec::new();
    }
    let targets = remote_hosts::chosen_targets(app_dir);
    let hosts: Vec<String> = targets.iter().map(|(host, _)| host.clone()).collect();
    let now = current_unix_millis();
    {
        let mut states = HOSTS.lock().unwrap_or_else(PoisonError::into_inner);
        let states = states.get_or_insert_with(HashMap::new);
        states.retain(|host, _| hosts.contains(host));
        if let Some(connections) = CONNECTIONS.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
            connections.retain(|host, _| hosts.contains(host));
        }
        for (host, target) in targets {
            let state = states.entry(host.clone()).or_default();
            let wait = if state.error.is_some() { RETRY_AFTER_ERROR_MS } else { REFRESH_MS };
            if !state.in_flight && now - state.attempted_at >= wait {
                state.in_flight = true;
                state.attempted_at = now;
                let app_dir = app_dir.to_path_buf();
                std::thread::spawn(move || fetch(&host, &target, &app_dir, window_ms));
            }
        }
    }
    let registries: HashMap<String, Option<HashSet<String>>> = {
        let states = HOSTS.lock().unwrap_or_else(PoisonError::into_inner);
        let states = states.as_ref();
        hosts.iter().map(|host| (host.clone(), states.and_then(|states| states.get(host)?.registry.clone()))).collect()
    };
    let mut all = Vec::new();
    let mut counts = Vec::new();
    for host in &hosts {
        let registry = registries.get(host).cloned().flatten();
        let root = mirror_root(app_dir, host);
        let (dir, legacy) = (root.join(REMOTE_NOTIFICATIONS_DIR), root.join(LEGACY_REMOTE_NOTIFICATIONS_DIR));
        let saved = saved_notifications_in(&[&dir, &legacy], now, false);
        let mut found = session_scan::list_mirrored_sessions(&root, &saved, window_ms, registry);
        for session in &mut found {
            session.host = Some(SessionHost { name: host.clone(), exe: None, kind: "remote" });
            session.remote_host = Some(host.clone());
        }
        counts.push((host, found.len()));
        all.extend(found);
    }
    if let Some(states) = HOSTS.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        for (host, count) in counts {
            if let Some(state) = states.get_mut(host) {
                state.sessions = count;
            }
        }
    }
    all
}

pub fn statuses(app_dir: &Path) -> Vec<RemoteHostStatus> {
    let states = HOSTS.lock().unwrap_or_else(PoisonError::into_inner);
    remote_hosts::read(app_dir)
        .into_iter()
        .map(|host| {
            let state = states.as_ref().and_then(|states| states.get(&host));
            RemoteHostStatus {
                fetched_at: state.and_then(|state| state.fetched_at),
                error: state.and_then(|state| state.error.clone()),
                fetching: state.is_some_and(|state| state.in_flight),
                sessions: state.map_or(0, |state| state.sessions),
                approval_error: state
                    .and_then(|state| state.approval_error.clone())
                    .or_else(|| remote_hooks::clock_off(&host).then(|| CLOCK_OFF.to_string()))
                    .or_else(|| remote_hooks::outdated(&host).then(|| HOOKS_OUTDATED.to_string())),
                host,
            }
        })
        .collect()
}

pub fn refresh_soon() {
    CONNECTIONS.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(states) = HOSTS.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        for state in states.values_mut() {
            state.attempted_at = 0;
        }
    }
}

pub fn close_all() {
    CONNECTIONS.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(states) = HOSTS.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        for state in states.values_mut() {
            state.attempted_at = 0;
        }
    }
}

pub fn connected() -> bool {
    CONNECTIONS.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(|connections| !connections.is_empty())
}

fn mirror_root(app_dir: &Path, host: &str) -> PathBuf {
    app_dir.join(MIRROR_DIR).join(host)
}

pub fn mirrored_home(app_dir: &Path, host: &str) -> Option<PathBuf> {
    let plain = !host.is_empty() && host != "." && host != ".." && !host.contains(['/', '\\', ':']);
    Some(mirror_root(app_dir, host)).filter(|root| plain && root.is_dir())
}

fn fetch(host: &str, target: &SshTarget, app_dir: &Path, window_ms: i64) {
    let known: HashMap<String, RemoteFile> = {
        let states = HOSTS.lock().unwrap_or_else(PoisonError::into_inner);
        states
            .as_ref()
            .and_then(|states| states.get(host))
            .map(|state| state.files.iter().map(|(path, file)| (path.clone(), file.remote.clone())).collect())
            .unwrap_or_default()
    };
    let open = CONNECTIONS.lock().unwrap_or_else(PoisonError::into_inner).as_mut().and_then(|connections| connections.remove(host));
    let reused = open.is_some();
    let mut approval_error = None;
    let result = open.map_or_else(|| open_connection(host, target, app_dir, &mut approval_error), Ok).and_then(|mut connection| {
        let replies = connection.fetch(window_ms / 60_000, &known)?;
        Ok((connection, replies))
    });
    let result = result.map(|(connection, replies)| {
        approval_error = approval_error.take().or_else(|| connection.forward_error());
        if super::env::agent_switched_on() {
            CONNECTIONS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new).insert(host.to_string(), connection);
        }
        apply(&mirror_root(app_dir, host), host, replies)
    });

    let mut states = HOSTS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(state) = states.as_mut().and_then(|states| states.get_mut(host)) {
        state.in_flight = false;
        match result {
            Ok((files, registry)) => {
                state.files = files;
                state.registry = registry;
                state.fetched_at = Some(current_unix_millis());
                state.error = None;
                if !reused || approval_error.is_some() {
                    state.approval_error = approval_error;
                }
            }
            Err(error) => state.error = Some(error),
        }
    }
}

fn open_connection(host: &str, target: &SshTarget, app_dir: &Path, approval_error: &mut Option<String>) -> Result<Connection, String> {
    let endpoint = crate::agent_approval::endpoint()
        .map(|endpoint| endpoint.port)
        .zip(crate::agent_approval::remote_hook_token(host));
    let Some((port, token)) = endpoint else {
        *approval_error = Some("The approval endpoint is not running".into());
        return Connection::open(target, None, None);
    };
    let island = write_island_config(app_dir, host, target, Some(port))
        .and_then(|config| Connection::open(target, Some(&config), Some(Forward { port, token })));
    match island {
        Ok(connection) => Ok(connection),
        Err(error) => {
            *approval_error = Some(error);
            Connection::open(target, None, None)
        }
    }
}

fn apply(root: &Path, host: &str, replies: Vec<Reply>) -> (HashMap<String, MirroredFile>, Option<HashSet<String>>) {
    let mut previous = {
        let mut states = HOSTS.lock().unwrap_or_else(PoisonError::into_inner);
        states
            .as_mut()
            .and_then(|states| states.get_mut(host))
            .map(|state| std::mem::take(&mut state.files))
            .unwrap_or_default()
    };
    let mut files = HashMap::new();
    let mut registry: Option<HashSet<String>> = None;
    for reply in replies {
        match reply {
            Reply::Registry => registry = Some(HashSet::new()),
            Reply::Running(id) => {
                if let Some(registry) = &mut registry {
                    registry.insert(id);
                }
            }
            Reply::Same(path) => {
                if let Some(file) = previous.remove(&path) {
                    files.insert(path, file);
                }
            }
            Reply::Changed { path, file, head, tail } => {
                let Some(target) = mirror_path(root, &path) else { continue };
                let known = previous.remove(&path);
                let checkpoint = super::remote_fetch::is_whole_file(&path) && tail.len() as u64 == file.size;
                let whole = checkpoint || file.size <= TAIL_BYTES;
                let head = if checkpoint {
                    Vec::new()
                } else if whole {
                    first_lines(&tail)
                } else if head.is_empty() {
                    known.map(|known| known.head).unwrap_or_default()
                } else {
                    head
                };
                let content = if whole || head.is_empty() { tail } else { [head.as_slice(), b"\n", tail.as_slice()].concat() };
                if write_mirrored(&target, &content, file.mtime).is_ok() {
                    files.insert(path, MirroredFile { remote: file, head });
                }
            }
        }
    }
    for path in previous.keys() {
        if let Some(target) = mirror_path(root, path) {
            let _ = fs::remove_file(target);
        }
    }
    (files, registry)
}

fn mirror_path(root: &Path, remote: &str) -> Option<PathBuf> {
    let path = Path::new(remote);
    let plain = path.components().all(|component| matches!(component, Component::Normal(_)));
    let allowed = super::harness::is_mirrored_file(remote)
        || [REMOTE_NOTIFICATIONS_DIR, LEGACY_REMOTE_NOTIFICATIONS_DIR].iter().any(|dir| {
            remote.strip_prefix(dir).and_then(|name| name.strip_prefix('/'))
                .is_some_and(|name| !name.contains('/') && name.ends_with(".json"))
        });
    (plain && allowed).then(|| root.join(path))
}

fn first_lines(bytes: &[u8]) -> Vec<u8> {
    let end = bytes
        .iter()
        .enumerate()
        .filter(|(_, &byte)| byte == b'\n')
        .nth(39)
        .map_or(bytes.len(), |(index, _)| index + 1);
    bytes[..end].to_vec()
}

fn write_mirrored(target: &Path, content: &[u8], mtime: i64) -> Result<(), String> {
    let parent = target.parent().ok_or("No parent folder")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let temporary = target.with_extension("jsonl.tmp");
    fs::write(&temporary, content).map_err(|error| error.to_string())?;
    let modified = UNIX_EPOCH + Duration::from_secs(u64::try_from(mtime).unwrap_or(0));
    File::options()
        .write(true)
        .open(&temporary)
        .and_then(|file| file.set_modified(modified))
        .map_err(|error| error.to_string())?;
    fs::rename(&temporary, target).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_session_files_and_the_codex_index_map_into_the_mirror() {
        let root = Path::new("m");
        assert_eq!(mirror_path(root, ".claude/projects/p/a.jsonl"), Some(root.join(".claude/projects/p/a.jsonl")));
        assert!(mirror_path(root, ".codex/sessions/2026/11/06/r.jsonl").is_some());
        assert!(mirror_path(root, ".codex/session_index.jsonl").is_some());
        assert!(mirror_path(root, ".focusd-island/agent-notifications/focusd-agent-12-34.json").is_some());
        assert_eq!(mirror_path(root, ".focusd-island/agent-notifications/x/y.json"), None);
        assert_eq!(mirror_path(root, ".focusd-island/other.json"), None);
        assert_eq!(mirror_path(root, ".claude/projects/../../evil.jsonl"), None);
        assert_eq!(mirror_path(root, "/etc/passwd"), None);
        assert_eq!(mirror_path(root, ".claude/settings.json"), None);
    }

    #[test]
    fn a_whole_checkpoint_is_mirrored_as_is() {
        let root = std::env::temp_dir().join(format!("fuyu-remote-checkpoint-{}", std::process::id()));
        let path = ".dsh-home/storages/session_projcache/sessions/s.json".to_string();
        assert!(mirror_path(&root, &path).is_some());
        assert_eq!(mirror_path(&root, ".dsh/storages/session_projcache/sessions/x/s.json"), None);
        assert_eq!(mirror_path(&root, ".dsh/sessions/p/s/session.v4.jsonl.zstd"), None);
        let body = vec![b'x'; usize::try_from(TAIL_BYTES).unwrap() + 5];
        let changed = Reply::Changed {
            path: path.clone(),
            file: RemoteFile { size: body.len() as u64, mtime: 1_700_000_000 },
            head: Vec::new(),
            tail: body.clone(),
        };
        let (files, _) = apply(&root, "test-host-checkpoint", vec![changed]);
        assert_eq!(fs::read(root.join(&path)).unwrap(), body);
        assert!(files[&path].head.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_head_is_the_first_forty_lines() {
        let text: String = (0..50).map(|i| format!("{i}\n")).collect();
        let head = first_lines(text.as_bytes());
        assert_eq!(head.iter().filter(|&&byte| byte == b'\n').count(), 40);
        assert_eq!(first_lines(b"a\nb"), b"a\nb");
    }

    #[test]
    fn changed_files_are_written_with_the_remote_time_and_dropped_ones_removed() {
        let root = std::env::temp_dir().join(format!("fuyu-remote-mirror-{}", std::process::id()));
        let path = ".claude/projects/p/s.jsonl".to_string();
        let changed = Reply::Changed {
            path: path.clone(),
            file: RemoteFile { size: 3, mtime: 1_700_000_000 },
            head: Vec::new(),
            tail: b"{}\n".to_vec(),
        };
        let (files, registry) = apply(&root, "test-host-a", vec![changed, Reply::Registry, Reply::Running("a".into())]);
        assert_eq!(registry, Some(HashSet::from(["a".to_string()])));
        let target = root.join(&path);
        assert_eq!(fs::read(&target).unwrap(), b"{}\n");
        let modified = fs::metadata(&target).unwrap().modified().unwrap();
        assert_eq!(modified, UNIX_EPOCH + Duration::from_secs(1_700_000_000));
        assert_eq!(files[&path].head, b"{}\n");

        HOSTS.lock().unwrap().get_or_insert_with(HashMap::new).insert(
            "test-host-a".into(),
            HostState { files, ..HostState::default() },
        );
        let (files, registry) = apply(&root, "test-host-a", Vec::new());
        assert!(files.is_empty() && registry.is_none());
        assert!(!target.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_known_file_that_grows_stays_in_the_mirror() {
        let root = std::env::temp_dir().join(format!("fuyu-remote-grow-{}", std::process::id()));
        let path = ".claude/projects/p/g.jsonl".to_string();
        let changed = |body: &[u8], mtime| Reply::Changed {
            path: path.clone(),
            file: RemoteFile { size: body.len() as u64, mtime },
            head: Vec::new(),
            tail: body.to_vec(),
        };
        let (files, _) = apply(&root, "test-host-grow", vec![changed(b"{}\n", 1_700_000_000)]);
        HOSTS.lock().unwrap().get_or_insert_with(HashMap::new).insert("test-host-grow".into(), HostState { files, ..HostState::default() });
        let (files, _) = apply(&root, "test-host-grow", vec![changed(b"{}\n{}\n", 1_700_000_060)]);
        assert_eq!(fs::read(root.join(&path)).unwrap(), b"{}\n{}\n");
        assert_eq!(files[&path].remote.size, 6);
        let _ = fs::remove_dir_all(&root);
    }
}
