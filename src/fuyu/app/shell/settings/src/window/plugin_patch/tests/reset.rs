use app_kit::form::{Form, FormReset, FormSpec};
use gpui::{AppContext, Entity, Role, VisualTestContext, px, size};

use super::{lists::press_first, *};

mod tables;

fn show<'a>(example: &Example, cx: &'a mut TestAppContext) -> (Entity<SettingsWindow>, &'a mut VisualTestContext) {
    let kernel = example.kernel.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = SettingsWindow::new(Arc::new(Told::default()), Target::Plugin(ID.into()), window, cx);
        view.connect_plugin_pages(kernel, |_, _, _, _, _, _| None, window, cx);
        view
    });
    cx.simulate_resize(size(px(1100.0), px(1800.0)));
    cx.simulate_accessibility_activation();
    (view, cx)
}

async fn settle(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| view.update(cx, |view, _| std::mem::replace(&mut view.queue, Task::ready(())))).await;
    cx.run_until_parked();
}

fn button(cx: &mut VisualTestContext, name: &str) -> bool {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| window.last_a11y_tree_update().unwrap().nodes.iter()
        .any(|(_, node)| node.role() == Role::Button && node.label() == Some(name)))
}

fn reset(name: &str) -> FormReset {
    FormReset { key: spec::key(ID, name) }
}

#[gpui::test]
async fn choosing_the_default_keeps_an_override_until_the_reset_button_is_pressed(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    cx.update(|cx| install(Theme::new(&Spec { lang: Lang::Zh, ..Spec::default() }), cx));
    for kind in ["rust", "node"] {
        let example = runtime.spawn(Example::new(kind)).await.unwrap();
        let (view, cx) = show(&example, cx);
        settle(&view, cx).await;
        let before = view.read_with(cx, |view, _| view.changes);
        assert!(!button(cx, "恢复默认 声音"));
        for (at, on) in [(1, false), (2, true)] {
            press_first(cx, Role::Switch, "声音");
            settle(&view, cx).await;
            let saved = example.snapshot().await;
            assert!(saved.is_set("sound"));
            assert_eq!(saved.values()["sound"], on);
            assert!(button(cx, "恢复默认 声音"));
            assert_eq!(view.read_with(cx, |view, _| view.changes), before + at);
        }
        cx.update(|window, cx| view.update(cx, |view, cx| {
            view.turn(pages::OVERVIEW, None, window, cx);
            view.reset_plugin(&view.form.clone(), &reset("sound"), window, cx);
            view.turn(pages::PLUGINS, Some(ID.into()), window, cx);
            view.reload(window, cx);
        }));
        settle(&view, cx).await;
        cx.update(|_, cx| Theme::new(&Spec { lang: Lang::En, ..Spec::default() }).install(cx));
        assert!(button(cx, "Reset Sound"));
        press_first(cx, Role::Button, "Reset Sound");
        settle(&view, cx).await;
        assert!(!button(cx, "Reset Sound"));
        let saved = example.snapshot().await;
        assert!(!saved.is_set("sound"));
        assert_eq!(saved.values()["sound"], true);
        cx.update(|window, cx| view.update(cx, |view, cx| {
            view.reset_plugin(&view.form.clone(), &reset("sound"), window, cx);
            assert_eq!(view.changes, before + 3);
        }));
        press_first(cx, Role::Switch, "Sound");
        settle(&view, cx).await;
        cx.update(|window, cx| view.update(cx, |view, cx| view.turn(pages::CHANGED, None, window, cx)));
        press_first(cx, Role::Button, "Reset Sound");
        settle(&view, cx).await;
        assert_eq!(view.read_with(cx, |view, _| view.changes), before + 5);
        assert!(!example.snapshot().await.is_set("sound"));
        assert!(!button(cx, "Reset Sound"));
        cx.update(|window, cx| {
            Theme::new(&Spec { lang: Lang::Zh, ..Spec::default() }).install(cx);
            window.remove_window();
        });
        example.kernel.close().await;
    }
}

