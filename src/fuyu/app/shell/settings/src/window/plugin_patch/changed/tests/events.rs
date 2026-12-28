use std::{cell::Cell, rc::Rc};

use gpui::{MouseButton, MouseUpEvent, PlatformInput, SharedString};

use super::*;

struct Table {
    form: Entity<Form>,
    key: SharedString,
    cell: SharedString,
}

impl Table {
    fn capture(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext, plugin: &str) -> Self {
        view.read_with(cx, |view, cx| {
            let form = view.form.clone();
            let cell = SharedString::from(format!("record {plugin} items 1:b name"));
            let (key, _) = form.read(cx).cell_edit(&cell, &Value::Text("X".into())).unwrap();
            Self { form, key, cell }
        })
    }

    fn send(&self, cx: &mut VisualTestContext, edit: RecordEdit) {
        cx.update(|_, cx| self.form.update(cx, |_, cx| cx.emit(FormAction::Record { key: self.key.clone(), edit })));
    }

    fn type_name(&self, cx: &mut VisualTestContext, name: &'static str) {
        cx.update(|_, cx| self.form.update(cx, |_, cx| cx.emit(FormTyped {
            key: self.cell.clone(), value: Some(Value::Text(name.into())),
        })));
    }

    fn replay_all(&self, cx: &mut VisualTestContext) {
        self.send(cx, RecordEdit::Reset);
        self.send(cx, RecordEdit::Remove("b".into()));
        self.send(cx, RecordEdit::Add);
        self.send(cx, RecordEdit::Move("a".into(), "b".into()));
        self.send(cx, RecordEdit::Cell { id: "b".into(), column: "name".into(), value: Value::Text("X".into()) });
    }
}

fn sortable() -> String {
    FIELDS.replace("unique_by =", "sortable = true, unique_by =")
        .replace("default = \"\"", "default = \"C\"")
}

async fn notified(example: &mut Example, plugin: &str, names: &[&str]) {
    let (from, values) = example.runtime.block_on(async {
        timeout(Duration::from_secs(5), example.changes.recv()).await.unwrap().unwrap()
    });
    assert_eq!(from.as_ref(), plugin);
    let snapshot = example.kernel.settings_snapshot(plugin).await.unwrap();
    assert_eq!(snapshot.values()["items"], values["items"]);
    let rows = values["items"].as_array().unwrap();
    assert_eq!(rows.iter().map(|row| row["name"].as_str().unwrap()).collect::<Vec<_>>(), names);
}

#[gpui::test]
async fn delete_emitted_before_the_page_turn_cannot_write_after_it(cx: &mut TestAppContext) {
    let mut example = Example::new(cx);
    for id in [RUST, NODE] {
        example.add(id, &sortable());
        example.start(id);
    }
    let (view, cx) = example.open(RUST, cx);
    settle(&view, cx).await;
    let before = view.read_with(cx, |view, _| view.changes);
    for (id, other) in [(RUST, NODE), (NODE, RUST)] {
        turn(&view, cx, pages::PLUGINS, Some(id));
        let old = Table::capture(&view, cx, id);
        let seen = Rc::new(Cell::new(0));
        let (log, action) = (seen.clone(), old.key.clone());
        let _heard = cx.update(|_, cx| cx.subscribe(&old.form, move |_, event: &FormAction, _| {
            if let FormAction::Record { key, edit: RecordEdit::Remove(row) } = event
                && key == &action && row.as_ref() == "b"
            {
                log.set(log.get() + 1);
            }
        }));
        let position = position(cx, Role::Button, "Remove 2 · B");
        cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| {
            window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left, position, modifiers: Modifiers::default(), click_count: 1,
            }), cx);
            assert_eq!(seen.get(), 0);
            view.update(cx, |view, cx| view.turn(pages::CHANGED, None, window, cx));
        });
        assert_eq!(seen.get(), 1);
        old.replay_all(cx);
        assert!(count(cx, "Everything is at its default") > 0);
        assert_eq!(count(cx, "Add Items"), 0);
        turn(&view, cx, pages::PLUGINS, Some(other));
        old.replay_all(cx);
        turn(&view, cx, pages::PLUGINS, Some(id));
        old.replay_all(cx);
        edit(&view, cx, id, "A");
        old.replay_all(cx);
        view.read_with(cx, |view, _| {
            assert_eq!(view.changes, before);
            assert_eq!(view.plugin_entry(id).unwrap().values.drafts["items"], items("A"));
        });
        turn(&view, cx, pages::CHANGED, None);
        let draft = Table::capture(&view, cx, id);
        turn(&view, cx, pages::OVERVIEW, None);
        turn(&view, cx, pages::CHANGED, None);
        draft.replay_all(cx);
        assert_eq!(count(cx, "Reset Items"), 1);
        press(cx, Role::Button, "Reset Items");
        assert_eq!(count(cx, "Add Items"), 0);
        assert_eq!(view.read_with(cx, |view, _| view.changes), before);
        example.saved(id, None, None).await;
    }
    cx.update(|window, _| window.remove_window());
    example.kernel.close().await;
    assert!(example.changes.try_recv().is_err());
}

