use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use fuyu_platform::platform::tree_watch::TreeWatch;

use super::{
    antigravity_statusline::{self, StatuslineContext},
    parse_annotation, read_hook_input, read_transcript_head, read_transcript_tail, resolve_head_transcript,
    AgentSessionSummary, Annotation, HeadKind, HookInput, TurnState, MAX_AGE_MS,
};
use crate::agent_status::tool_call::ToolCall;

pub(super) const MAX_CACHED_FILES: usize = 128;
pub(super) const MAX_CACHED_DIRS: usize = 8;
pub(super) const FULL_RESCAN: Duration = Duration::from_secs(10);
pub(super) const SESSION_CACHE_TTL_MS: i64 = 10 * 60 * 1000;

pub(super) type Stamp = (u64, Option<SystemTime>);
pub(super) type DirKey = (PathBuf, Option<PathBuf>, bool);

pub(super) struct CachedEntry<T> {
    pub(super) stamp: Stamp,
    pub(super) value: T,
    pub(super) last_seen_ms: i64,
}

#[derive(Clone, Default)]
pub(super) struct TranscriptTail {
    pub(super) last_message: Option<String>,
    pub(super) reply_marker: Option<&'static str>,
    pub(super) reply_asks: bool,
    pub(super) running_tool: Option<ToolCall>,
    pub(super) turn_started_at: Option<i64>,
    pub(super) context_tokens: Option<u64>,
    pub(super) context_model: Option<String>,
}

#[derive(Default)]
pub(super) struct TranscriptEntry {
    pub(super) head: Option<Option<HeadKind>>,
    pub(super) tail: Option<TranscriptTail>,
}

pub(super) struct CachedSessionItem {
    pub(super) at: i64,
    pub(super) state: TurnState,
    pub(super) hook_path: PathBuf,
    pub(super) hook_stamp: Stamp,
    pub(super) annotation_path: Option<PathBuf>,
    pub(super) annotation_stamp: Option<Stamp>,
    pub(super) transcript_path: Option<PathBuf>,
    pub(super) transcript_stamp: Option<Stamp>,
    pub(super) summary: Option<AgentSessionSummary>,
}

#[derive(Default)]
pub(super) struct DirScanEntry {
    pub(super) watch: Option<TreeWatch>,
    pub(super) watch_tried_at: Option<Instant>,
    pub(super) saved_dir_mtime: Option<SystemTime>,
    pub(super) annotation_dirs: Vec<(PathBuf, Option<SystemTime>)>,
    pub(super) statusline_stamp: Option<Stamp>,
    pub(super) window_ms: i64,
    pub(super) may_discard: bool,
    pub(super) listed_at: Option<Instant>,
    pub(super) last_seen_ms: i64,
    pub(super) seen_hooks: Vec<PathBuf>,
    pub(super) items: Vec<CachedSessionItem>,
}

pub(super) struct DirCheck<'a> {
    pub(super) saved_dir: &'a Path,
    pub(super) saved_dir_mtime: Option<SystemTime>,
    pub(super) statusline_path: Option<&'a Path>,
    pub(super) may_discard: bool,
    pub(super) now: i64,
    pub(super) window_ms: i64,
    pub(super) at: Instant,
}

impl DirScanEntry {
    pub(super) fn take_watch_changed(&mut self, saved_dir: &Path, at: Instant) -> bool {
        match self.watch.as_mut().map(TreeWatch::take_changed) {
            Some(Some(changed)) => return changed,
            Some(None) => self.watch = None,
            None => {}
        }
        if self.watch_tried_at.is_none_or(|tried| at.saturating_duration_since(tried) >= FULL_RESCAN) {
            self.watch_tried_at = Some(at);
            self.watch = TreeWatch::new(saved_dir);
            return self.listed_at.is_none();
        }
        false
    }

    pub(super) fn can_reuse(&mut self, check: &DirCheck<'_>) -> bool {
        let watch_changed = self.take_watch_changed(check.saved_dir, check.at);
        if watch_changed || self.saved_dir_mtime != check.saved_dir_mtime {
            return false;
        }
        if self.listed_at.is_none_or(|listed| check.at.saturating_duration_since(listed) >= FULL_RESCAN) {
            return false;
        }
        if check.window_ms > self.window_ms || self.may_discard != check.may_discard {
            return false;
        }
        if check.may_discard && self.items.iter().any(|item| check.now - item.at > MAX_AGE_MS) {
            return false;
        }
        if check.statusline_path.and_then(file_stamp) != self.statusline_stamp {
            return false;
        }
        if self.annotation_dirs.iter().any(|(dir, known)| dir_mtime(dir) != *known) {
            return false;
        }
        for item in &self.items {
            if !matches!(item.state, TurnState::Working | TurnState::AwaitingUser) {
                continue;
            }
            if file_stamp(&item.hook_path) != Some(item.hook_stamp) {
                return false;
            }
            if let Some(path) = &item.transcript_path {
                if file_stamp(path) != item.transcript_stamp {
                    return false;
                }
            }
            if let Some(path) = &item.annotation_path {
                if file_stamp(path) != item.annotation_stamp {
                    return false;
                }
            }
        }
        true
    }
}

