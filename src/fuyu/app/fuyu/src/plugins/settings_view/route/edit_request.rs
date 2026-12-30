use std::{sync::atomic::Ordering::SeqCst, time::{Duration, Instant}};

use app_kernel::Patience;
use app_kit::{Lang, Spec, Theme, form::{Form, FormAction, FormSpec, Value as Typed}, input::Input, install};
use app_shell_settings::{Entry, plugin_sections, view_mount::{ViewForm, ViewMount}};
use fuyu_api::{Edit, Inbound, Outbound, PluginRuntime::{self, Rust, Node as NodeRuntime}};
use fuyu_view::input;
use gpui::{AnyWindowHandle, SharedString, Subscription, TestAppContext};
use serde_json::json;
use tokio::runtime::{Builder, Runtime};

use super::*;
use crate::{offer::fake, plugins::Teller};

const ID: &str = "@demo/editor";
const DECLARATION: &str = r#"
points = [{kind="settings.page/v2", id="sample", title={zh="标签", en="Label"}}]
settings_blocks = [{id="editor", kind="view", view_id="sample", height=160}]
"#;

struct Editor {
    runtime: Runtime,
    world: fake::World,
    bridge: Rc<Bridge>,
    teller: Teller,
    at: At,
    entry: Entry,
}

impl Editor {
    fn new(kind: PluginRuntime, cx: &mut TestAppContext) -> Self {
        let runtime = Builder::new_current_thread().enable_time().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::new();
            world.fakes.script("editor", || Box::new(|message, out| {
                match message {
                    Inbound::Start(start) => out.done(start.id, json!({"serves": []})),
                    Inbound::Stop { id } => out.done(*id, Value::Null),
                    Inbound::Render { id, .. } => out.done(*id, json!(Node::from(input("label", "标签").value("原文")))),
                    Inbound::Command { id, input: Some(message), .. } => {
                        out.said.push(serde_json::from_value(message.clone()).unwrap());
                        out.done(*id, Value::Null);
                    }
                    _ => {}
                }
                Ok(())
            }));
            let more = format!("runtime = \"{}\"\n{DECLARATION}", kind.as_str());
            let folder = world.package(ID, "1.0.0", "editor", &more);
            if kind == NodeRuntime {
                world.fakes.node.store(true, SeqCst);
                std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
            }
            world.kernel.install(folder, false, Patience::User).await.unwrap();
            world.until(|world| matches!(world.kernel.status(ID), Some(Status::Idle | Status::Running))).await;
            world
        });
        let manifest = world.kernel.plugins().pop().unwrap().manifest.unwrap();
        let entry = Entry::from_manifest(&manifest, world.kernel.settings(ID), true);
        let (bridge, teller) = Bridge::new(false);
        let host = bridge.settings_host(world.kernel.clone());
        cx.update(|cx| {
            install(Theme::new(&Spec::default()), cx);
            ViewHost::provide(cx, move |_| Some(host.clone()));
            bridge.feed_settings(cx);
        });
        teller.ready(world.kernel.clone());
        Self { runtime, world, bridge, teller, at: At::new(ID, Point::Settings, "sample"), entry }
    }

    fn edit(&self, edit: Edit) -> News {
        let message = Outbound::Edit { surface: self.at.surface.clone(), key: "label".into(), edit };
        self.runtime.block_on(self.world.kernel.command(ID, "edit", Some(json!(message)))).unwrap();
        let mut news = fake::lock(&self.world.news);
        let index = news.iter().position(|msg| matches!(msg, News::Edit { .. })).unwrap();
        let edit = news.remove(index);
        assert!(matches!(&edit, News::Edit { origin, .. } if origin.is_current(&self.world.kernel, ID)));
        edit
    }

    fn mounted(&self, window: WindowId, cx: &mut TestAppContext) -> Rc<Block> {
        let start = Instant::now();
        loop {
            self.runtime.block_on(tokio::task::yield_now());
            cx.run_until_parked();
            if let Some(block) = self.bridge.settings_views.at(&self.at).into_iter()
                .find(|block| block.current().is_some_and(|slot| slot.window.window_id() == window)) {
                assert!(cx.update(|cx| block.current().unwrap().showing(block.request.get(), cx)));
                return block;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "设置块没有装入");
        }
    }

    fn redraw(&self) {
        self.teller.news(News::Changed { plugin: self.at.plugin.clone(), surface: self.at.surface.clone(), list: None });
    }

    fn finish(self) {
        self.runtime.block_on(self.world.kernel.close());
    }
}

