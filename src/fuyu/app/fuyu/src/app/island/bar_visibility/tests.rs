use std::fs;

use app_kernel::Preferences;
use app_shell_core::bar::{
    items::{Offered, Placement, Zone},
    menu::{MenuItem, menu_rows},
};
use app_shell_settings::{BarItemsSave::{self, Conflict, Saved, Unchanged}, Desk, Source};
use app_shell_ui::SizeChange;
use futures::{channel::mpsc::{UnboundedReceiver, unbounded}, executor::block_on};
use serde_json::{Value, json};

use super::super::save_sizes;
use crate::{app::Event, tastes::{ISLAND, Tastes}};

const A: &str = "rust#clock";
const B: &str = "node#clock";
const AWAY: &str = "away#clock";

struct Case {
    home: tempfile::TempDir,
    kept: Preferences,
    events: UnboundedReceiver<Event>,
}

impl Case {
    fn new(initial: Option<Value>) -> Self {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings.json");
        if let Some(initial) = initial {
            fs::write(&path, json!({"island":initial}).to_string()).unwrap();
        }
        let (send, events) = unbounded();
        let kept = Tastes::open(path, send).kept();
        Self { home, kept, events }
    }

    fn drain(&self, changes: UnboundedReceiver<SizeChange>) -> Vec<Result<BarItemsSave, String>> {
        let mut reports = Vec::new();
        block_on(save_sizes(self.kept.clone(), changes, |report| reports.push(report)));
        reports
    }

    fn fail_first(&self, first: SizeChange, next: SizeChange, expected: BarItemsSave) {
        let path = self.home.path().join("settings.json");
        let aside = self.home.path().join("held.json");
        let before = self.kept.get::<Value>(ISLAND).unwrap();
        if path.exists() {
            fs::rename(&path, &aside).unwrap();
        }
        fs::create_dir(&path).unwrap();
        let mut results = Vec::new();
        block_on(save_sizes(self.kept.clone(), queued([first, next]), |result| {
            if results.is_empty() {
                assert!(result.is_err());
                assert_eq!(self.kept.get::<Value>(ISLAND).unwrap(), before);
                fs::remove_dir(&path).unwrap();
                if aside.exists() {
                    fs::rename(&aside, &path).unwrap();
                }
            }
            results.push(result);
        }));
        assert!(matches!(results.as_slice(), [Err(_), Ok(actual)] if *actual == expected));
    }

    fn check(&mut self, expected: Option<Value>, writes: usize) {
        for _ in 0..writes {
            assert!(matches!(self.events.try_recv(), Ok(Event::Tastes)));
        }
        assert!(self.events.try_recv().is_err());
        assert_eq!(self.kept.get::<Value>(ISLAND).unwrap(), expected);
        let path = self.home.path().join("settings.json");
        if expected.is_none() {
            assert!(!path.exists());
        } else {
            let disk: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            assert_eq!(disk.get(ISLAND), expected.as_ref());
        }
    }
}

fn queued(messages: impl IntoIterator<Item = SizeChange>) -> UnboundedReceiver<SizeChange> {
    let (send, changes) = unbounded();
    for message in messages {
        send.unbounded_send(message).unwrap();
    }
    changes
}

fn offered() -> Vec<Offered> {
    vec![Offered::new(B, Zone::Left, 20), Offered::new(A, Zone::Left, 10)]
}

fn items(hidden: bool) -> Vec<Placement> {
    vec![Placement { hidden, ..Placement::new(A, Zone::Left) }, Placement::new(B, Zone::Left)]
}

fn choice(id: &str, original: &[Placement], proposed: &[Placement]) -> SizeChange {
    SizeChange::BarVisibility {
        id: id.to_owned(),
        original: original.to_vec(),
        offered: offered(),
        proposed: proposed.to_vec(),
    }
}

#[test]
fn first_choice_distinguishes_matching_labels_and_accepts_both_automatic_arrivals_once() {
    let menu: Vec<_> = offered().into_iter().map(|offered| MenuItem {
        owner: offered.id.split_once('#').unwrap().0.to_owned(),
        owner_name: "时钟".to_owned(),
        label: Some("时钟".to_owned()),
        offered,
    }).collect();
    let rows = menu_rows(&menu, &[]);
    assert_eq!(rows[0].name, rows[1].name);
    assert_eq!((rows[0].id.as_str(), rows[1].id.as_str()), (A, B));
    for initial in [None, Some(json!({})), Some(json!({"bar_items":[]}))] {
        let mut case = Case::new(initial);
        let hide = choice(&rows[0].id, &[], &items(true));
        assert_eq!(case.drain(queued([hide.clone(), hide])), [Ok(Saved), Ok(Unchanged)]);
        case.check(Some(json!({"bar_items":items(true)})), 1);
    }
}

