use serde_json::{json, Map, Value};

use super::state::{
    is_selected, notice_apps, notice_from, selected_apps, valid_app_id, AppNoticesState, Arrivals,
    SelectedApp, MAX_SELECTED,
};
use crate::toast_notifications::{ToastApp, ToastItem};

fn config(apps: Value) -> Map<String, Value> {
    json!({ "apps": apps.to_string() }).as_object().cloned().unwrap()
}

fn item(id: u32, aumid: &str, name: &str, texts: &[&str]) -> ToastItem {
    ToastItem {
        id,
        ticks: 1_000 + i64::from(id),
        created_at: 10_000 + i64::from(id),
        app: ToastApp { aumid: aumid.into(), display_name: name.into() },
        texts: texts.iter().map(|text| (*text).into()).collect(),
    }
}

fn selected(id: &str, name: &str) -> SelectedApp {
    SelectedApp { id: id.into(), name: name.into() }
}

#[test]
fn selected_apps_reads_the_json_string_and_drops_bad_or_repeated_entries() {
    let apps = selected_apps(&config(json!([
        { "id": " com.squirrel.Teams.Teams ", "name": " Teams " },
        { "id": "COM.SQUIRREL.TEAMS.TEAMS", "name": "again" },
        { "id": "", "name": "empty" },
        { "id": "bad\"id", "name": "quote" },
        { "name": "no id" },
        { "id": "Microsoft.Outlook" },
        "not an object",
    ])));
    assert_eq!(apps, vec![selected("com.squirrel.Teams.Teams", "Teams"), selected("Microsoft.Outlook", "")]);
}

#[test]
fn selected_apps_is_empty_for_a_missing_or_broken_config_and_capped() {
    assert!(selected_apps(&Map::new()).is_empty());
    assert!(selected_apps(&json!({ "apps": true }).as_object().cloned().unwrap()).is_empty());
    assert!(selected_apps(&json!({ "apps": "{oops" }).as_object().cloned().unwrap()).is_empty());
    let many: Vec<Value> = (0..80).map(|n| json!({ "id": format!("App{n}"), "name": "" })).collect();
    assert_eq!(selected_apps(&config(Value::Array(many))).len(), MAX_SELECTED);
}

#[test]
fn app_ids_must_be_short_printable_and_without_quotes() {
    assert!(valid_app_id("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"));
    assert!(!valid_app_id("  "));
    assert!(!valid_app_id("a\nb"));
    assert!(!valid_app_id(&"x".repeat(257)));
    assert!(is_selected(&[selected("Teams", "")], "teams"));
    assert!(!is_selected(&[selected("Teams", "")], "Outlook"));
}

#[test]
fn the_first_poll_only_remembers_what_is_already_in_the_action_center() {
    let mut arrivals = Arrivals::default();
    assert!(arrivals.take_new(vec![item(1, "Teams", "Teams", &["old"])], |_| false).is_empty());
    let fresh = arrivals.take_new(vec![
        item(3, "Teams", "Teams", &["newer"]),
        item(1, "Teams", "Teams", &["old"]),
        item(2, "Teams", "Teams", &["new"]),
    ], |_| false);
    assert_eq!(fresh.iter().map(|item| item.id).collect::<Vec<_>>(), vec![2, 3]);
    assert!(arrivals.take_new(vec![item(2, "Teams", "Teams", &["new"])], |_| false).is_empty());
    arrivals.reset();
    assert!(arrivals.take_new(vec![item(4, "Teams", "Teams", &["after reset"])], |_| false).is_empty());
}

#[test]
fn notices_another_source_took_care_of_are_not_replayed_when_it_is_switched_off() {
    let mut arrivals = Arrivals::default();
    let old = || item(1, "Feishu", "Feishu", &["old"]);
    let covered = |item: &ToastItem| item.app.aumid == "Feishu";
    assert!(arrivals.take_new(Vec::new(), covered).is_empty());
    assert!(arrivals.take_new(vec![old()], covered).is_empty());

    assert!(arrivals.take_new(vec![old()], |_| false).is_empty());
    let fresh = arrivals.take_new(vec![old(), item(2, "Feishu", "Feishu", &["new"])], |_| false);
    assert_eq!(fresh.iter().map(|item| item.id).collect::<Vec<_>>(), vec![2]);
}

#[test]
fn a_notice_takes_title_body_and_a_name_from_the_toast_or_the_selection() {
    let notice = notice_from(
        &item(7, "com.squirrel.Teams.Teams", "", &[" Alice ", "", "Lunch?", "At noon"]),
        &[selected("com.squirrel.teams.teams", "Teams")],
        Some("data:image/png;base64,AA==".into()),
    );
    assert_eq!(notice.app_name, "Teams");
    assert_eq!(notice.title, "Alice");
    assert_eq!(notice.body, "Lunch?\nAt noon");
    assert_eq!(notice.id, "com.squirrel.Teams.Teams:7:1007");
    assert_eq!(notice.created_at, 10_007);
    assert_eq!(notice.icon.as_deref(), Some("data:image/png;base64,AA=="));

    let bare = notice_from(&item(8, "Some.App", "", &[]), &[], None);
    assert_eq!((bare.app_name.as_str(), bare.title.as_str(), bare.body.as_str()), ("Some.App", "Some.App", ""));

    let long = "长".repeat(400);
    let trimmed = notice_from(&item(9, "A", "A", &["t", &long]), &[], None);
    assert_eq!(trimmed.body.chars().count(), 300);
}

#[test]
fn notice_apps_marks_apps_a_dedicated_source_already_handles() {
    let apps = notice_apps(
        vec![
            ToastApp { aumid: "com.squirrel.Feishu.Feishu".into(), display_name: "飞书".into() },
            ToastApp { aumid: "Microsoft.Outlook".into(), display_name: " Outlook ".into() },
            ToastApp { aumid: "bad\nid".into(), display_name: "x".into() },
        ],
        |app| app.aumid.contains("Feishu").then_some("feishu"),
    );
    assert_eq!(apps.len(), 2);
    assert_eq!(apps[0].covered_by, Some("feishu"));
    assert_eq!((apps[1].name.as_str(), apps[1].covered_by), ("Outlook", None));
}

#[test]
fn the_state_is_sent_in_camel_case() {
    let state = AppNoticesState {
        apps: notice_apps(vec![ToastApp { aumid: "A".into(), display_name: "A".into() }], |_| None),
        ..AppNoticesState::default()
    };
    assert_eq!(
        serde_json::to_value(state).unwrap(),
        json!({ "status": "disabled", "error": null, "apps": [{ "id": "A", "name": "A", "coveredBy": null }] })
    );
}
