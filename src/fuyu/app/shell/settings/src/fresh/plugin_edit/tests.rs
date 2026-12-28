use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::{Spec, Theme, form::{FormAction, RecordEdit}};
use gpui::{Entity, SharedString, TestAppContext, VisualTestContext};
use serde_json::json;

use super::*;
use crate::{
    SecretError,
    fresh::OpenFresh,
    spec::table::{declared, edited},
    tests::{entry, hosts, lock, setting, source::{Said, Told, card, facts}},
};

const PLUGIN: &str = "@one/first";
const PAGE: &str = "plugin:@one/first";

type Shown<'a> = (Arc<Told>, Entity<FreshSettings>, &'a mut VisualTestContext);

fn key(name: &str) -> SharedString {
    spec::key(PLUGIN, name)
}

fn opened<'a>(folder: &std::path::Path, cx: &'a mut TestAppContext) -> Shown<'a> {
    let mut secret = setting("token", SettingKind::Password, Json::Null);
    secret.extra.insert("secret_id".into(), json!("kept-as"));
    let mut facts = facts();
    facts.cards = vec![card(PLUGIN, Status::Running)];
    facts.entries = vec![entry(PLUGIN, vec![secret, hosts(), setting("note", SettingKind::Text, json!(""))])];
    let source = Arc::new(Told::default());
    *lock(&source.facts) = facts;
    *lock(&source.plugins) = Some(Default::default());
    let kept = Preferences::open(folder.join("settings.json")).0;
    let given = OpenFresh { source: source.clone(), kept, island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(given, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.go(PAGE.into(), window, cx));
    cx.run_until_parked();
    (source, view, cx)
}

fn act(view: &Entity<FreshSettings>, cx: &mut VisualTestContext, event: FormAction) {
    view.update_in(cx, |view, window, cx| {
        let form = view.form.clone();
        view.plugin_action(&form, &event, window, cx);
    });
    cx.run_until_parked();
}

fn edit(view: &Entity<FreshSettings>, cx: &mut VisualTestContext, edit: RecordEdit) {
    act(view, cx, FormAction::Record { key: key("hosts"), edit });
}

fn cell(id: &str, column: &'static str, text: &'static str) -> RecordEdit {
    RecordEdit::Cell { id: id.to_owned().into(), column: column.into(), value: Value::Text(text.into()) }
}

fn give(view: &Entity<FreshSettings>, cx: &mut VisualTestContext, secret: Option<&'static str>) {
    act(view, cx, FormAction::Secret { key: key("token"), replacement: secret.map(Into::into) });
}

fn table(view: &Entity<FreshSettings>, cx: &mut VisualTestContext) -> Json {
    view.read_with(cx, |view, _| {
        let entry = view.known.facts.entries.iter().find(|entry| entry.plugin == PLUGIN).unwrap();
        entry.draft(entry.settings.iter().find(|field| field.key == "hosts").unwrap()).clone()
    })
}

fn undo(view: &Entity<FreshSettings>, cx: &mut VisualTestContext) {
    view.update_in(cx, |view, window, cx| view.undo_topic(window, cx));
    cx.run_until_parked();
}

fn saved(source: &Told) -> Vec<Option<Json>> {
    source.take().into_iter().filter_map(|said| match said {
        Said::Set(_, name, value) if name == "hosts" => Some(value),
        _ => None,
    }).collect()
}

#[gpui::test]
fn a_row_waits_until_it_fits_and_every_step_can_be_undone(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    let first = table(&view, cx);
    edit(&view, cx, RecordEdit::Add);
    let added = table(&view, cx);
    let id = added[1]["id"].as_str().unwrap().to_owned();
    assert!(saved(&source).is_empty());
    edit(&view, cx, cell(&id, "name", "one"));
    assert!(saved(&source).is_empty());
    edit(&view, cx, cell(&id, "name", "two"));
    let full = table(&view, cx);
    assert_eq!(saved(&source), [Some(full.clone())]);
    edit(&view, cx, RecordEdit::Move(id.clone().into(), "a".into()));
    assert_eq!(table(&view, cx)[0]["name"], json!("two"));
    source.take();
    undo(&view, cx);
    assert_eq!(saved(&source), [Some(full)]);
    undo(&view, cx);
    undo(&view, cx);
    assert_eq!(table(&view, cx), added);
    assert!(saved(&source).is_empty());
    undo(&view, cx);
    assert_eq!(table(&view, cx), first);
    assert_eq!(saved(&source), [None]);
    assert!(!view.read_with(cx, |view, _| view.has_topic_undo()));
}

