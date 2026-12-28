use std::time::Duration;

use app_kernel::{News, Running};
use app_kit::form::FormAction;
use futures::channel::oneshot;
use fuyu_api::{Inbound, Outbound, Ready, raw, read_batch};
use tokio::{sync::mpsc, time::timeout};

use super::*;

struct Watch(mpsc::UnboundedSender<Json>);
struct Listener(mpsc::UnboundedSender<Json>, Arc<dyn Hears>);

impl Runner for Watch {
    fn available(&self, runtime: PluginRuntime) -> bool { app_kernel::supports_runtime(runtime) }

    fn launch(&self, _: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        let listener = Listener(self.0.clone(), hears);
        Box::pin(async move { Ok(Arc::new(listener) as Arc<dyn Running>) })
    }
}

impl Running for Listener {
    fn stop(&self) {}

    fn turn(&self, _: u32, batch: Vec<u8>) {
        let mut replies = Vec::new();
        for message in read_batch(&batch) {
            match message.unwrap() {
                Inbound::Start(start) => replies.push(Outbound::Done { id: start.id, body: raw(&Ready::default()).unwrap() }),
                Inbound::Stop { id } => replies.push(Outbound::Done { id, body: raw(&()).unwrap() }),
                Inbound::Settings { values } => self.0.send(values["items"].clone()).unwrap(),
                _ => {}
            }
        }
        self.1.answer(serde_json::to_vec(&replies).unwrap(), true);
    }
}

async fn running(kind: &str) -> (Example, mpsc::UnboundedReceiver<Json>) {
    let (send, changes) = mpsc::unbounded_channel();
    let (ready, mut started) = mpsc::unbounded_channel();
    let example = Example::with_runner(kind, Arc::new(Watch(send)), Arc::new(move |news| {
        if matches!(news, News::Status { status: Status::Running, .. }) { let _ = ready.send(()); }
    })).await;
    example.kernel.set(ID, "rows", Some(json!([]))).unwrap();
    example.kernel.turn_on(ID).await.unwrap();
    timeout(Duration::from_secs(5), started.recv()).await.unwrap().unwrap();
    (example, changes)
}

fn pause(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext) -> oneshot::Sender<()> {
    let (release, wait) = oneshot::channel();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let before = std::mem::replace(&mut view.queue, Task::ready(()));
        view.queue = cx.spawn_in(window, async move |_, _| {
            before.await;
            wait.await.unwrap();
        });
    }));
    release
}

fn reset_table(name: &str) -> FormAction {
    FormAction::Record { key: spec::key(ID, name), edit: RecordEdit::Reset }
}