#[gpui::test]
async fn hidden_details_and_system_only_changes_have_no_editable_table(cx: &mut TestAppContext) {
    let mut example = Example::new(cx);
    example.add(RUST, &sortable());
    example.start(RUST);
    let (view, cx) = example.open(RUST, cx);
    settle(&view, cx).await;
    turn(&view, cx, pages::SHORTCUTS, None);
    press(cx, Role::Switch, "Page arrows beside the panel");
    settle(&view, cx).await;
    turn(&view, cx, pages::PLUGINS, Some(RUST));
    let before = view.read_with(cx, |view, _| view.changes);
    let detail = Table::capture(&view, cx, RUST);
    cx.simulate_resize(size(px(760.0), px(1000.0)));
    cx.update(|window, cx| view.update(cx, |view, cx| view.back_to_list(window, cx)));
    detail.replay_all(cx);
    detail.type_name(cx, "late");
    assert_eq!(count(cx, "Add Items"), 0);
    turn(&view, cx, pages::PLUGINS, Some(RUST));
    detail.replay_all(cx);
    let again = Table::capture(&view, cx, RUST);
    cx.update(|_, cx| view.update(cx, |view, cx| {
        view.query = "items".into();
        view.look_up(cx);
        cx.notify();
    }));
    again.replay_all(cx);
    again.type_name(cx, "late");
    assert_eq!(count(cx, "Add Items"), 0);
    cx.update(|window, cx| view.update(cx, |view, cx| view.clear_search(window, cx)));
    again.replay_all(cx);
    assert_eq!(count(cx, "Add Items"), 1);
    let current = Table::capture(&view, cx, RUST);
    turn(&view, cx, pages::CHANGED, None);
    current.replay_all(cx);
    let absent = Table { form: view.read_with(cx, |view, _| view.form.clone()), ..current };
    absent.replay_all(cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.changes, before);
        assert!(view.forms.typing.is_empty());
        let sections = view.changed_sections();
        assert_eq!(sections.iter().map(|s| s.fields.len()).sum::<usize>(), 1);
        assert!(sections.iter().flat_map(|s| &s.fields).all(|field| !view.plugin_key(&field.key)));
    });
    example.saved(RUST, None, None).await;
    cx.update(|window, _| window.remove_window());
    example.kernel.close().await;
    assert!(example.changes.try_recv().is_err());
}