struct Reader {
    form: Entity<Form>,
    entries: Vec<Entry>,
    typed: HashMap<SharedString, Typed>,
}

impl Reader {
    fn show(&self, views: &mut ViewMount, lang: Lang, window: &mut Window, cx: &mut App) {
        let sections = plugin_sections(&self.entries, lang).into_iter().map(|(_, section)| section).collect();
        let spec = FormSpec { sections, ..FormSpec::default() };
        views.respec(&self.form, spec, &self.entries, lang, window, cx);
    }
}

struct Shown {
    window: AnyWindowHandle,
    form: Entity<Form>,
    reader: Option<Entity<Reader>>,
    views: ViewMount,
    requested: Rc<Cell<Option<Request>>>,
    block: Rc<Block>,
    input: Entity<Input>,
    received: Rc<RefCell<Vec<String>>>,
    _observer: Subscription,
}

impl Shown {
    fn open(editor: &Editor, cx: &mut TestAppContext) -> Self {
        let (form, visual) = cx.add_window_view(|_, cx| Form::new(FormSpec::default(), cx));
        let requested = Rc::new(Cell::new(None));
        let (window, reader, views) = visual.update(|window, cx| {
            let last = requested.clone();
            cx.subscribe(&form, move |_, event: &FormAction, _| {
                if let FormAction::Load { request, .. } = event { last.set(Some(*request)); }
            }).detach();
            let reader = cx.new(|_| Reader { form: form.clone(), entries: vec![editor.entry.clone()], typed: HashMap::new() });
            let views = reader.update(cx, |reader, cx| {
                let mut views = ViewMount::subscribe(&form, window, cx, |reader, _| {
                    Some(ViewForm::new(&reader.form, &reader.entries, &reader.typed))
                });
                reader.show(&mut views, Lang::En, window, cx);
                views
            });
            (window.window_handle(), reader, views)
        });
        let block = editor.mounted(window.window_id(), cx);
        let input = cx.update(|cx| block.page.read(cx).input("label").unwrap());
        let received = Rc::new(RefCell::new(Vec::new()));
        let log = received.clone();
        let observer = cx.update(|cx| {
            let mut before = input.read(cx).text(cx);
            assert_eq!(before, "原文");
            cx.observe(&input, move |input, cx| {
                let text = input.read(cx).text(cx);
                if text != before {
                    log.borrow_mut().push(text.to_string());
                    before = text;
                }
            })
        });
        Self { window, form, reader: Some(reader), views, requested, block, input, received, _observer: observer }
    }

    fn show(&mut self, lang: Lang, cx: &mut TestAppContext) -> Request {
        self.window.update(cx, |_, window, cx| {
            self.reader.as_ref().unwrap().update(cx, |reader, cx| reader.show(&mut self.views, lang, window, cx));
        }).unwrap();
        self.requested.get().unwrap()
    }

    #[track_caller]
    fn expect(&self, cx: &mut TestAppContext, changes: &[&str], final_text: &str) {
        cx.run_until_parked();
        assert_eq!(self.received.borrow().as_slice(), changes);
        assert_eq!(cx.update(|cx| self.input.read(cx).text(cx)), final_text);
    }

    fn close(&mut self, cx: &mut TestAppContext) {
        cx.update(|cx| self.views.close(cx));
        self.window.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
    }
}

#[gpui::test]
fn a_queued_edit_needs_the_forms_draw_even_when_the_slot_missed_load(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let editor = Editor::new(kind, cx);
        let mut shown = Shown::open(&editor, cx);
        let slot = shown.block.current().unwrap();
        let a = slot.request();
        editor.teller.news(editor.edit(Edit::Set("保留".into())));
        shown.expect(cx, &["保留"], "保留");
        let late = [Edit::Clear, Edit::Set("迟到".into()), Edit::Insert("插入".into())].map(|edit| editor.edit(edit));
        drop(shown.reader.take());
        editor.redraw();
        for edit in late {
            editor.teller.news(edit);
            shown.expect(cx, &["保留"], "保留");
        }
        let b = shown.requested.get().unwrap();
        assert_ne!(a, b);
        assert_eq!(slot.request(), a);
        assert!(slot.accepts_edit());
        assert!(editor.bridge.settings_views.unique(&editor.at).unwrap().current().is_some());
        cx.update(|cx| {
            assert!(shown.form.read(cx).current(&slot.key, b));
            assert!(!slot.showing(a, cx));
        });
        shown.close(cx);
        editor.finish();
    }
}