#[gpui::test]
async fn the_table_button_clears_an_equal_override_once_in_both_languages(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    for kind in ["rust", "node"] {
        cx.update(|cx| Theme::new(&Spec { lang: Lang::Zh, ..Spec::default() }).install(cx));
        let (example, mut changes) = runtime.spawn(running(kind)).await.unwrap();
        let original = example.snapshot().await.values()["items"].clone();
        let mut off = original.clone();
        off[0]["on"] = json!(false);
        let (view, cx) = show(&example, cx);
        settle(&view, cx).await;
        let before = view.read_with(cx, |view, _| view.changes);
        assert!(!button(cx, "恢复默认 项目"));
        assert!(button(cx, "恢复默认 行"));
        let release = pause(&view, cx);
        for expected in [&off, &original] {
            press_first(cx, Role::Switch, "启用");
            assert!(button(cx, "恢复默认 项目"));
            view.read_with(cx, |view, _| {
                assert_eq!(&view.editable_plugin_field(&spec::key(ID, "items")).unwrap().1, expected);
                assert!(view.facts.entries[0].values.drafts.is_empty());
            });
        }
        assert!(!example.snapshot().await.is_set("items"));
        release.send(()).unwrap();
        settle(&view, cx).await;
        let saved = example.snapshot().await;
        assert!(saved.is_set("items"));
        assert_eq!(saved.values()["items"], original);
        assert!(button(cx, "恢复默认 项目"));
        cx.update(|window, cx| view.update(cx, |view, cx| view.reload(window, cx)));
        settle(&view, cx).await;
        cx.update(|_, cx| Theme::new(&Spec { lang: Lang::En, ..Spec::default() }).install(cx));
        assert!(button(cx, "Reset Items"));
        assert_eq!(view.read_with(cx, |view, _| view.changes), before + 2);
        let release = pause(&view, cx);
        press_first(cx, Role::Button, "Reset Items");
        assert!(!button(cx, "Reset Items"));
        assert!(example.snapshot().await.is_set("items"));
        cx.update(|window, cx| view.update(cx, |view, cx| {
            view.plugin_form(&view.form.clone(), &reset_table("items"), window, cx);
            assert_eq!(view.changes, before + 3);
        }));
        release.send(()).unwrap();
        settle(&view, cx).await;
        assert!(!button(cx, "Reset Items"));
        assert!(button(cx, "Reset Rows"));
        let drain = cx.update(|window, cx| view.update(cx, |view, cx| {
            view.plugin_form(&view.form.clone(), &reset_table("items"), window, cx);
            assert_eq!(view.changes, before + 3);
            let drain = view.rest();
            window.remove_window();
            drain
        }));
        runtime.spawn(drain).await.unwrap();
        let saved = example.snapshot().await;
        assert!(!saved.is_set("items") && saved.is_set("rows"));
        assert_eq!(saved.values()["items"], original);
        for expected in [&off, &original, &original] {
            let notice = runtime.block_on(async { timeout(Duration::from_secs(5), changes.recv()).await.unwrap().unwrap() });
            assert_eq!(&notice, expected);
        }
        example.kernel.close().await;
        assert!(changes.try_recv().is_err());
    }
}

fn duplicate(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let form = view.form.clone();
        let cell = format!("record {ID} items 1:a short");
        let (key, edit) = form.read(cx).cell_edit(&cell, &Value::Text("B".into())).unwrap();
        view.plugin_form(&form, &FormAction::Record { key, edit }, window, cx);
        assert_eq!(view.facts.entries[0].values.drafts["items"][0]["short"], "B");
    }));
}

#[gpui::test]
async fn resetting_a_duplicate_draft_does_not_queue_a_clear_behind_another_write(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let example = runtime.spawn(Example::new("node")).await.unwrap();
    let (view, cx) = show(&example, cx);
    settle(&view, cx).await;
    let before = view.read_with(cx, |view, _| view.changes);
    let release = pause(&view, cx);
    press_first(cx, Role::Switch, "声音");
    duplicate(&view, cx);
    assert!(button(cx, "恢复默认 项目"));
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let typed = FormTyped { key: format!("record {ID} items 1:b short").into(), value: Some(Value::Text("C".into())) };
        view.note_typed(&view.form.clone(), &typed, window, cx);
        assert_eq!(view.forms.typing.len(), 1);
    }));
    press_first(cx, Role::Button, "恢复默认 项目");
    assert!(!button(cx, "恢复默认 项目"));
    view.read_with(cx, |view, _| {
        assert!(view.facts.entries[0].values.drafts.is_empty());
        assert!(view.forms.typing.is_empty());
        assert_eq!(view.changes, before + 1);
    });
    press_first(cx, Role::Switch, "启用");
    press_first(cx, Role::Switch, "启用");
    press_first(cx, Role::Button, "恢复默认 项目");
    assert!(!button(cx, "恢复默认 项目"));
    duplicate(&view, cx);
    press_first(cx, Role::Button, "恢复默认 项目");
    assert!(!button(cx, "恢复默认 项目"));
    release.send(()).unwrap();
    settle(&view, cx).await;
    duplicate(&view, cx);
    cx.update(|_, cx| Theme::new(&Spec { lang: Lang::En, ..Spec::default() }).install(cx));
    assert!(button(cx, "Reset Items"));
    let drain = cx.update(|window, cx| view.update(cx, |view, _| {
        assert_eq!(view.changes, before + 4);
        assert_eq!(view.facts.entries[0].values.drafts["items"][0]["short"], "B");
        let drain = view.rest();
        window.remove_window();
        drain
    }));
    runtime.spawn(drain).await.unwrap();
    let saved = example.snapshot().await;
    assert!(!saved.is_set("items"));
    assert_eq!(saved.values()["sound"], false);
    example.kernel.close().await;
}