#[gpui::test]
async fn active_buttons_and_accepted_input_save_once_even_when_the_last_reset_closes_the_window(cx: &mut TestAppContext) {
    let mut example = Example::new(cx);
    for id in [RUST, NODE] {
        example.add(id, &sortable());
        example.start(id);
        let (view, cx) = example.open(id, cx);
        settle(&view, cx).await;
        let before = view.read_with(cx, |view, _| view.changes);
        let detail = Table::capture(&view, cx, id);
        for (label, expected) in [
            ("Add Items", &["A", "B", "C"][..]),
            ("Move up 2 · B", &["B", "A", "C"]),
            ("Remove 2 · A", &["B", "C"]),
        ] {
            press(cx, Role::Button, label);
            settle(&view, cx).await;
            notified(&mut example, id, expected).await;
        }
        let release = pause(&view, cx);
        detail.type_name(cx, "X");
        view.read_with(cx, |view, _| assert_eq!(view.forms.typing.len(), 1));
        turn(&view, cx, pages::CHANGED, None);
        detail.replay_all(cx);
        let changed = Table::capture(&view, cx, id);
        view.read_with(cx, |view, cx| {
            assert_eq!(view.changes, before + 4);
            assert_eq!(view.form.read(cx).value(&changed.cell), Some(Value::Text("X".into())));
        });
        release.send(()).unwrap();
        settle(&view, cx).await;
        notified(&mut example, id, &["X", "C"]).await;
        let release = pause(&view, cx);
        press(cx, Role::Button, "Reset Items");
        assert_eq!(count(cx, "Add Items"), 0);
        changed.replay_all(cx);
        let drain = cx.update(|window, cx| view.update(cx, |view, _| {
            assert_eq!(view.changes, before + 5);
            assert!(view.changed_sections().is_empty());
            let drain = view.rest();
            window.remove_window();
            drain
        }));
        example.runtime.spawn(drain).await.unwrap();
        release.send(()).unwrap();
        example.saved(id, None, None).await;
        example.notice(id, true, "B");
    }
    example.kernel.close().await;
    assert!(example.changes.try_recv().is_err());
}

#[gpui::test]
async fn the_other_window_wins_against_a_queued_delete_but_never_gets_its_reply(cx: &mut TestAppContext) {
    let mut example = Example::new(cx);
    example.add(NODE, FIELDS);
    example.start(NODE);
    let mut second = cx.clone();
    let (one, cx) = example.open(NODE, cx);
    settle(&one, cx).await;
    let (two, other) = example.open(NODE, &mut second);
    settle(&two, other).await;
    let old = Table::capture(&one, cx, NODE);
    let first = one.read_with(cx, |view, _| view.changes);
    let second = two.read_with(other, |view, _| view.changes);
    let release = pause(&one, cx);
    old.send(cx, RecordEdit::Remove("a".into()));
    turn(&one, cx, pages::CHANGED, None);
    old.replay_all(cx);
    other.update(|window, cx| two.update(cx, |view, cx| {
        let event = FormAction::Record { key: old.key.clone(), edit: RecordEdit::Remove("a".into()) };
        view.plugin_form(&old.form, &event, window, cx);
        assert_eq!(view.changes, second);
    }));
    edit(&two, other, NODE, "winner");
    settle(&two, other).await;
    example.notice(NODE, true, "winner");
    release.send(()).unwrap();
    settle(&one, cx).await;
    settle(&one, cx).await;
    one.read_with(cx, |view, _| {
        assert_eq!(view.changes, first + 1);
        assert_eq!(view.review[old.key.as_ref()], Some(json!([{"id":"b","name":"B"}])));
        assert_eq!(view.plugin_entry(NODE).unwrap().values["items"], items("winner"));
    });
    two.read_with(other, |view, _| {
        assert_eq!(view.changes, second + 1);
        assert!(view.review.is_empty());
        assert_eq!(view.plugin_entry(NODE).unwrap().values["items"], items("winner"));
    });
    example.saved(NODE, None, Some("winner")).await;
    other.update(|window, _| window.remove_window());
    cx.update(|window, _| window.remove_window());
    example.kernel.close().await;
    assert!(example.changes.try_recv().is_err());
}

