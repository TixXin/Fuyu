use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use fuyu_base::user_error::UserError;

use super::links::{
    add_links, all_stamps, fill_missing, link_values, load, move_link, normalized, normalized_settings, normalized_url, restamp, save, ClipboardLink,
    ClipboardLinkSettings, ClipboardLinks, CHANGED_EVENT, FILE_NAME, VERSION,
};
use super::links_transfer;
use crate::{
    events::Target,
    runtime::KernelEnv,
    sync::{clock, SyncRecords, Tombstone},
};

pub struct LinkStore {
    env: KernelEnv,
    path: PathBuf,
    state: Mutex<ClipboardLinks>,
}

impl LinkStore {
    pub fn open(env: KernelEnv, dir: &Path) -> Result<Self, String> {
        let path = dir.join(FILE_NAME);
        let mut links = load(&path)?;
        clock::with(|clock, _| fill_missing(&mut links, clock.device()));
        clock::observe(all_stamps(&links));
        Ok(Self { env, path, state: Mutex::new(links) })
    }

    fn announce(&self, links: &ClipboardLinks) {
        if let Ok(payload) = serde_json::to_value(links) {
            self.env.events.send(Target::Everywhere, CHANGED_EVENT, payload);
        }
    }

    pub fn notice_enabled(&self) -> bool {
        self.state.lock().ok().map(|state| state.settings.notice).unwrap_or(false)
    }

    pub fn get(&self) -> Result<ClipboardLinks, UserError> {
        let state = self.state.lock().map_err(|error| error.to_string())?;
        Ok(state.clone())
    }

    fn update<F>(&self, change: F) -> Result<ClipboardLinks, UserError>
    where
        F: FnOnce(&mut ClipboardLinks) -> Result<(), UserError>,
    {
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        let mut next = state.clone();
        change(&mut next)?;
        if next == *state {
            return Ok(next);
        }
        let next = clock::with(|clock, wall| restamp(&state, next, clock, wall));
        save(&self.path, &next)?;
        *state = next.clone();
        drop(state);
        self.announce(&next);
        self.env.hooks.notify_sync_change();
        Ok(next)
    }

    pub fn add(&self, url: String, title: Option<String>) -> Result<ClipboardLinks, UserError> {
        if normalized_url(&url).is_none() {
            return Err(UserError::new("clipboard.notLink", "This is not a web address."));
        }
        self.update(|links| {
            add_links(links, [(url, title.unwrap_or_default())]);
            Ok(())
        })
    }

    pub fn remove(&self, id: &str) -> Result<ClipboardLinks, UserError> {
        self.update(|links| {
            links.links.retain(|link| link.id != id);
            Ok(())
        })
    }

    pub fn move_to(&self, id: &str, to: usize) -> Result<ClipboardLinks, UserError> {
        self.update(|links| move_link(links, id, to))
    }

    pub fn set_settings(&self, settings: ClipboardLinkSettings) -> Result<ClipboardLinks, UserError> {
        self.update(|links| {
            links.settings = normalized_settings(settings);
            Ok(())
        })
    }

    pub fn export(&self, downloads: Option<PathBuf>) -> Result<String, UserError> {
        let links = self.get()?;
        links_transfer::export(&links, downloads)
    }

    pub fn import(&self, content: &str) -> Result<usize, UserError> {
        let entries = links_transfer::parse(content);
        if entries.is_empty() {
            return Err(UserError::new("clipboard.noLinks", "No web addresses were found in this file."));
        }
        let mut added = 0;
        self.update(|links| {
            added = add_links(links, entries);
            Ok(())
        })?;
        Ok(added)
    }

    pub fn for_sync(&self) -> Result<SyncRecords, String> {
        let state = self.state.lock().map_err(|error| error.to_string())?;
        Ok((link_values(&state.links)?, state.tombstones.clone()))
    }

    pub fn replace_from_sync(&self, expected: (&[serde_json::Value], &[Tombstone]), links: Vec<serde_json::Value>, tombstones: Vec<Tombstone>) -> Result<(), String> {
        let mut links: Vec<ClipboardLink> = links.into_iter().filter_map(|link| serde_json::from_value(link).ok()).collect();
        links.sort_by(|left, right| (&left.sort_key, &left.id).cmp(&(&right.sort_key, &right.id)));
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        if link_values(&state.links)? != expected.0 || state.tombstones != expected.1 {
            return Err("The bookmarks changed while syncing; trying again later.".into());
        }
        let next = normalized(ClipboardLinks { version: VERSION, settings: state.settings.clone(), links, tombstones });
        if next == *state {
            return Ok(());
        }
        clock::observe(all_stamps(&next));
        save(&self.path, &next)?;
        *state = next.clone();
        drop(state);
        self.announce(&next);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::{Arc, Mutex, PoisonError},
    };

    use serde_json::Value;

    use super::{LinkStore, CHANGED_EVENT};
    use crate::{
        events::{EventSink, Target},
        reminders::RecordedReminders,
        runtime::{KernelEnv, KernelHooks},
        settings::MemorySettings,
    };

    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<String>>>);

    impl Log {
        fn push(&self, what: &str) {
            self.0.lock().unwrap_or_else(PoisonError::into_inner).push(what.to_owned());
        }

        fn take(&self) -> Vec<String> {
            std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
        }
    }

    impl EventSink for Log {
        fn send(&self, target: Target, name: &str, _payload: Value) {
            assert_eq!(target, Target::Everywhere);
            self.push(name);
        }
    }

    impl KernelHooks for Log {
        fn notify_sync_change(&self) {
            self.push("sync");
        }
    }

    #[test]
    fn bookmarks_are_saved_announced_and_merged_only_into_the_list_sync_has_read() {
        let dir = std::env::temp_dir().join(format!("fuyu-clip-links-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        let log = Log::default();
        let env = KernelEnv::new(Arc::new(log.clone()), Arc::new(MemorySettings::new()), Arc::new(RecordedReminders::default()), Arc::new(log.clone()));
        let store = LinkStore::open(env.clone(), &dir).expect("open");
        assert!(store.notice_enabled());
        assert_eq!(store.add("not a link".into(), None).expect_err("refused").code(), "clipboard.notLink");
        assert!(log.take().is_empty());

        store.add("example.com".into(), Some("Example".into())).expect("add");
        assert_eq!(log.take(), [CHANGED_EVENT, "sync"]);
        store.add("example.com".into(), None).expect("already there");
        assert!(log.take().is_empty());

        let (links, tombstones) = store.for_sync().expect("for sync");
        assert_eq!(store.import("https://example.com\nhttps://two.example").expect("import"), 1);
        log.take();
        assert!(store.replace_from_sync((&links, &tombstones), Vec::new(), Vec::new()).is_err());
        assert_eq!(store.get().expect("links").links.len(), 2);

        let (links, tombstones) = store.for_sync().expect("for sync");
        store.replace_from_sync((&links, &tombstones), links[..1].to_vec(), tombstones.clone()).expect("merge");
        assert_eq!(log.take(), [CHANGED_EVENT]);
        assert_eq!(LinkStore::open(env, &dir).expect("open again").get().expect("reopened"), store.get().expect("links"));
        let _ = fs::remove_dir_all(&dir);
    }
}