#[gpui::test]
async fn disabled_missing_default_and_obsolete_buttons_cannot_clear_tables(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let example = runtime.spawn(Example::new("rust")).await.unwrap();
    let no_default = FIELDS.replace("kind = \"list\", default = [], id_key", "kind = \"list\", id_key");
    runtime.block_on(example.install_fields("rust", &no_default));
    let other_id = "@demo/other";
    runtime.block_on(example.install_fields("rust", &FIELDS.replace(ID, other_id)));
    let original = example.snapshot().await.values()["items"].clone();
    example.kernel.set(other_id, "items", Some(original.clone())).unwrap();
    example.kernel.set(ID, "items", Some(original)).unwrap();
    example.kernel.set(ID, "rows", Some(json!([{"id":"c","name":"C"}]))).unwrap();
    let (view, cx) = show(&example, cx);
    settle(&view, cx).await;
    let before = view.read_with(cx, |view, _| view.changes);
    assert!(button(cx, "恢复默认 项目"));
    assert!(!button(cx, "恢复默认 行"));
    let release = pause(&view, cx);
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let other = cx.new(|cx| Form::new(FormSpec::default(), cx));
        view.plugin_form(&other, &reset_table("items"), window, cx);
        let form = view.form.clone();
        let foreign = FormAction::Record { key: spec::key(other_id, "items"), edit: RecordEdit::Reset };
        view.plugin_form(&form, &foreign, window, cx);
        view.plugin_form(&form, &reset_table("rows"), window, cx);
        view.reset_plugin(&form, &reset("items"), window, cx);
        view.turn(pages::CHANGED, None, window, cx);
        view.plugin_form(&form, &reset_table("items"), window, cx);
        view.turn(pages::PLUGINS, Some(ID.into()), window, cx);
        assert_eq!(view.changes, before);
        view.change(&spec::key(ID, "limit"), &Value::Number(2.0), window, cx);
    }));
    assert!(!button(cx, "恢复默认 项目"));
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.plugin_form(&view.form.clone(), &reset_table("items"), window, cx);
        assert_eq!(view.changes, before + 1);
    }));
    release.send(()).unwrap();
    settle(&view, cx).await;
    let saved = example.snapshot().await;
    assert!(saved.is_set("items") && saved.is_set("rows"));
    assert_eq!(saved.values()["limit"], 2);
    assert!(example.kernel.settings_snapshot(other_id).await.unwrap().is_set("items"));
    cx.update(|window, _| window.remove_window());
    example.kernel.close().await;
}