#[gpui::test]
async fn reset_retires_only_its_draft_and_close_drains_the_original_queue(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let example = runtime.spawn(Example::new("node")).await.unwrap();
    example.kernel.set(ID, "title", Some(json!("old"))).unwrap();
    let (view, cx) = show(&example, cx);
    settle(&view, cx).await;
    let (drain, queue) = cx.update(|window, cx| view.update(cx, |view, cx| {
        let form = view.form.clone();
        let before = view.changes;
        let title = reset("title");
        let text = Value::Text("discard me".into());
        let limit = spec::key(ID, "limit");
        view.note_typed(&form, &FormTyped { key: title.key.clone(), value: Some(text.clone()) }, window, cx);
        view.note_typed(&form, &FormTyped { key: limit.clone(), value: Some(Value::Number(3.0)) }, window, cx);
        view.change(&spec::key(ID, "sound"), &Value::Flag(false), window, cx);
        view.reset_plugin(&form, &title, window, cx);
        view.reset_plugin(&form, &title, window, cx);
        view.hear(&form, &FormEvent::Change { key: title.key.clone(), value: text }, window, cx);
        assert!(!view.half_typed.contains_key(&title.key));
        assert!(view.half_typed.contains_key(&limit));
        assert_eq!(view.changes, before + 2);
        view.reset_plugin(&form, &reset("sound"), window, cx);
        assert_eq!(view.changes, before + 3);
        let drain = view.rest();
        window.remove_window();
        (drain, std::mem::replace(&mut view.queue, Task::ready(())))
    }));
    runtime.spawn(drain).await.unwrap();
    queue.await;
    let saved = example.snapshot().await;
    assert!(!saved.is_set("title") && !saved.is_set("sound"));
    assert_eq!(saved.values()["title"], "old");
    assert_eq!(saved.values()["limit"], 3);
    example.kernel.close().await;
}

#[gpui::test]
async fn a_reset_conflict_reads_back_the_winner_without_replaying_the_clear(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let example = runtime.spawn(Example::new("rust")).await.unwrap();
    example.kernel.set(ID, "title", Some(json!("before"))).unwrap();
    let (view, cx) = show(&example, cx);
    settle(&view, cx).await;
    let title = reset("title");
    let before = view.read_with(cx, |view, _| view.changes);
    let (mut other, _) = example.open().await;
    let winner = other.owners.get_mut(ID).unwrap().queue(change("title", json!("winner")));
    assert!(winner.save(Some(example.kernel.clone())).await.saved());
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let other = cx.new(|cx| Form::new(FormSpec::default(), cx));
        view.reset_plugin(&other, &title, window, cx);
        let form = view.form.clone();
        for name in ["items", "rows", "block title", "options title", "missing"] {
            view.reset_plugin(&form, &reset(name), window, cx);
        }
        assert_eq!(view.changes, before);
        view.reset_plugin(&form, &title, window, cx);
    }));
    settle(&view, cx).await;
    settle(&view, cx).await;
    view.read_with(cx, |view, cx| {
        assert_eq!(view.changes, before + 1);
        assert!(view.problem.is_some());
        assert_eq!(view.review.get(title.key.as_ref()), Some(&None));
        assert_eq!(view.form.read(cx).value(&title.key), Some(Value::Text("winner".into())));
    });
    let saved = example.snapshot().await;
    assert!(saved.is_set("title"));
    assert_eq!(saved.values()["title"], "winner");
    runtime.block_on(example.install("rust"));
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.reset_plugin(&view.form.clone(), &title, window, cx);
        assert_eq!(view.changes, before + 1);
        assert!(view.problem.is_some());
    }));
    settle(&view, cx).await;
    assert_eq!(example.snapshot().await.values()["title"], "winner");
    example.kernel.close().await;
}

