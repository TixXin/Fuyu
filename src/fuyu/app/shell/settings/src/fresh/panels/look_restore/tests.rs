use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::Lang;
use serde_json::{Value, json};

use super::{Report, Request, Row, pages};
use crate::{Desk, fresh::{SettingsLayout, known::Known}};

fn sample(look: &Value) -> (tempfile::TempDir, Preferences, Desk) {
    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    kept.set("look", look).unwrap();
    let desk = Desk::new(kept.clone());
    (dir, kept, desk)
}

fn listed(desk: &Desk) -> (pages::Index, Vec<String>) {
    let known = Known::read(desk);
    let (index, groups) = pages::Index::read(&known, Lang::Zh, &SettingsLayout::default(), &Default::default());
    let rows = groups.iter().flat_map(|group| &group.items)
        .filter(|row| super::field(&row.id)).map(|row| row.id.to_string()).collect();
    (index, rows)
}

fn reset(index: &pages::Index, id: &str) -> Request {
    let original = Arc::clone(index.look_row(id).unwrap());
    Request::Reset(Row { key: pages::field_of(id).unwrap().to_owned().into(), title: id.to_owned().into(), original })
}

fn undo(report: Report, desk: &Desk) -> Report {
    let requests = report.saved.into_iter().rev().map(Request::Undo).collect();
    Report { undo: true, ..Report::default() }.run(requests, desk).report
}

#[test]
fn a_manual_default_is_listed_but_an_absent_key_is_not() {
    for raw in [json!(1.0), json!(1.001)] {
        let (_dir, kept, desk) = sample(&json!({"font_scale":raw, "extra":42}));
        let (index, ids) = listed(&desk);
        assert_eq!(ids, ["text|look/font_scale"]);
        assert!(index.can_restore(&ids[0]));
        let saved = Report::default().run(vec![reset(&index, &ids[0])], &desk).report;
        assert_eq!(saved.done, 1);
        assert_eq!(kept.get::<Value>("look").unwrap(), Some(json!({"extra":42})));
        assert!(listed(&desk).1.is_empty());
        assert_eq!(undo(saved, &desk).done, 1);
        assert_eq!(kept.get::<Value>("look").unwrap(), Some(json!({"font_scale":raw,"extra":42})));
    }
}

#[test]
fn a_hidden_child_cannot_join_the_batch_when_a_parent_is_reset() {
    let original = json!({"idle_dim":false,"idle_dim_seconds":30.4,"accent_from_system":true,"accent":123,"base":null});
    let (_dir, kept, desk) = sample(&original);
    let (index, ids) = listed(&desk);
    for (key, parent) in [("look/idle_dim_seconds","look/idle_dim"), ("look/accent","look/accent_from_system")] {
        let id = ids.iter().find(|id| pages::field_of(id) == Some(key)).unwrap();
        assert_eq!(index.changed_target(id), Some(parent));
        assert!(!index.can_restore(id));
    }
    let requests = ids.iter().filter(|id| index.can_restore(id)).map(|id| reset(&index, id)).collect();
    let saved = Report::default().run(requests, &desk).report;
    assert_eq!(saved.done, 3);
    assert_eq!(kept.get::<Value>("look").unwrap(), Some(json!({"idle_dim_seconds":30.4,"accent":123})));
    assert_eq!(undo(saved, &desk).done, 3);
    assert_eq!(kept.get::<Value>("look").unwrap(), Some(original));
}

#[test]
fn an_equal_rounded_value_cannot_authorize_either_direction() {
    let (_dir, kept, desk) = sample(&json!({"font_scale":1.15}));
    let (index, ids) = listed(&desk);
    let later = json!({"font_scale":1.151});
    kept.set("look", &later).unwrap();
    let skipped = Report::default().run(vec![reset(&index, &ids[0])], &desk).report;
    assert_eq!(skipped.done, 0);
    assert!(skipped.saved.is_empty());
    assert_eq!(kept.get::<Value>("look").unwrap(), Some(later.clone()));
    kept.set("look", &json!({"font_scale":1.15})).unwrap();
    let saved = Report::default().run(vec![reset(&index, &ids[0])], &desk).report;
    assert_eq!(saved.done, 1);
    kept.set("look", &later).unwrap();
    assert_eq!(undo(saved, &desk).done, 0);
    assert_eq!(kept.get::<Value>("look").unwrap(), Some(later));
}

#[test]
fn font_undo_preserves_the_pair_and_absent_parts() {
    for raw in [json!({"face":"usual"}), json!({"font":null}), json!({"font":"Arial","face":"mono"}), json!({"face":"rounded"})] {
        let (_dir, kept, desk) = sample(&raw);
        let (index, ids) = listed(&desk);
        assert_eq!(ids, ["text|look/font"]);
        let saved = Report::default().run(vec![reset(&index, &ids[0])], &desk).report;
        assert_eq!(kept.get::<Value>("look").unwrap(), Some(json!({})));
        assert_eq!(undo(saved, &desk).done, 1);
        assert_eq!(kept.get::<Value>("look").unwrap(), Some(raw));
    }
}
