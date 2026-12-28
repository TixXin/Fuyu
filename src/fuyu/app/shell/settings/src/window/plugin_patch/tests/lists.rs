use app_kit::form::FormAction;
use gpui::{Modifiers, Role, VisualTestContext, point, px, size};

use super::*;

fn cell(id: &'static str, column: &'static str, value: Value) -> Input {
    Input::Row(spec::key(ID, "items"), RecordEdit::Cell { id: id.into(), column: column.into(), value })
}

fn number(column: &'static str, value: f64) -> Input {
    cell("a", column, Value::Number(value))
}

pub(super) fn press_first(cx: &mut VisualTestContext, role: Role, name: &str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let middle = cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let bounds = tree.nodes.iter().filter(|(_, n)| n.role() == role && n.label() == Some(name))
            .filter_map(|(_, node)| node.bounds()).min_by(|a, b| a.y0.total_cmp(&b.y0)).unwrap();
        let scale = f64::from(window.scale_factor());
        point(px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32))
    });
    cx.simulate_click(middle, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
async fn correcting_a_second_row_never_saves_disabled_drafts(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    cx.update(|cx| install(Theme::new(&Spec { lang: Lang::Zh, ..Spec::default() }), cx));
    for kind in ["rust", "node"] {
        let example = runtime.spawn(Example::new(kind)).await.unwrap();
        let kernel = example.kernel.clone();
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut view = SettingsWindow::new(Arc::new(Told::default()), Target::Plugin(ID.into()), window, cx);
            view.connect_plugin_pages(kernel, |_, _, _, _, _, _| None, window, cx);
            view
        });
        cx.simulate_resize(size(px(1100.0), px(1600.0)));
        cx.simulate_accessibility_activation();
        cx.update(|_, cx| view.update(cx, |view, _| std::mem::replace(&mut view.queue, Task::ready(())))).await;
        let key = spec::key(ID, "items");
        let (before, stamp, original) = view.read_with(cx, |view, _| {
            (view.changes, view.forms.stamp(ID).unwrap(), view.facts.entries[0].values["items"].clone())
        });
        let mut draft = original.clone();
        for (index, id, column, expected) in [
            (0usize, "a", "short", json!("B")),
            (0, "a", "mark", json!("private")),
            (0, "a", "on", json!(false)),
            (1, "b", "short", json!("C")),
        ] {
            if let Some(text) = expected.as_str() {
                cx.update(|window, cx| view.update(cx, |view, cx| {
                    let form = view.form.clone();
                    let name = format!("record {key} 1:{id} {column}");
                    let value = Value::Text(text.to_owned().into());
                    let (key, edit) = form.read(cx).cell_edit(&name, &value).unwrap();
                    view.plugin_form(&form, &FormAction::Record { key, edit }, window, cx);
                }));
            } else {
                press_first(cx, Role::Switch, "启用");
            }
            draft[index][column] = expected;
            view.read_with(cx, |view, _| {
                let shown = &view.facts.entries[0];
                assert_eq!(shown.values.drafts["items"], draft);
                assert_eq!(shown.values["items"], original);
                assert_eq!(view.changes, before);
                assert!(view.forms.current(&stamp));
            });
        }
        cx.update(|_, cx| view.update(cx, |view, _| {
            assert!(view.facts.entries[0].settings.iter().find(|s| s.key == "items").unwrap().accepts(&draft));
            assert_eq!(view.problem, Some(Issue::Blocked.message(Lang::Zh)));
            let fields = spec::sections(&view.facts.entries, Lang::Zh).pop().unwrap().1.fields;
            let Control::Records { rows, .. } = &fields.iter().find(|f| f.key == key).unwrap().control else { panic!() };
            assert!(rows[0].cells.iter().any(|c| c.title == "简称" && !c.blocked.is_empty()));
            assert!(!rows[0].cells.iter().any(|c| c.title == "标记"));
            assert!(view.finish_plugins().is_empty());
        }));
        for on in [true, false] {
            press_first(cx, Role::Switch, "启用");
            draft[0]["on"] = json!(on);
            view.read_with(cx, |view, _| {
                assert_eq!(view.editable_plugin_field(&key).unwrap().1, draft);
                assert!(view.facts.entries[0].values.drafts.is_empty());
            });
        }
        let queue = cx.update(|_, cx| view.update(cx, |view, _| {
            assert_eq!(view.changes, before + 2);
            std::mem::replace(&mut view.queue, Task::ready(()))
        }));
        queue.await;
        let saved = example.snapshot().await;
        assert_eq!(saved.values()["items"], json!([
            {"uid":"a","short":"B","mark":"private","on":false}, {"uid":"b","short":"C","on":true}
        ]));
        press_first(cx, Role::Button, "加 费用");
        press_first(cx, Role::Button, "加 档位");
        let rest = cx.update(|window, cx| view.update(cx, |view, _| {
            assert_eq!(view.forms.typing.len(), 2);
            let stamp = view.forms.stamp(ID).unwrap();
            let rest = view.rest();
            let draft = &view.facts.entries[0].values.drafts["items"];
            assert_eq!(draft[0]["fee"], 2);
            assert_eq!(draft[0]["rate"], 2);
            assert!(view.forms.current(&stamp));
            assert_eq!(view.problem, Some(Issue::Blocked.message(Lang::Zh)));
            window.remove_window();
            rest
        }));
        runtime.spawn(rest).await.unwrap();
        assert_eq!(example.snapshot().await.values()["items"], saved.values()["items"]);
        example.kernel.close().await;
    }
}

