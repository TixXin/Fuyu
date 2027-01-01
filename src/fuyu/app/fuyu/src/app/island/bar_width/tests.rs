use std::{fs, sync::mpsc};

use app_shell_core::bar::{
    items::{Offered, Placement, Zone},
    room::WidthMode::{Auto, Fixed, Strip},
};
use app_shell_settings::{BarItemsSave, Desk, Source};
use app_shell_ui::SizeChange;
use futures::{channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded}, executor::block_on};
use gpui::TestAppContext;

use super::{Event, ISLAND, IslandSettings, Value, WidthMode, json};
use super::super::{save_sizes, sizes};
use crate::tastes::Tastes;

struct Case {
    home: tempfile::TempDir,
    tastes: Tastes,
    send: UnboundedSender<Event>,
    events: UnboundedReceiver<Event>,
    notifications: mpsc::Receiver<String>,
}

impl Case {
    fn new(initial: Option<Value>) -> Self {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings.json");
        if let Some(initial) = initial {
            fs::write(&path, json!({"island":initial,"other":9}).to_string()).unwrap();
        }
        Self::open(home)
    }

    fn open(home: tempfile::TempDir) -> Self {
        let (send, events) = unbounded();
        let tastes = Tastes::open(home.path().join("settings.json"), send.clone());
        let (notify, notifications) = mpsc::channel();
        tastes.kept().on_change(move |part| notify.send(part.to_owned()).unwrap());
        Self { home, tastes, send, events, notifications }
    }

    fn drain(&self, changes: impl IntoIterator<Item = SizeChange>) {
        let (send, queue) = unbounded();
        for change in changes {
            send.unbounded_send(change).unwrap();
        }
        drop(send);
        block_on(save_sizes(self.tastes.kept(), self.send.clone(), queue, |report| {
            assert_eq!(report, Ok(BarItemsSave::Saved));
        }));
    }

    fn read(&mut self, mode: WidthMode, fixed: f64) -> IslandSettings {
        assert!(matches!(self.events.try_recv(), Ok(Event::Tastes)));
        let shown = Desk::new(self.tastes.kept()).island().0;
        assert_eq!((shown.bar_mode, shown.bar_fixed_width), (mode, fixed));
        shown
    }

    fn check(&mut self, expected: Value, changes: usize) {
        assert!(self.events.try_recv().is_err());
        assert_eq!(self.notifications.try_iter().collect::<Vec<_>>(), vec![ISLAND; changes]);
        assert_eq!(self.tastes.kept().get::<Value>(ISLAND).unwrap(), Some(expected.clone()));
        let disk: Value = serde_json::from_slice(&fs::read(self.home.path().join("settings.json")).unwrap()).unwrap();
        assert_eq!(disk, json!({"island":expected,"other":9}));
    }
}

fn choice(mode: WidthMode, fixed: f64, target: Option<f64>) -> SizeChange {
    SizeChange::BarWidth { mode, fixed, extra: 0.0, percent: 85.0, target }
}

#[test]
fn visibility_and_width_keep_each_others_changes_for_matching_item_names() {
    let rust = Placement::new("rust#clock", Zone::Left);
    let node = Placement::new("node#clock", Zone::Left);
    let mut raw = json!({
        "bar_mode":"auto","bar_items":[rust,node],"future":{"x":1},
        "panel":{"width":720,"height":480},"page_sizes":{"a":{"width":640,"height":400}}
    });
    let mut case = Case::new(Some(raw.clone()));
    let fix = choice(Auto, 220.0, Some(300.0));
    let hidden = Placement { hidden: true, ..node.clone() };
    let hide = SizeChange::BarVisibility {
        id: node.id.clone(),
        original: vec![rust.clone(), node],
        offered: vec![Offered::new("rust#clock", Zone::Left, 10), Offered::new("node#clock", Zone::Left, 20)],
        proposed: vec![rust.clone(), hidden.clone()],
    };
    case.drain([hide, fix]);
    raw["bar_items"] = json!([rust,hidden]);
    raw["bar_mode"] = json!("fixed");
    raw["bar_fixed_width"] = json!(300.0);
    for _ in 0..2 {
        assert_eq!(case.read(Fixed, 300.0).bar_items, [rust.clone(), hidden.clone()]);
    }
    case.check(raw.clone(), 2);
    case.drain([choice(Fixed, 300.0, None)]);
    raw["bar_mode"] = json!("auto");
    case.read(Auto, 300.0);
    case.check(raw, 1);
}

#[test]
fn strip_to_auto_keeps_inactive_changes_and_fixed_memory() {
    let mut raw = json!({"bar_mode":"strip","bar_fixed_width":480,"bar_width_extra":24,"bar_strip_percent":85});
    let mut case = Case::new(Some(raw.clone()));
    case.drain([choice(Strip, 300.0, None)]);
    raw["bar_mode"] = json!("auto");
    assert_eq!(case.read(Auto, 480.0).bar_width_extra, 24.0);
    case.check(raw, 1);
}

#[test]
fn settings_wins_over_both_queued_choices() {
    let mut case = Case::new(Some(json!({"bar_mode":"fixed","bar_fixed_width":260})));
    let choices = [choice(Fixed, 260.0, Some(300.0)), choice(Fixed, 260.0, None)];
    let desk = Desk::new(case.tastes.kept());
    let mut settings = desk.island().0;
    settings.bar_fixed_width = 480.0;
    desk.set_island(&settings).unwrap();
    let saved = case.tastes.kept().get::<Value>(ISLAND).unwrap().unwrap();
    case.read(Fixed, 480.0);
    case.drain(choices);
    case.read(Fixed, 480.0);
    case.read(Fixed, 480.0);
    case.check(saved, 1);
}

