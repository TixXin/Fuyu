mod node;

use std::sync::Mutex;

use super::*;

#[derive(Default)]
struct Fake {
    available: usize,
    asked: Mutex<Vec<String>>,
}

impl Batch for Fake {
    async fn install(&self, ids: Vec<String>, stop: Arc<AtomicBool>, installed: impl Fn(String) + Send) -> Result<(), Stage> {
        for (index, id) in ids.into_iter().enumerate() {
            if stop.load(Ordering::Acquire) {
                break;
            }
            self.asked.lock().unwrap().push(id.clone());
            if index >= self.available {
                return Err(Stage::Offline);
            }
            installed(id);
        }
        Ok(())
    }
}

async fn deliver(guide: &mut Guide, kept: &Preferences, market: &impl Batch) {
    kept.set(KEY, &guide.record).unwrap();
    let ids = guide.record.pending.iter().cloned().collect();
    let sent = |id: String| {
        let mut saved = Guide::load(kept, true, Lang::Zh).unwrap();
        saved.installed(&id, |_, _| {});
        kept.set(KEY, &saved.record).unwrap();
    };
    if let Err(stage) = market.install(ids, Arc::default(), sent).await {
        guide.stage = stage;
    }
    guide.record = kept.get(KEY).unwrap().unwrap();
}

fn opened(folder: &std::path::Path) -> Preferences {
    Preferences::open(folder.join("settings.json")).0
}

#[tokio::test]
async fn three_chosen_one_installed_one_from_file_only_the_last_one_downloads_after_restart() {
    let folder = tempfile::tempdir().unwrap();
    let kept = opened(folder.path());
    let mut guide = Guide::load(&kept, false, Lang::En).unwrap();
    guide.act(Action::Choose);
    for i in 0..3 {
        guide.act(Action::Toggle(i));
    }
    guide.act(Action::Install);
    let wanted: Vec<_> = guide.record.pending.iter().cloned().collect();
    assert_eq!(wanted.len(), 3);
    let partial = Fake { available: 1, ..Fake::default() };
    deliver(&mut guide, &kept, &partial).await;
    assert!(matches!(guide.card(), Welcome::Pending { stage: Stage::Offline, total: 3, names, .. } if names.len() == 2));
    let kept = opened(folder.path());
    let mut again = Guide::load(&kept, true, Lang::Zh).unwrap();
    assert_eq!(again.record.pending.iter().cloned().collect::<Vec<_>>(), wanted[1..]);
    for id in &wanted[..2] {
        again.installed(id, |_, _| {});
    }
    assert!(matches!(again.card(), Welcome::Pending { names, .. } if names.len() == 1));
    let online = Fake { available: 3, ..Fake::default() };
    deliver(&mut again, &kept, &online).await;
    assert_eq!(online.asked.lock().unwrap().as_slice(), &wanted[2..]);
    let done = Guide::load(&opened(folder.path()), true, Lang::En).unwrap();
    assert_eq!(done.card(), Welcome::Idle);
    assert!(done.record.pending.is_empty());
}