#[gpui::test]
async fn dependent_choices_wait_for_the_clear_and_use_the_confirmed_default(cx: &mut TestAppContext) {
    use std::{cell::RefCell, rc::Rc};

    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    cx.update(|cx| install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
    let example = runtime.spawn(Example::new("node")).await.unwrap();
    let fields = FIELDS.replace("options_from = \"modes\"", "options_from = \"modes\", depends_on = [\"title\"]");
    runtime.block_on(example.install_fields("node", &fields));
    example.kernel.set(ID, "title", Some(json!("custom"))).unwrap();
    example.kernel.set(ID, "modes", Some(json!(["A", "B"]))).unwrap();
    let (view, cx) = show(&example, cx);
    settle(&view, cx).await;
    let asked = Rc::new(RefCell::new(Vec::new()));
    let calls = asked.clone();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.facts.entries[0].values.running = true;
        view.plugin_views.options.connect(None, move |plugin, query| {
            assert_eq!(plugin, ID);
            calls.borrow_mut().push(query.values["title"].clone());
            Box::pin(async move {
                Ok(SettingsOptions { key: query.key, items: vec![json!("A"), json!("B")] })
            })
        }, cx);
        view.rebuild(window, cx);
    }));
    assert!(button(cx, "Reset Modes"));
    assert_eq!(*asked.borrow(), [json!("custom")]);
    press_first(cx, Role::TextInput, "Title");
    cx.simulate_input("draft");
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.half_typed.contains_key(&spec::key(ID, "title"))));
    let (release, wait) = futures::channel::oneshot::channel();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.queue = cx.spawn_in(window, async move |_, _| wait.await.unwrap());
    }));
    press_first(cx, Role::Button, "Reset Title");
    assert!(!view.read_with(cx, |view, _| view.half_typed.contains_key(&spec::key(ID, "title"))));
    assert_eq!(*asked.borrow(), [json!("custom")]);
    assert!(!button(cx, "Reset Modes"));
    assert!(example.snapshot().await.is_set("title"));
    release.send(()).unwrap();
    settle(&view, cx).await;
    assert!(button(cx, "Reset Modes"));
    assert_eq!(*asked.borrow(), [json!("custom"), json!("old")]);
    press_first(cx, Role::Button, "Reset Modes");
    settle(&view, cx).await;
    let saved = example.snapshot().await;
    assert!(!saved.is_set("title") && !saved.is_set("modes"));
    assert_eq!(saved.values()["modes"], json!(["A", "B"]));
    assert_eq!(asked.borrow().len(), 2);
    example.kernel.close().await;
}

#[tokio::test]
async fn an_update_changes_only_inherited_values_and_rejects_an_old_clear() {
    for kind in ["rust", "node"] {
        let example = Example::new(kind).await;
        example.kernel.set(ID, "title", Some(json!("custom"))).unwrap();
        example.kernel.set(ID, "sound", Some(json!(true))).unwrap();
        let (mut forms, mut shown) = example.open().await;
        let owner = forms.owners.get_mut(ID).unwrap();
        let clear = |shown: &mut Entry, name: &str| {
            let mut edits = Edits::new();
            assert!(apply(shown, &Input::Reset(spec::key(ID, name)), &mut edits).is_ok());
            assert_eq!(edits, [(name.to_owned(), None)].into());
            edits
        };
        let first = owner.queue(clear(&mut shown, "title"));
        assert!(first.save(Some(example.kernel.clone())).await.saved());
        let late = owner.queue(clear(&mut shown, "sound"));
        example.install(kind).await;
        assert!(!late.save(Some(example.kernel.clone())).await.saved());
        let changed = FIELDS.replace("1.0.0", "1.1.0").replace("\"old\"", "\"new\"")
            .replace("key = \"sound\", kind = \"toggle\", default = true", "key = \"sound\", kind = \"toggle\", default = false");
        example.install_fields(kind, &changed).await;
        let saved = example.snapshot().await;
        assert!(!saved.is_set("title"));
        assert_eq!(saved.values()["title"], "new");
        assert!(saved.is_set("sound"));
        assert_eq!(saved.values()["sound"], true);
        example.kernel.close().await;
    }
}
