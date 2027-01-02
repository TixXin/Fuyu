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

fn opened_with<'a>(folder: &std::path::Path, settings: Vec<Setting>, cx: &'a mut TestAppContext) -> Shown<'a> {
    let mut facts = facts();
    facts.cards = vec![card(PLUGIN, Status::Running)];
    facts.entries = vec![entry(PLUGIN, settings)];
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

fn opened<'a>(folder: &std::path::Path, cx: &'a mut TestAppContext) -> Shown<'a> {
    let mut secret = setting("token", SettingKind::Password, Json::Null);
    secret.extra.insert("secret_id".into(), json!("kept-as"));
    opened_with(folder, vec![secret, hosts(), setting("note", SettingKind::Text, json!(""))], cx)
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
        drop(view.drain_close(cx));
    });
    cx.run_until_parked();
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
        drop(view.drain_close(cx));
    });
    cx.run_until_parked();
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

#[gpui::test]
fn unrelated_reload_keeps_form_and_typing_draft(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    let form_id = view.read_with(cx, |view, _| view.form.entity_id());
    view.update_in(cx, |view, _, cx| {
        view.plugin_typed(&FormTyped { key: key("note"), value: Some(Value::Text("draft".into())) }, cx);
    });
    lock(&source.facts).cards.push(card("@other/second", Status::Running));
    view.update(cx, |view, cx| view.reload(cx));
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert_eq!(view.form.entity_id(), form_id);
        assert!(view.plugin_edit.failed.is_empty());
        assert!(view.plugin_edit.typing.contains_key(&key("note")));
    });
    view.update_in(cx, |view, window, cx| {
        view.plugin_event(&FormEvent::Change { key: key("note"), value: Value::Text("draft".into()) }, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        source.take().into_iter().filter_map(|said| match said {
            Said::Set(_, name, value) if name == "note" => Some(value),
            _ => None,
        }).collect::<Vec<_>>(),
        [Some(json!("draft"))]
    );
}

#[gpui::test]
fn invalid_field_marks_only_that_row_without_locking_the_page(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut site = setting("site", SettingKind::Text, json!(""));
    site.extra.insert("validate".into(), json!("url"));
    let (source, view, cx) = opened_with(folder.path(), vec![site, setting("on", SettingKind::Toggle, json!(false))], cx);
    view.update_in(cx, |view, window, cx| {
        view.plugin_event(&FormEvent::Change { key: key("site"), value: Value::Text("example.com".into()) }, window, cx);
    });
    cx.run_until_parked();
    view.update(cx, |view, _| {
        assert!(view.plugin_edit.failed.is_empty());
        assert!(view.known.plugins[PLUGIN].as_ref().unwrap().stopped.get().is_none());
        let mut made = app_kit::form::FormSpec {
            sections: vec![app_kit::form::Section {
                fields: vec![Field::new(key("site"), "中site", app_kit::form::Control::Text { value: "".into(), placeholder: "".into() })],
                ..Default::default()
            }],
            ..Default::default()
        };
        view.plugin_fields(&mut made, Lang::Zh);
        let row = &made.sections[0].fields[0];
        assert!(!row.wrong.is_empty());
        assert_eq!(row.control.value(), Some(Value::Text("example.com".into())));
    });
    assert!(source.take().is_empty());
    view.update_in(cx, |view, window, cx| {
        view.fill(window, cx);
        view.plugin_event(&FormEvent::Change { key: key("on"), value: Value::Flag(true) }, window, cx);
        view.plugin_event(&FormEvent::Change { key: key("site"), value: Value::Text("https://example.com".into()) }, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        source.take(),
        [
            Said::Set(PLUGIN.into(), "on".into(), Some(json!(true))),
            Said::Set(PLUGIN.into(), "site".into(), Some(json!("https://example.com"))),
        ]
    );
    assert!(view.read_with(cx, |view, _| !view.plugin_edit.invalid.contains_key(&key("site"))));
}

#[gpui::test]
fn clearing_multiple_files_writes_empty_array(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut files = setting("files", SettingKind::File, json!(["/a.txt"]));
    files.extra.insert("multiple".into(), json!(true));
    let (source, view, cx) = opened_with(folder.path(), vec![files], cx);
    act(&view, cx, FormAction::Paths { key: key("files"), paths: Vec::new() });
    assert_eq!(source.take(), [Said::Set(PLUGIN.into(), "files".into(), Some(json!([])))]);
}

#[gpui::test]
fn secret_is_blocked_while_saving_and_finish_secrets_is_idempotent(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    view.update(cx, |view, _| {
        let kept = view.plugin_edit.secrets.entry(key("token")).or_default();
        kept.saving = Some(1);
        kept.is = Some(false);
        let mut row = Field::new(key("token"), "中token", app_kit::form::Control::Credential { kept: None, placeholder: "".into(), revision: 0 });
        view.plugin_edit.show_secret(&mut row, Lang::Zh);
        assert_eq!(row.blocked, Word::SavingSetting.shared(Lang::Zh));
        view.plugin_edit.secrets.entry(key("token")).or_default().saving = None;
    });
    cx.simulate_accessibility_activation();
    crate::tests::screen::press(cx, gpui::Role::PasswordInput, "中token");
    cx.simulate_input("half");
    let before = view.read_with(cx, |view, _| view.changes);
    view.update(cx, |view, cx| {
        view.finish_secrets(cx);
        view.finish_secrets(cx);
    });
    assert_eq!(view.read_with(cx, |view, _| view.changes), before + 1);
    view.update_in(cx, |view, window, cx| {
        let kept = view.plugin_edit.secrets.entry(key("token")).or_default();
        kept.saving = None;
        kept.is = Some(true);
        view.send_secrets(window, cx);
        view.finish_secrets(cx);
    });
    assert_eq!(view.read_with(cx, |view, _| view.changes), before + 1);
    assert!(lock(&source.secrets).is_empty());
}

#[gpui::test]
fn a_plugin_with_more_than_sixteen_settings_shows_page_search(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let fields: Vec<_> = (0..17).map(|i| setting(&format!("item_{i}"), SettingKind::Text, json!(""))).collect();
    let (_, _, cx) = opened_with(folder.path(), fields, cx);
    cx.simulate_accessibility_activation();
    assert!(crate::tests::screen::has(cx, "在本页搜索"));
}

#[gpui::test]
fn failed_table_undo_does_not_claim_undone(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    edit(&view, cx, cell("a", "name", "renamed"));
    *lock(&source.plugins) = None;
    undo(&view, cx);
    view.read_with(cx, |view, _| {
        assert_ne!(view.topic_said(Lang::Zh).as_deref(), Some("中hosts · 已撤销"));
        assert!(view.topic_said(Lang::Zh).is_none());
        assert!(view.plugin_edit.failed.contains_key(PLUGIN));
    });
}

#[gpui::test]
fn typing_on_a_plugin_page_during_an_in_flight_reload_survives_or_flags_external_change(cx: &mut TestAppContext) {
    use futures::{FutureExt, channel::oneshot};
    for changed_outside in [false, true] {
        let folder = tempfile::tempdir().unwrap();
        let (source, view, cx) = opened(folder.path(), cx);
        let note = key("note");
        let (release, held) = oneshot::channel();
        view.update_in(cx, |view, window, cx| {
            view.go(crate::pages::LOOK.into(), window, cx);
            view.writing = cx.spawn(async move |_, _| held.await.unwrap()).shared();
            view.reload(cx);
            view.go(PAGE.into(), window, cx);
            let form = view.form.clone();
            view.note_typed(&form, &FormTyped { key: note.clone(), value: Some(Value::Text("99".into())) }, window, cx);
            view.plugin_event(&FormEvent::Change { key: note.clone(), value: Value::Text("99".into()) }, window, cx);
            view.note_typed(&form, &FormTyped { key: note.clone(), value: None }, window, cx);
            assert_eq!(view.form.read(cx).value(&note), Some(Value::Text("99".into())));
        });
        if changed_outside {
            lock(&source.facts).entries[0].values.insert("note".into(), json!("theirs"));
        }
        release.send(()).unwrap();
        cx.run_until_parked();
        let writes: Vec<_> = source.take().into_iter().filter_map(|said| match said {
            Said::Set(_, name, value) if name == "note" => Some(value),
            _ => None,
        }).collect();
        if changed_outside {
            assert!(writes.is_empty());
            view.read_with(cx, |view, _| {
                assert_eq!(view.plugin_edit.failed[PLUGIN].reason, Word::PluginEditChanged);
                assert_eq!(view.plugin_edit.failed[PLUGIN].drafts[&note].value(Lang::En), "99");
            });
        } else {
            assert_eq!(writes, [Some(json!("99"))]);
            view.read_with(cx, |view, cx| {
                assert_eq!(view.form.read(cx).value(&note), Some(Value::Text("99".into())));
                assert!(!view.plugin_edit.failed.contains_key(PLUGIN));
            });
        }
    }
}

#[gpui::test]
fn typing_during_a_reload_survives_leaving_the_page_or_draining_close(cx: &mut TestAppContext) {
    use futures::{FutureExt, channel::oneshot};
    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    let note = key("note");
    let (release, held) = oneshot::channel();
    view.update_in(cx, |view, window, cx| {
        view.writing = cx.spawn(async move |_, _| held.await.unwrap()).shared();
        view.reload(cx);
        let form = view.form.clone();
        view.note_typed(&form, &FormTyped { key: note.clone(), value: Some(Value::Text("left-page".into())) }, window, cx);
        view.go(crate::pages::GENERAL.into(), window, cx);
        assert!(!view.plugin_edit.failed.contains_key(PLUGIN));
    });
    release.send(()).unwrap();
    cx.run_until_parked();
    let writes: Vec<_> = source.take().into_iter().filter_map(|said| match said {
        Said::Set(_, name, value) if name == "note" => Some(value),
        _ => None,
    }).collect();
    assert_eq!(writes, [Some(json!("left-page"))]);

    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    let (_release, held) = oneshot::channel::<()>();
    view.update_in(cx, |view, window, cx| {
        view.writing = cx.spawn(async move |_, _| { let _ = held.await; }).shared();
        view.reload(cx);
        let form = view.form.clone();
        view.note_typed(&form, &FormTyped { key: note.clone(), value: Some(Value::Text("closing".into())) }, window, cx);
        drop(view.drain_close(cx));
    });
    cx.run_until_parked();
    let writes: Vec<_> = source.take().into_iter().filter_map(|said| match said {
        Said::Set(_, name, value) if name == "note" => Some(value),
        _ => None,
    }).collect();
    assert_eq!(writes, [Some(json!("closing"))]);
}

#[gpui::test]
fn plugin_page_undo_runs_while_focused_in_a_clean_empty_input(cx: &mut TestAppContext) {
    use gpui::{Role, px, size};
    use crate::tests::screen::{press, press_starting, wait};
    let folder = tempfile::tempdir().unwrap();
    let fields = vec![
        setting("sound", SettingKind::Toggle, json!(false)),
        setting("tags", SettingKind::List, json!([])),
    ];
    let (source, _, cx) = opened_with(folder.path(), fields, cx);
    cx.simulate_resize(size(px(1100.0), px(900.0)));
    cx.simulate_accessibility_activation();
    wait(cx);
    press(cx, Role::Switch, "中sound");
    wait(cx);
    source.take();
    press_starting(cx, Role::TextInput, "添加 ");
    cx.simulate_keystrokes("secondary-z");
    wait(cx);
    let writes: Vec<_> = source.take().into_iter().filter_map(|said| match said {
        Said::Set(_, name, value) if name == "sound" => Some(value),
        _ => None,
    }).collect();
    assert_eq!(writes, [None]);
}