#[gpui::test]
fn an_unfinished_table_is_still_there_after_leaving_and_rereading(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    edit(&view, cx, cell("a", "site", "nowhere"));
    let draft = table(&view, cx);
    view.update_in(cx, |view, window, cx| {
        view.go(crate::pages::GENERAL.into(), window, cx);
        view.reload(cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.go(PAGE.into(), window, cx));
    cx.run_until_parked();
    assert_eq!(table(&view, cx), draft);
    assert!(saved(&source).is_empty());
    undo(&view, cx);
    assert_ne!(table(&view, cx), draft);
    assert!(saved(&source).is_empty());
}

#[gpui::test]
fn a_table_changed_elsewhere_is_not_written_over(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    edit(&view, cx, cell("a", "site", "nowhere"));
    let theirs = json!([{"id": "z", "name": "theirs", "site": "https://z.example", "port": 2}]);
    lock(&source.facts).entries[0].values.insert("hosts".into(), theirs.clone());
    view.update(cx, |view, cx| view.reload(cx));
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(view.plugin_edit.tables.is_empty());
        assert_eq!(view.plugin_edit.failed[PLUGIN].reason, Word::PluginEditChanged);
    });
    edit(&view, cx, RecordEdit::Remove("z".into()));
    assert!(saved(&source).is_empty());
    assert_eq!(lock(&source.facts).entries[0].values["hosts"], theirs);
}

#[gpui::test]
fn a_cell_still_being_typed_is_saved_when_the_window_closes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    view.update_in(cx, |view, _, cx| {
        let typed = FormTyped { key: format!("record {} 1:a name", key("hosts")).into(), value: Some(Value::Text("last".into())) };
        let form = view.form.clone();
        assert!(view.table_typed(&form, &typed, cx));
        view.rest(cx)();
    });
    let written = saved(&source);
    assert_eq!(written[0].as_ref().unwrap()[0]["name"], json!("last"));
}

#[gpui::test]
fn a_removed_row_is_not_brought_back_by_input_that_arrives_late(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    let first = table(&view, cx);
    edit(&view, cx, RecordEdit::Add);
    let id = table(&view, cx)[1]["id"].as_str().unwrap().to_owned();
    let typed = FormTyped {
        key: format!("record {} {}:{id} name", key("hosts"), id.len()).into(),
        value: Some(Value::Text("late".into())),
    };
    view.update_in(cx, |view, _, cx| {
        let form = view.form.clone();
        assert!(view.table_typed(&form, &typed, cx));
    });
    edit(&view, cx, RecordEdit::Remove(id.into()));
    view.update_in(cx, |view, _, cx| {
        let form = view.form.clone();
        assert!(!view.table_typed(&form, &typed, cx));
        view.rest(cx)();
    });
    assert_eq!(table(&view, cx), first);
    assert!(saved(&source).is_empty());
}

#[gpui::test]
fn two_rows_can_trade_unique_names_and_only_the_finished_table_is_saved(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    edit(&view, cx, RecordEdit::Add);
    let id = table(&view, cx)[1]["id"].as_str().unwrap().to_owned();
    edit(&view, cx, cell(&id, "name", "two"));
    source.take();
    edit(&view, cx, cell("a", "name", "two"));
    assert!(saved(&source).is_empty());
    edit(&view, cx, cell(&id, "name", "one"));
    let traded = table(&view, cx);
    assert_eq!((&traded[0]["name"], &traded[1]["name"]), (&json!("two"), &json!("one")));
    assert_eq!(saved(&source), [Some(traded)]);
}

#[test]
fn a_hidden_column_keeps_its_value_and_refuses_edits() {
    let mut field = hosts();
    field.extra.get_mut("item_fields").unwrap()[3]["hidden"] = json!(true);
    let old = json!([{"id": "a", "name": "one", "port": 7}]);
    let port = RecordEdit::Cell { id: "a".into(), column: "port".into(), value: Value::Number(2.0) };
    assert!(edited(&field, &old, &port).is_none());
    let renamed = declared(&field, edited(&field, &old, &cell("a", "name", "two")).unwrap());
    assert_eq!(renamed[0]["port"], json!(7));
}

#[gpui::test]
fn a_secret_is_kept_without_being_shown_logged_or_undone(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    give(&view, cx, Some("made-up"));
    assert_eq!(lock(&source.secrets).get(key("token").as_ref()).map(String::as_str), Some("made-up"));
    assert!(source.take().is_empty());
    view.read_with(cx, |view, _| {
        assert!(view.has_topic_note() && !view.has_topic_undo());
        assert!(!format!("{:?}", view.known.facts.entries[0]).contains("made-up"));
    });
    give(&view, cx, None);
    assert!(lock(&source.secrets).is_empty());
    assert!(!view.read_with(cx, |view, _| view.has_topic_undo()));
}

#[gpui::test]
fn a_secret_that_was_refused_leaves_the_old_one_and_says_why(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    give(&view, cx, Some("made-up"));
    *lock(&source.locked) = Some(SecretError::Locked);
    give(&view, cx, Some("another"));
    assert_eq!(lock(&source.secrets).get(key("token").as_ref()).map(String::as_str), Some("made-up"));
    let mut row = Field::new(key("token"), "token", app_kit::form::Control::Credential { kept: None, placeholder: "".into(), revision: 0 });
    view.read_with(cx, |view, _| view.plugin_edit.show_secret(&mut row, Lang::Zh));
    assert_eq!(row.wrong, Word::SecretLocked.shared(Lang::Zh));
    assert!(matches!(row.control, app_kit::form::Control::Credential { kept: Some(true), .. }));
}