#[tokio::test]
async fn numbers_use_the_final_row_and_list_conditions_in_either_order() {
    for kind in ["rust", "node"] {
        let example = Example::new(kind).await;
        let (mut forms, original) = example.open().await;
        for reverse in [false, true] {
            for (key, gate) in [("fee", number("rate", 2.0)), ("score", number("rate", 2.0)),
                ("score", field("limit", Value::Number(2.0)))] {
                let mut inputs = [number(key, 2.0), gate];
                if reverse { inputs.reverse(); }
                let mut shown = original.clone();
                assert!(matches!(edits::apply(&mut shown, &inputs), Err(Issue::Blocked)));
                assert_eq!(shown.values.drafts["items"][0][key], 2);
                assert_eq!(shown.values["items"], original.values["items"]);
            }
            let mut shown = original.clone();
            let mut inputs = [number("rate", 3.0), number("score", 2.0)];
            if reverse { inputs.reverse(); }
            let Ok(changes) = edits::apply(&mut shown, &inputs) else { panic!() };
            let mut expected = original.values["items"].clone();
            expected[0]["rate"] = json!(3);
            expected[0]["score"] = json!(2);
            assert_eq!(changes, change("items", expected));
        }
        let owner = forms.owners.get_mut(ID).unwrap();
        let mut stale = original.values["items"].clone();
        stale[0]["rate"] = json!(2);
        stale[0]["score"] = json!(2);
        let rejected = owner.queue(change("items", stale));
        assert!(!rejected.save(Some(example.kernel.clone())).await.saved());
        assert!(!example.snapshot().await.is_set("items"));
        example.kernel.close().await;
    }
}

#[tokio::test]
async fn disabling_a_row_keeps_pending_values_and_only_reset_clears_an_override() {
    let example = Example::new("rust").await;
    let (mut forms, mut shown) = example.open().await;
    let owner = forms.owners.get_mut(ID).unwrap();
    let original = shown.values["items"].clone();
    let mut first = original.clone();
    first[0]["mark"] = json!("pending");
    let write = owner.queue(change("items", first.clone()));
    owner.project(&mut shown);
    let mut changes = Edits::new();
    assert!(apply(&mut shown, &cell("a", "on", Value::Flag(false)), &mut changes).is_ok());
    first[0]["on"] = json!(false);
    assert_eq!(changes, change("items", first.clone()));
    let off = owner.queue(changes);
    let mut changes = Edits::new();
    assert!(apply(&mut shown, &cell("a", "short", Value::Text("X".into())), &mut changes).is_err());
    assert!(changes.is_empty());
    assert!(write.save(Some(example.kernel.clone())).await.saved());
    assert!(off.save(Some(example.kernel.clone())).await.saved());
    assert_eq!(example.snapshot().await.values()["items"], first);
    let (mut fresh, mut shown) = example.open().await;
    let owner = fresh.owners.get_mut(ID).unwrap();
    assert!(apply(&mut shown, &cell("a", "on", Value::Flag(true)), &mut changes).is_ok());
    let enable = owner.queue(std::mem::take(&mut changes));
    assert!(apply(&mut shown, &cell("a", "mark", Value::Text("kept".into())), &mut changes).is_ok());
    assert_eq!(changes, change("items", original));
    assert!(enable.save(Some(example.kernel.clone())).await.saved());
    assert!(owner.queue(changes).save(Some(example.kernel.clone())).await.saved());
    assert!(example.snapshot().await.is_set("items"));
    let reset = Input::Row(spec::key(ID, "items"), RecordEdit::Reset);
    let Ok(clear) = edits::apply(&mut shown, &[reset]) else { panic!() };
    assert!(owner.queue(clear).save(Some(example.kernel.clone())).await.saved());
    assert!(!example.snapshot().await.is_set("items"));
    example.kernel.close().await;
}