pub(super) struct SessionCache {
    pub(super) hooks: Option<HashMap<PathBuf, CachedEntry<Option<HookInput>>>>,
    pub(super) annotations: Option<HashMap<PathBuf, CachedEntry<Annotation>>>,
    pub(super) transcripts: Option<HashMap<PathBuf, CachedEntry<TranscriptEntry>>>,
    pub(super) statuslines: Option<HashMap<PathBuf, CachedEntry<Option<StatuslineContext>>>>,
    pub(super) dirs: Option<HashMap<DirKey, DirScanEntry>>,
    #[cfg(test)]
    pub(super) dir_reads: usize,
}

impl SessionCache {
    pub(super) const fn new() -> Self {
        Self {
            hooks: None,
            annotations: None,
            transcripts: None,
            statuslines: None,
            dirs: None,
            #[cfg(test)]
            dir_reads: 0,
        }
    }

    #[cfg(test)]
    pub(super) fn dir_cache_len(&self) -> usize {
        self.dirs.as_ref().map_or(0, HashMap::len)
    }

    pub(super) fn hook_input(&mut self, path: &Path, stamp: Stamp, now: i64) -> Option<HookInput> {
        load_cached(&mut self.hooks, path, stamp, now, read_hook_input).flatten()
    }

    pub(super) fn annotation(&mut self, path: &Path, now: i64) -> Option<(Annotation, Stamp)> {
        let Some(stamp) = file_stamp(path) else {
            if let Some(entries) = &mut self.annotations {
                entries.remove(path);
            }
            return None;
        };
        load_cached(&mut self.annotations, path, stamp, now, |p| {
            fs::read_to_string(p).ok().map(|text| parse_annotation(&text))
        })
        .map(|annotation| (annotation, stamp))
    }

    pub(super) fn statusline(&mut self, app_dir: &Path, now: i64) -> (Option<StatuslineContext>, Option<Stamp>) {
        let path = app_dir.join(antigravity_statusline::SNAPSHOT_FILE_NAME);
        let Some(stamp) = file_stamp(&path) else {
            if let Some(entries) = &mut self.statuslines {
                entries.remove(&path);
            }
            return (None, None);
        };
        let value = load_cached(&mut self.statuslines, &path, stamp, now, |_| {
            Some(antigravity_statusline::read_context_snapshot(app_dir))
        })
        .flatten();
        (value, Some(stamp))
    }

    pub(super) fn transcript_entry(&mut self, path: &Path, stamp: Stamp, now: i64) -> &mut TranscriptEntry {
        let entries = self.transcripts.get_or_insert_with(HashMap::new);
        let cached = entries.entry(path.to_path_buf()).or_insert_with(|| CachedEntry {
            stamp,
            value: TranscriptEntry::default(),
            last_seen_ms: now,
        });
        if cached.stamp != stamp {
            let grew = stamp.0 >= cached.stamp.0;
            let preserved_head = if grew
                && matches!(
                    cached.value.head,
                    Some(Some(HeadKind::Subagent | HeadKind::Prompt(Some(_))))
                ) {
                cached.value.head.clone()
            } else {
                None
            };
            cached.stamp = stamp;
            cached.value = TranscriptEntry { head: preserved_head, tail: None };
        }
        cached.last_seen_ms = now;
        &mut cached.value
    }

    pub(super) fn transcript_head(&mut self, path: &Path, now: i64) -> Option<HeadKind> {
        let Some((resolved, stamp)) = resolve_head_transcript(path) else {
            if let Some(entries) = &mut self.transcripts {
                entries.remove(path);
                entries.remove(&path.with_file_name("transcript.jsonl"));
            }
            return None;
        };
        let entry = self.transcript_entry(&resolved, stamp, now);
        if let Some(head) = &entry.head {
            return head.clone();
        }
        let head = read_transcript_head(&resolved)?;
        entry.head = Some(head.clone());
        head
    }