#[test]
fn hiding_an_automatic_item_keeps_the_saved_neighbour_and_its_extra_fields() {
    let mut raw = json!({"bar_items":[{"id":B, "zone":"left", "extra":42}]});
    let mut case = Case::new(Some(raw.clone()));
    let original = [Placement::new(B, Zone::Left)];
    let hide = choice(A, &original, &items(true));
    assert_eq!(case.drain(queued([hide])), [Ok(Saved)]);
    raw["bar_items"].as_array_mut().unwrap().insert(0, json!(items(true)[0]));
    case.check(Some(raw), 1);
}

#[test]
fn an_explicit_goal_does_not_materialize_unrelated_items_if_already_met() {
    for original in [vec![], vec![Placement::new(A, Zone::Left)]] {
        let initial = json!({"bar_items":original, "later":[1]});
        let mut case = Case::new(Some(initial.clone()));
        let show = choice(A, &original, &items(false));
        assert_eq!(case.drain(queued([show])), [Ok(Unchanged)]);
        case.check(Some(initial), 0);
    }
    let mut case = Case::new(None);
    let show = SizeChange::BarVisibility {
        id: A.into(),
        original: vec![],
        offered: vec![Offered::new(A, Zone::Left, 1).off()],
        proposed: vec![Placement::new(A, Zone::Left)],
    };
    assert_eq!(case.drain(queued([show])), [Ok(Saved)]);
    case.check(Some(json!({"bar_items":[Placement::new(A, Zone::Left)]})), 1);
}

#[test]
fn only_hidden_changes_even_in_more_with_offline_rows_and_newer_unknown_fields() {
    let mut raw = json!({
        "bar_items":[
            {"id":B, "zone":"center", "hidden":true, "extra":1},
            {"id":AWAY, "zone":"left", "in_more":true, "later":{"v":7}},
            {"id":A, "zone":"right", "in_more":true, "extra":2}
        ],
        "panel":{"width":640, "height":400},
        "later":true
    });
    let mut case = Case::new(Some(raw.clone()));
    let original: Vec<Placement> = serde_json::from_value(raw["bar_items"].clone()).unwrap();
    let mut hidden = original.clone();
    hidden[2].hidden = true;
    let changes = queued([choice(A, &original, &hidden)]);
    raw["bar_items"][2]["extra"] = json!({"new":3});
    raw["panel"]["width"] = json!(700);
    case.kept.set(ISLAND, &raw).unwrap();
    case.check(Some(raw.clone()), 1);
    assert_eq!(case.drain(changes), [Ok(Saved)]);
    raw["bar_items"][2]["hidden"] = json!(true);
    case.check(Some(raw), 1);
}

#[test]
fn a_settings_edit_ahead_of_the_queue_wins_without_a_second_write() {
    let initial = json!({"bar_items":items(false), "extra":"unchanged"});
    let mut moved = items(false);
    moved.swap(0, 1);
    let mut more = items(false);
    more[1].in_more = true;
    let mut other = items(false);
    other[1].hidden = true;
    for (latest, result) in [(moved, Conflict), (more, Conflict), (other, Conflict), (items(true), Unchanged)] {
        let mut case = Case::new(Some(initial.clone()));
        let changes = queued([choice(A, &items(false), &items(true))]);
        let settings = Desk::new(case.kept.clone());
        assert_eq!(settings.set_bar_items(&items(false), &latest), Ok(Saved));
        let expected = json!({"bar_items":latest, "extra":"unchanged"});
        case.check(Some(expected.clone()), 1);
        assert_eq!(case.drain(changes), [Ok(result)]);
        case.check(Some(expected), 0);
    }
}

#[test]
fn bad_storage_is_not_repaired_or_deduplicated_by_either_message() {
    for raw in [
        Value::Null,
        json!({"bar_items":null}),
        json!({"bar_items":{}}),
        json!({"bar_items":[[A,"left"]]}),
        json!({"bar_items":[{"id":A, "zone":"unknown"}]}),
        json!({"bar_items":[{"id":A, "zone":"left", "hidden":1}]}),
        json!({"bar_items":[{"id":" ", "zone":"left"}]}),
        json!({"bar_items":[{"id":A, "zone":"left", "later":1}, {"id":A, "zone":"right", "later":2}]}),
    ] {
        let mut case = Case::new(Some(raw.clone()));
        let changes = queued([choice(A, &[], &items(true)), SizeChange::BarItems(items(true))]);
        assert!(matches!(case.drain(changes).as_slice(), [Err(_)]));
        case.check(Some(raw), 0);
    }
}