#[tokio::test]
async fn a_hidden_mark_follows_its_id_until_removed_reset_or_reenabled() {
    let example = Example::new("node").await;
    let (mut forms, mut shown) = example.open().await;
    let original = shown.values["items"].clone();
    let mut changes = Edits::new();
    let row = |edit| Input::Row(spec::key(ID, "items"), edit);
    for input in [
        cell("b", "short", Value::Text("A".into())),
        cell("a", "mark", Value::Text("draft".into())),
        cell("a", "on", Value::Flag(false)),
        row(RecordEdit::Move("a".into(), "b".into())),
        cell("b", "short", Value::Text("C".into())),
    ] {
        assert!(matches!(apply(&mut shown, &input, &mut changes), Ok(()) | Err(Issue::Blocked)));
        assert!(changes.is_empty());
        assert_eq!(shown.values["items"], original);
    }
    let proposed = &shown.values.drafts["items"];
    assert_eq!(proposed[0]["short"], "C");
    assert_eq!(proposed[1]["uid"], "a");
    assert_eq!(proposed[1]["mark"], "draft");
    let mut reset = shown.clone();
    assert!(apply(&mut reset, &row(RecordEdit::Reset), &mut changes).is_ok());
    assert!(reset.values.drafts.is_empty());
    assert_eq!(changes.remove("items"), Some(None));
    assert!(apply(&mut shown, &row(RecordEdit::Remove("a".into())), &mut changes).is_ok());
    assert_eq!(changes, change("items", json!([{"uid":"b","short":"C","on":true}])));
    let pending = forms.owners.get_mut(ID).unwrap().queue(changes);
    example.install("node").await;
    assert!(!pending.save(Some(example.kernel.clone())).await.saved());
    assert!(!example.snapshot().await.is_set("items"));
    example.kernel.close().await;
}

#[test]
fn new_row_defaults_are_allowed_but_edits_to_off_platform_cells_are_not() {
    let mut table = crate::tests::hosts();
    let other = if cfg!(windows) { "macos" } else { "windows" };
    let port = &mut table.extra.get_mut("item_fields").unwrap()[3];
    port["default"] = Json::Null;
    port["systems"] = json!([other]);
    table.default[0]["port"] = json!(7);
    let mut shown = entry(ID, vec![table]);
    let mut edits = Edits::new();
    let row = |edit| Input::Row(spec::key(ID, "hosts"), edit);
    assert!(apply(&mut shown, &row(RecordEdit::Add), &mut edits).is_ok());
    assert!(edits.is_empty());
    let id = shown.values.drafts["hosts"][1]["id"].as_str().unwrap().to_owned();
    let fill = row(RecordEdit::Cell { id: id.clone().into(), column: "name".into(), value: Value::Text("two".into()) });
    let mut stale = shown.clone();
    stale.values.drafts.get_mut("hosts").unwrap()[1]["port"] = json!(8);
    assert!(matches!(apply(&mut stale, &fill, &mut edits), Err(Issue::Blocked)));
    assert!(edits.is_empty());
    assert!(apply(&mut shown, &fill, &mut edits).is_ok());
    assert_eq!(shown.values["hosts"][1]["port"], 1);
    assert_eq!(shown.values["hosts"][0]["port"], 7);
    edits.clear();
    assert!(apply(&mut shown, &fill, &mut edits).is_ok());
    assert!(edits.is_empty());
    assert!(apply(&mut shown, &row(RecordEdit::Move(id.into(), "a".into())), &mut edits).is_ok());
    let moved = edits["hosts"].as_ref().unwrap();
    assert_eq!(moved[0]["port"], 1);
    assert_eq!(moved[1]["port"], 7);
}