#[gpui::test]
fn subscribed_redraw_blocks_edits_until_mount_then_accepts_consecutive_writes(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let editor = Editor::new(kind, cx);
        let mut shown = Shown::open(&editor, cx);
        let slot = shown.block.current().unwrap();
        let a = slot.request();
        let late = editor.edit(Edit::Clear);
        editor.redraw();
        editor.teller.news(late);
        shown.expect(cx, &[], "原文");
        let b = shown.requested.get().unwrap();
        assert_ne!(a, b);
        assert_eq!(slot.request(), b);
        assert!(shown.block.current().is_none());
        assert!(cx.update(|cx| shown.form.read(cx).current(&slot.key, b)));
        let block = editor.mounted(shown.window.window_id(), cx);
        assert_eq!(block.request.get(), b);
        assert_eq!(cx.update(|cx| block.page.read(cx).input("label").unwrap()), shown.input);
        shown.expect(cx, &[], "原文");
        cx.update(|cx| Theme::new(&Spec { font_scale: 0.9, ..Spec::default() }).install(cx));
        shown.expect(cx, &[], "原文");
        assert_eq!(shown.requested.get(), Some(b));
        editor.teller.news(editor.edit(Edit::Clear));
        editor.teller.news(editor.edit(Edit::Set("新值".into())));
        shown.expect(cx, &["", "新值"], "新值");
        editor.teller.news(editor.edit(Edit::Clear));
        editor.teller.news(editor.edit(Edit::Insert("插入".into())));
        shown.expect(cx, &["", "新值", "", "插入"], "插入");
        shown.close(cx);
        editor.finish();
    }
}

#[gpui::test]
fn returning_to_the_same_language_takes_only_the_last_draw(cx: &mut TestAppContext) {
    let editor = Editor::new(NodeRuntime, cx);
    let mut shown = Shown::open(&editor, cx);
    let slot = shown.block.current().unwrap();
    let first = slot.request();
    let clear = editor.edit(Edit::Clear);
    let set = editor.edit(Edit::Set("过期".into()));
    let middle = shown.show(Lang::Zh, cx);
    assert_ne!(middle, first);
    editor.teller.news(clear);
    shown.expect(cx, &[], "原文");
    let last = shown.show(Lang::En, cx);
    assert_ne!(last, first);
    assert_ne!(last, middle);
    editor.teller.news(set);
    shown.expect(cx, &[], "原文");
    let block = editor.mounted(shown.window.window_id(), cx);
    assert_eq!(block.request.get(), last);
    shown.form.update(cx, |form, cx| form.loaded(&slot.key, middle, None, cx));
    shown.expect(cx, &[], "原文");
    assert_eq!(shown.show(Lang::En, cx), last);
    editor.teller.news(editor.edit(Edit::Set("当前".into())));
    shown.expect(cx, &["当前"], "当前");
    shown.close(cx);
    editor.finish();
}

#[gpui::test]
fn matching_windows_do_not_redirect_an_edit_or_reuse_a_closed_input(cx: &mut TestAppContext) {
    let editor = Editor::new(Rust, cx);
    let mut a = Shown::open(&editor, cx);
    let mut b = Shown::open(&editor, cx);
    assert_eq!(a.requested.get(), b.requested.get());
    assert_ne!(a.form.entity_id(), b.form.entity_id());
    editor.teller.news(editor.edit(Edit::Clear));
    a.expect(cx, &[], "原文");
    b.expect(cx, &[], "原文");
    a.close(cx);
    editor.teller.news(editor.edit(Edit::Set("当前".into())));
    a.expect(cx, &[], "原文");
    b.expect(cx, &["当前"], "当前");
    let late = editor.edit(Edit::Clear);
    b.close(cx);
    editor.teller.news(late);
    a.expect(cx, &[], "原文");
    b.expect(cx, &["当前"], "当前");
    editor.finish();
}