#[test]
fn two_rows_with_the_same_id_cannot_copy_the_first_rows_unknown_fields() {
    let raw = json!({"bar_items":[
        {"id":A, "zone":"left", "later":{"value":1}},
        {"id":A, "zone":"right", "later":{"value":2}}
    ]});
    let mut case = Case::new(Some(raw.clone()));
    let original = vec![Placement::new(A, Zone::Left), Placement::new(A, Zone::Right)];
    let mut proposed = original.clone();
    proposed[0].hidden = true;
    let checked = SizeChange::BarVisibility {
        id: A.to_owned(), original, offered: vec![Offered::new(A, Zone::Left, 0)], proposed: proposed.clone(),
    };
    proposed[1].hidden = true;
    let changes = queued([checked, SizeChange::BarItems(proposed)]);
    assert!(matches!(case.drain(changes).as_slice(), [Err(_)]));
    case.check(Some(raw), 0);
}

#[test]
fn invalid_targets_duplicates_and_other_edits_are_rejected_even_on_first_appearance() {
    let mut case = Case::new(None);
    let mut invalid = vec![
        choice(" ", &[], &items(true)),
        choice(AWAY, &[], &items(true)),
        choice(A, &[], &items(true)[1..]),
        choice(A, &[], &items(true)[..1]),
    ];
    let mut duplicate = items(true);
    duplicate.push(duplicate[0].clone());
    invalid.push(choice(A, &[], &duplicate));
    let mut extra = items(true);
    extra.push(Placement::new(AWAY, Zone::Center));
    invalid.push(choice(A, &[], &extra));
    let mut candidates = offered();
    candidates.push(candidates[0].clone());
    invalid.push(SizeChange::BarVisibility {
        id: A.into(), original: vec![], offered: candidates, proposed: items(true),
    });
    let mut moved = items(true);
    moved.swap(0, 1);
    let mut zone = items(true);
    zone[0].zone = Zone::Right;
    let mut target_more = items(true);
    target_more[0].in_more = true;
    let mut hidden = items(true);
    hidden[1].hidden = true;
    let mut more = items(true);
    more[1].in_more = true;
    for proposed in [moved, zone, target_more, hidden, more] {
        invalid.push(choice(A, &[], &proposed));
        invalid.push(choice(A, &items(false), &proposed));
    }
    let count = invalid.len();
    let reports = case.drain(queued(invalid));
    assert_eq!(reports.len(), count);
    assert!(reports.iter().all(Result::is_err));
    case.check(None, 0);
}

#[test]
fn neither_an_offline_target_nor_a_damaged_original_is_a_menu_choice() {
    let mut original = items(false);
    original.push(Placement::new(AWAY, Zone::Right));
    let raw = json!({"bar_items":original});
    let mut case = Case::new(Some(raw.clone()));
    let mut proposed = original.clone();
    proposed[2].hidden = true;
    let offline = choice(AWAY, &original, &proposed);
    let missing = choice(A, &original, &items(true));
    let mut duplicate = original.clone();
    duplicate.push(original[1].clone());
    let mut bad = duplicate.clone();
    bad[0].hidden = true;
    let changes = queued([offline, missing, choice(A, &duplicate, &bad), SizeChange::BarItems(bad)]);
    assert!(matches!(case.drain(changes).as_slice(), [Err(_), Err(_), Err(_)]));
    case.check(Some(raw), 0);
}

#[test]
fn opposite_choices_use_their_own_snapshots_in_queue_order() {
    let mut case = Case::new(None);
    let hide = choice(A, &[], &items(true));
    let show = choice(A, &items(true), &items(false));
    assert_eq!(case.drain(queued([hide, show])), [Ok(Saved), Ok(Saved)]);
    case.check(Some(json!({"bar_items":items(false)})), 2);
}

#[test]
fn after_a_failed_write_the_next_choice_cannot_commit_the_failed_draft() {
    let mut case = Case::new(None);
    let hide = choice(A, &[], &items(true));
    let mut both_hidden = items(true);
    both_hidden[1].hidden = true;
    let second = choice(B, &items(true), &both_hidden);
    case.fail_first(hide, second, Conflict);
    case.check(None, 0);
}

#[test]
fn reversing_a_failed_choice_on_saved_rows_needs_no_write_when_storage_recovers() {
    let before = json!({"bar_items":items(false), "later":7});
    let mut case = Case::new(Some(before.clone()));
    let hide = choice(A, &items(false), &items(true));
    let show = choice(A, &items(true), &items(false));
    case.fail_first(hide, show, Unchanged);
    case.check(Some(before), 0);
}

#[test]
fn legacy_menu_can_hide_once_but_cannot_restore_an_older_order() {
    let mut case = Case::new(None);
    let legacy = SizeChange::BarItems(items(true));
    assert!(case.drain(queued([legacy])).is_empty());
    case.check(Some(json!({"bar_items":items(true)})), 1);
    let latest = json!({"bar_items":[
        {"id":B, "zone":"left", "later":2}, {"id":A, "zone":"left", "hidden":true, "later":1}
    ]});
    case.kept.set(ISLAND, &latest).unwrap();
    case.check(Some(latest.clone()), 1);
    assert!(case.drain(queued([SizeChange::BarItems(items(false))])).is_empty());
    case.check(Some(latest), 0);
}