#[gpui::test]
async fn revisiting_a_detail_keeps_dynamic_choices_live_but_retires_the_old_table(cx: &mut TestAppContext) {
    let mut example = Example::new(cx);
    let fields = sortable().replace("settings = [", r#"settings = [
  { key = "layout", kind = "select", default = "wide", options_from = "layouts", title = { zh = "布局", en = "Layout" } },"#);
    example.add(NODE, &fields);
    example.start(NODE);
    let (view, cx) = example.open(NODE, cx);
    let calls = Rc::new(Cell::new(0));
    let log = calls.clone();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.connect_plugin_options(move |plugin, query| {
            assert_eq!(plugin, NODE);
            log.set(log.get() + 1);
            Box::pin(async move {
                Ok(fuyu_api::SettingsOptions { key: query.key, items: vec![json!("wide"), json!("small")] })
            })
        }, window, cx);
    }));
    settle(&view, cx).await;
    let before = view.read_with(cx, |view, _| view.changes);
    let old = Table::capture(&view, cx, NODE);
    let initial = calls.get();
    assert!(initial > 0);
    turn(&view, cx, pages::CHANGED, None);
    turn(&view, cx, pages::PLUGINS, Some(NODE));
    assert!(calls.get() > initial);
    old.replay_all(cx);
    old.type_name(cx, "late");
    view.read_with(cx, |view, _| {
        assert_eq!(view.changes, before);
        assert!(view.forms.typing.is_empty());
    });
    press(cx, Role::Button, "Remove 2 · B");
    settle(&view, cx).await;
    notified(&mut example, NODE, &["A"]).await;
    assert_eq!(view.read_with(cx, |view, _| view.changes), before + 1);
    cx.update(|window, _| window.remove_window());
    example.kernel.close().await;
    assert!(example.changes.try_recv().is_err());
}

#[gpui::test]
async fn pending_conditions_and_reinstall_block_new_actions_but_queued_work_keeps_its_snapshot(cx: &mut TestAppContext) {
    let example = Example::new(cx);
    let fields = sortable().replace("id_key =", "disabled_if = { key = \"sound\", is = false }, id_key =");
    for id in [RUST, NODE] {
        example.add(id, &fields);
        let (view, cx) = example.open(id, cx);
        settle(&view, cx).await;
        let before = view.read_with(cx, |view, _| view.changes);
        let old = Table::capture(&view, cx, id);
        let release = pause(&view, cx);
        press(cx, Role::Switch, "Sound");
        old.replay_all(cx);
        old.type_name(cx, "late");
        assert_eq!(view.read_with(cx, |view, _| view.changes), before + 1);
        release.send(()).unwrap();
        settle(&view, cx).await;
        example.saved(id, Some(false), None).await;
        press(cx, Role::Button, "Reset Sound");
        settle(&view, cx).await;
        old.replay_all(cx);
        old.type_name(cx, "late");
        assert_eq!(view.read_with(cx, |view, _| view.changes), before + 2);
        turn(&view, cx, pages::OVERVIEW, None);
        turn(&view, cx, pages::PLUGINS, Some(id));
        let original = Table::capture(&view, cx, id);
        let release = pause(&view, cx);
        original.send(cx, RecordEdit::Remove("a".into()));
        example.add(id, &fields);
        original.send(cx, RecordEdit::Remove("b".into()));
        original.type_name(cx, "late");
        view.read_with(cx, |view, _| {
            assert!(view.forms.typing.is_empty());
            assert_eq!(view.changes, before + 3);
        });
        release.send(()).unwrap();
        settle(&view, cx).await;
        settle(&view, cx).await;
        original.replay_all(cx);
        view.read_with(cx, |view, _| {
            assert_eq!(view.changes, before + 3);
            assert_eq!(view.review[original.key.as_ref()], Some(json!([{"id":"b","name":"B"}])));
        });
        example.saved(id, None, None).await;
        cx.update(|window, _| window.remove_window());
    }
    example.kernel.close().await;
    assert!(example.changes.is_empty());
}