#[test]
fn active_value_mode_and_destination_memory_guard_the_change() {
    for (raw, proposal, mode, fixed) in [
        (json!({"bar_mode":"auto","bar_width_extra":12}), choice(Auto, 220.0, Some(300.0)), Auto, 220.0),
        (json!({"bar_mode":"auto","bar_fixed_width":480}), choice(Auto, 220.0, Some(300.0)), Auto, 480.0),
        (json!({"bar_mode":"strip","bar_strip_percent":90}), choice(Strip, 220.0, None), Strip, 220.0),
        (json!({"bar_mode":"strip","bar_fixed_width":480}), choice(Strip, 220.0, Some(300.0)), Strip, 480.0),
        (json!({"bar_mode":"strip"}), choice(Fixed, 220.0, None), Strip, 220.0),
    ] {
        let mut case = Case::new(Some(raw.clone()));
        case.drain([proposal]);
        case.read(mode, fixed);
        case.check(raw, 0);
    }
}

#[test]
fn unchanged_snap_restores_preview_memory_without_materializing_defaults() {
    let mut empty = Case::new(None);
    empty.drain([choice(Fixed, 220.0, Some(220.0))]);
    empty.read(Fixed, 220.0);
    assert!(empty.events.try_recv().is_err());
    assert!(!empty.home.path().join("settings.json").exists());
    let raw = json!({"bar_mode":"auto","bar_fixed_width":480});
    let mut case = Case::new(Some(raw.clone()));
    case.drain([choice(Auto, 480.0, None), choice(Fixed, 300.0, None)]);
    case.read(Auto, 480.0);
    case.read(Auto, 480.0);
    case.check(raw, 0);
}

#[test]
fn damaged_values_are_never_replaced_by_cleaned_defaults() {
    for raw in [
        Value::Null, json!([]), json!({"bar_mode":null}), json!({"bar_mode":"wide"}),
        json!({"bar_mode":{"fixed":null}}), json!({"bar_fixed_width":"220"}),
        json!({"bar_fixed_width":219}), json!({"bar_fixed_width":7681}),
        json!({"bar_width_extra":null}), json!({"bar_width_extra":-61}),
        json!({"bar_strip_percent":101}), json!({"bar_strip_percent":"85"}),
    ] {
        let mut case = Case::new(Some(raw.clone()));
        case.drain([choice(Fixed, 220.0, Some(300.0))]);
        assert!(matches!(case.events.try_recv(), Ok(Event::Tastes)));
        case.check(raw, 0);
    }
}

#[test]
fn malformed_requests_revert_the_preview_without_writing() {
    let mut case = Case::new(Some(json!({})));
    for change in [
        choice(Fixed, 220.0, Some(f64::NAN)), choice(Fixed, 220.0, Some(f64::INFINITY)),
        choice(Fixed, 220.0, Some(219.0)), choice(Fixed, 220.0, Some(7681.0)),
        choice(Fixed, f64::NAN, None),
        SizeChange::BarWidth { mode: Fixed, fixed: 220.0, extra: 7341.0, percent: 85.0, target: None },
        SizeChange::BarWidth { mode: Fixed, fixed: 220.0, extra: 0.0, percent: 49.0, target: None },
    ] {
        case.drain([change]);
        case.read(Fixed, 220.0);
        case.check(json!({}), 0);
    }
}

#[test]
fn frozen_storage_rolls_back_checked_and_legacy_previews() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("settings.json");
    fs::create_dir(&path).unwrap();
    let mut case = Case::open(home);
    for change in [choice(Fixed, 220.0, Some(300.0)), SizeChange::Bar(300.0), SizeChange::BarFits] {
        case.drain([change]);
        case.read(Fixed, 220.0);
        assert!(case.events.try_recv().is_err());
        assert!(case.notifications.try_recv().is_err());
        assert!(path.is_dir());
    }
}

#[gpui::test]
fn delayed_reads_after_chained_and_stale_drags_see_the_latest_save(cx: &mut TestAppContext) {
    let mut case = Case::new(Some(json!({})));
    let changes = sizes(case.tastes.kept(), case.send.clone(), &cx.to_async());
    for change in [
        choice(Fixed, 220.0, Some(300.0)),
        choice(Fixed, 300.0, Some(480.0)),
        choice(Fixed, 300.0, None),
        choice(Fixed, 300.0, Some(480.0)),
    ] {
        changes.unbounded_send(change).unwrap();
    }
    drop(changes);
    cx.run_until_parked();
    for _ in 0..4 {
        case.read(Fixed, 480.0);
    }
    case.check(json!({"bar_mode":"fixed","bar_fixed_width":480.0}), 2);
}

#[test]
fn locked_record_wins_when_the_cached_width_is_still_the_original() {
    let mut case = Case::new(Some(json!({"bar_fixed_width":260})));
    let proposal = choice(Fixed, 260.0, Some(300.0));
    let path = case.home.path().join("settings.json");
    let bytes = br#"{"other":9,"island":{"bar_fixed_width":480}}"#;
    fs::write(&path, bytes).unwrap();
    assert_eq!(case.tastes.island().bar_fixed_width, 260.0);
    case.drain([proposal]);
    assert_eq!(fs::read(path).unwrap(), bytes);
    case.read(Fixed, 480.0);
    while let Ok(event) = case.events.try_recv() {
        assert!(matches!(event, Event::Tastes));
    }
    case.check(json!({"bar_fixed_width":480}), 1);
}