    pub(super) fn transcript_tail(&mut self, path: &Path, now: i64) -> Option<(TranscriptTail, Stamp)> {
        let Some(stamp) = file_stamp(path) else {
            if let Some(entries) = &mut self.transcripts {
                entries.remove(path);
            }
            return None;
        };
        let tail = self
            .transcript_entry(path, stamp, now)
            .tail
            .get_or_insert_with(|| read_transcript_tail(path))
            .clone();
        Some((tail, stamp))
    }

    pub(super) fn touch_reused(&mut self, entry: &DirScanEntry, now: i64) -> HashSet<PathBuf> {
        let mut seen_hooks = HashSet::with_capacity(entry.seen_hooks.len());
        if let Some(hooks) = &mut self.hooks {
            for path in &entry.seen_hooks {
                seen_hooks.insert(path.clone());
                if let Some(cached) = hooks.get_mut(path) {
                    cached.last_seen_ms = now;
                }
            }
        } else {
            seen_hooks.extend(entry.seen_hooks.iter().cloned());
        }
        if let Some(annotations) = &mut self.annotations {
            for item in &entry.items {
                if let Some(path) = &item.annotation_path {
                    if let Some(cached) = annotations.get_mut(path) {
                        cached.last_seen_ms = now;
                    }
                }
            }
        }
        if let Some(transcripts) = &mut self.transcripts {
            for item in &entry.items {
                if let Some(path) = &item.transcript_path {
                    if let Some(cached) = transcripts.get_mut(path) {
                        cached.last_seen_ms = now;
                    }
                }
            }
        }
        seen_hooks
    }

    pub(super) fn prune(&mut self, saved_dir: &Path, seen_hooks: &HashSet<PathBuf>, now: i64) {
        let hook_limit = MAX_CACHED_FILES + seen_hooks.len();
        prune_map(&mut self.hooks, now, hook_limit, |path| path.parent() != Some(saved_dir) || seen_hooks.contains(path));
        prune_map(&mut self.annotations, now, MAX_CACHED_FILES, |_| true);
        prune_map(&mut self.transcripts, now, MAX_CACHED_FILES, |_| true);
        prune_map(&mut self.statuslines, now, MAX_CACHED_DIRS, |_| true);
        self.prune_dirs(now);
    }

    fn prune_dirs(&mut self, now: i64) {
        let Some(dirs) = &mut self.dirs else {
            return;
        };
        for entry in dirs.values_mut() {
            if entry.last_seen_ms > now {
                entry.last_seen_ms = now;
            }
        }
        dirs.retain(|_, entry| now.saturating_sub(entry.last_seen_ms) <= SESSION_CACHE_TTL_MS);
        if dirs.len() > MAX_CACHED_DIRS {
            let mut order: Vec<(DirKey, i64)> = dirs.iter().map(|(key, entry)| (key.clone(), entry.last_seen_ms)).collect();
            order.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));
            for (key, _) in order.into_iter().take(dirs.len() - MAX_CACHED_DIRS) {
                dirs.remove(&key);
            }
        }
    }
}

pub(super) fn file_stamp(path: &Path) -> Option<Stamp> {
    let meta = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
    Some((meta.len(), meta.modified().ok()))
}

pub(super) fn dir_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok().filter(fs::Metadata::is_dir)?.modified().ok()
}

fn load_cached<T: Clone>(
    map: &mut Option<HashMap<PathBuf, CachedEntry<T>>>,
    path: &Path,
    stamp: Stamp,
    now: i64,
    read: impl FnOnce(&Path) -> Option<T>,
) -> Option<T> {
    let entries = map.get_or_insert_with(HashMap::new);
    if let Some(cached) = entries.get_mut(path).filter(|cached| cached.stamp == stamp) {
        cached.last_seen_ms = now;
        return Some(cached.value.clone());
    }
    let value = read(path)?;
    entries.insert(path.to_path_buf(), CachedEntry { stamp, value: value.clone(), last_seen_ms: now });
    Some(value)
}

fn prune_map<T>(map: &mut Option<HashMap<PathBuf, CachedEntry<T>>>, now: i64, limit: usize, keep: impl Fn(&Path) -> bool) {
    let Some(entries) = map else {
        return;
    };
    for cached in entries.values_mut() {
        if cached.last_seen_ms > now {
            cached.last_seen_ms = now;
        }
    }
    entries.retain(|path, cached| keep(path) && now.saturating_sub(cached.last_seen_ms) <= SESSION_CACHE_TTL_MS);
    if entries.len() > limit {
        let mut order: Vec<(PathBuf, i64)> = entries.iter().map(|(path, cached)| (path.clone(), cached.last_seen_ms)).collect();
        order.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));
        for (path, _) in order.into_iter().take(entries.len() - limit) {
            entries.remove(&path);
        }
    }
}