#[test]
fn skipping_uses_only_the_enabled_features_and_the_shared_plugins_are_requested_once() {
    let folder = tempfile::tempdir().unwrap();
    let kept = opened(folder.path());
    let mut guide = Guide::load(&kept, false, Lang::Zh).unwrap();
    assert_eq!(guide.card(), Welcome::Hello);
    assert_eq!(guide.list.defaults.len(), 23);
    guide.act(Action::Skip);
    let first = guide.record.pending.clone();
    assert_eq!(first.len(), 40);
    assert_eq!(first.len() + 2, guide.list.names.len());
    let local_api = guide.list.id("local-api");
    assert!(guide.list.known(&local_api));
    assert_eq!(guide.list.label(&local_api, Lang::Zh), "本机接口");
    assert_eq!(guide.list.label(&local_api, Lang::En), "Local API");
    for name in ["todos", "clipboard-history", "system-indicators", "sync"] {
        assert!(first.contains(&guide.list.id(name)));
    }
    for name in ["caps-lock", "voice-input", "ask", "agent-usage", "local-api", "theme-market", "desktop-widgets"] {
        assert!(!first.contains(&guide.list.id(name)));
    }
    for id in &first {
        assert!(guide.list.known(id));
        assert_ne!(guide.list.label(id, Lang::Zh), "");
        assert_ne!(guide.list.label(id, Lang::En), "");
    }
    let mut applied = Vec::new();
    for id in &first {
        guide.installed(id, |key, value| applied.push((key.to_owned(), value)));
        guide.installed(id, |_, _| panic!("an existing plugin was changed"));
    }
    assert_eq!(applied, [("capsLock".to_owned(), false)]);
    guide.act(Action::Guide);
    guide.act(Action::Skip);
    assert_eq!(guide.card(), Welcome::Idle);
}

#[test]
fn choosing_an_empty_island_or_stopping_does_not_queue_anything_on_restart() {
    let folder = tempfile::tempdir().unwrap();
    let kept = opened(folder.path());
    let mut guide = Guide::load(&kept, false, Lang::Zh).unwrap();
    guide.act(Action::Empty);
    assert!(guide.record.pending.is_empty());
    kept.set(KEY, &guide.record).unwrap();
    let mut again = Guide::load(&opened(folder.path()), true, Lang::Zh).unwrap();
    assert_eq!(again.card(), Welcome::Idle);
    again.act(Action::Guide);
    again.act(Action::Choose);
    again.act(Action::Profile(3));
    again.act(Action::Install);
    assert_eq!(again.record.pending.len(), 3);
    again.act(Action::Stop);
    kept.set(KEY, &again.record).unwrap();
    assert_eq!(Guide::load(&opened(folder.path()), true, Lang::Zh).unwrap().card(), Welcome::Idle);
}

#[test]
fn an_interrupted_preview_does_not_touch_the_real_layout_or_commit_a_choice() {
    let folder = tempfile::tempdir().unwrap();
    let kept = opened(folder.path());
    let place = serde_json::json!({"x": 20, "y": 17, "edge": "left"});
    kept.set("position", &place).unwrap();
    let mut guide = Guide::load(&kept, false, Lang::Zh).unwrap();
    guide.act(Action::Tour);
    guide.act(Action::Preview);
    assert_eq!(guide.card(), Welcome::Tour { expanded: true });
    kept.set(KEY, &guide.record).unwrap();
    let again = opened(folder.path());
    assert_eq!(again.get::<serde_json::Value>("position").unwrap(), Some(place));
    assert_eq!(Guide::load(&again, true, Lang::En).unwrap().card(), Welcome::Hello);
}

#[test]
fn an_upgrade_only_shows_changes_since_the_last_read_version() {
    let folder = tempfile::tempdir().unwrap();
    let kept = opened(folder.path());
    let mut guide = Guide::load(&kept, true, Lang::En).unwrap();
    assert_eq!(guide.card(), Welcome::Idle);
    guide.list.changes = ["0.0.1", "0.0.2", "1.0.1"].map(|v| (v.into(), v.into(), v.into())).into();
    assert_eq!(guide.list.unread("0.0.1", "0.9.0", Lang::En), ["0.0.2"]);
    guide.record.seen = Some("0.0.1".into());
    assert!(matches!(guide.card(), Welcome::Changes(_)));
    guide.act(Action::Read);
    assert_eq!(guide.card(), Welcome::Idle);
}

#[test]
fn a_damaged_choice_is_not_replaced_by_defaults() {
    let folder = tempfile::tempdir().unwrap();
    let kept = opened(folder.path());
    kept.set(KEY, &"unreadable").unwrap();
    assert!(Guide::load(&kept, false, Lang::Zh).is_err());
    assert_eq!(kept.get::<String>(KEY).unwrap().as_deref(), Some("unreadable"));
}