#[gpui::test]
async fn refused_clears_read_back_the_winner_and_never_retry_on_a_replacement(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    for kind in ["rust", "node"] {
        let example = runtime.spawn(Example::new(kind)).await.unwrap();
        let original = example.snapshot().await.values()["items"].clone();
        example.kernel.set(ID, "items", Some(original.clone())).unwrap();
        let (view, cx) = show(&example, cx);
        settle(&view, cx).await;
        let before = view.read_with(cx, |view, _| view.changes);
        let busy = example.kernel.prepare_backup().await.unwrap().unwrap();
        press_first(cx, Role::Button, "恢复默认 项目");
        settle(&view, cx).await;
        drop(busy);
        settle(&view, cx).await;
        assert!(button(cx, "恢复默认 项目"));
        assert!(example.snapshot().await.is_set("items"));
        let mut winner = original.clone();
        winner[0]["mark"] = json!("winner");
        example.kernel.set(ID, "items", Some(winner.clone())).unwrap();
        press_first(cx, Role::Button, "恢复默认 项目");
        settle(&view, cx).await;
        settle(&view, cx).await;
        view.read_with(cx, |view, _| {
            assert_eq!(view.changes, before + 2);
            assert!(view.problem.is_some());
            assert_eq!(view.facts.entries[0].values["items"], winner);
        });
        assert!(button(cx, "恢复默认 项目"));
        runtime.block_on(example.install(kind));
        cx.update(|window, cx| view.update(cx, |view, cx| {
            view.plugin_form(&view.form.clone(), &reset_table("items"), window, cx);
            assert_eq!(view.changes, before + 2);
        }));
        settle(&view, cx).await;
        let release = pause(&view, cx);
        press_first(cx, Role::Button, "恢复默认 项目");
        runtime.block_on(example.install(kind));
        release.send(()).unwrap();
        settle(&view, cx).await;
        settle(&view, cx).await;
        assert!(button(cx, "恢复默认 项目"));
        let drain = cx.update(|window, cx| view.update(cx, |view, _| {
            assert_eq!(view.changes, before + 3);
            let drain = view.rest();
            window.remove_window();
            drain
        }));
        runtime.spawn(drain).await.unwrap();
        let saved = example.snapshot().await;
        assert!(saved.is_set("items"));
        assert_eq!(saved.values()["items"], winner);
        example.kernel.close().await;
    }
}

#[gpui::test]
async fn only_the_reset_table_follows_an_upgrade_and_a_late_reply_cannot_undo_it(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let upgrade = FIELDS.replace("1.0.0", "1.1.0").replace("mark = \"kept\"", "mark = \"new\"")
        .replace("default = [], id_key", "default = [{ id = \"c\", name = \"C\" }], id_key");
    for kind in ["rust", "node"] {
        let example = runtime.spawn(Example::new(kind)).await.unwrap();
        let original = example.snapshot().await.values()["items"].clone();
        example.kernel.set(ID, "rows", Some(json!([]))).unwrap();
        let (view, cx) = show(&example, cx);
        settle(&view, cx).await;
        let before = view.read_with(cx, |view, _| view.changes);
        press_first(cx, Role::Button, "恢复默认 行");
        settle(&view, cx).await;
        let late = view.read_with(cx, |view, _| {
            let owner = &view.forms.owners[ID];
            Reply { opened: owner.opened.clone(), receipt: owner.tail.clone() }
        });
        for _ in 0..2 {
            press_first(cx, Role::Switch, "启用");
            settle(&view, cx).await;
        }
        let saved = example.snapshot().await;
        assert!(saved.is_set("items") && !saved.is_set("rows"));
        assert_eq!(saved.values()["items"], original);
        runtime.block_on(example.install_fields(kind, &upgrade));
        cx.update(|window, cx| view.update(cx, |view, cx| view.reload(window, cx)));
        settle(&view, cx).await;
        cx.update(|window, cx| view.update(cx, |view, cx| {
            view.receive_patch(late, window, cx);
            assert_eq!(view.changes, before + 3);
            let entry = &view.facts.entries[0];
            assert!(entry.values.drafts.is_empty());
            let items = entry.settings.iter().find(|field| field.key == "items").unwrap();
            assert_eq!(items.default[0]["mark"], "new");
            assert_eq!(entry.values["items"], original);
            assert_eq!(entry.values["rows"], json!([{"id":"c","name":"C"}]));
        }));
        assert!(button(cx, "恢复默认 项目"));
        assert!(!button(cx, "恢复默认 行"));
        let saved = example.snapshot().await;
        assert!(saved.is_set("items") && !saved.is_set("rows"));
        assert_eq!(saved.values()["items"], original);
        assert_eq!(saved.values()["rows"][0]["name"], "C");
        cx.update(|window, _| window.remove_window());
        example.kernel.close().await;
    }
}
