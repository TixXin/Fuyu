mod rows;

use std::time::{Duration, Instant};

use app_kernel::{Patience, Preferences, Why};
use app_kit::{Lang, Spec, Theme, form::{Form, FormSpec, FormTyped, Value as Typed}, input::InputSent, install};
use app_shell_settings::{Desk, Entry, Target, plugin_sections, view_mount::{ViewForm, ViewMount}};
use fuyu_api::{Edit, Inbound, LiveValue, Outbound};
use fuyu_view::{Field, Section, Tone, column, form, input};
use gpui::{Render, SharedString, TestAppContext, VisualTestContext, WindowHandle, px, size};
use serde_json::json;

use super::*;
use crate::{offer::fake, plugins::Teller};

#[test]
fn a_preview_changes_only_matching_status_text() {
    let field = |key| Field::new(key, "标签", Control::status("saved".into(), Tone::Accent));
    let mut tree = Node::from(form([Section::new(vec![field("caption"), field("another")])]));
    let original = tree.clone();
    prepare(&mut tree, None);
    assert_eq!(serde_json::to_value(&tree).unwrap(), serde_json::to_value(original).unwrap());
    prepare(&mut tree, Some(&Draft::from([("caption".into(), json!("typed"))])));
    let Node::Form(form) = tree else { panic!() };
    for (row, wanted) in form.sections[0].rows.iter().zip(["typed", "saved"]) {
        assert!(matches!(&row.control, Control::Status { text, tone: Tone::Accent, .. } if text == wanted));
    }
}

#[gpui::test]
fn editing_the_embedded_page_does_not_request_focus_and_still_submits(cx: &mut TestAppContext) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let received = Rc::new(RefCell::new(Vec::new()));
    let sent = received.clone();
    let (page, cx) = cx.add_window_view(|_, _| Page::new(move |event| sent.borrow_mut().push(event)));
    let mut tree = Node::from(column([Node::from(input("label", "标签").autofocus().submit("apply"))]));
    prepare(&mut tree, None);
    cx.update(|window, cx| page.update(cx, |page, cx| page.set(tree, window, cx)));
    cx.run_until_parked();
    cx.update(|_, cx| {
        let input = page.read(cx).input("label").unwrap();
        assert!(!input.read(cx).wants_focus());
        input.update(cx, |_, cx| cx.emit(InputSent::Entered("键盘".into())));
    });
    cx.run_until_parked();
    assert!(received.borrow().iter().any(|event| matches!(event, Event::Act(act) if act.value == Some(json!("键盘")))));
}

fn until(cx: &mut VisualTestContext, mut ready: impl FnMut(&mut App) -> bool) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(15) {
        cx.run_until_parked();
        if cx.update(|_, cx| ready(cx)) { return; }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("没有收到设置页回包");
}

#[gpui::test]
fn the_settings_window_without_an_island_round_trips_input_and_closes_its_page(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_time().build().unwrap();
    let world = runtime.block_on(async {
        let world = fake::World::new();
        world.fakes.script("editor", || Box::new(|message, out| {
            match message {
                Inbound::Start(start) => out.done(start.id, json!({"serves": []})),
                Inbound::Stop { id } => out.done(*id, Value::Null),
                Inbound::Render { id, .. } => {
                    let key = if out.state == json!("typed") { "again" } else { "label" };
                    out.done(*id, json!(Node::from(input(key, "标签").submit("send"))));
                }
                Inbound::Act { surface, act, .. } => {
                    out.state = act.value.clone().unwrap_or_default();
                    out.said.push(Outbound::Changed { surface: surface.clone(), list: None });
                }
                _ => {}
            }
            Ok(())
        }));
        let point = r#"points = [{kind="settings.page/v2", id="sample", title={zh="标签", en="Label"}}]"#;
        let attached = point.replace("id=", r#"target="@demo/two", id="#);
        world.install("@demo/two", "editor", point).await;
        world.install("@demo/one", "editor", &attached).await;
        world
    });
    let (bridge, teller) = Bridge::new(false);
    cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        bridge.feed_settings(cx);
    });
    let desk = Arc::new(Desk::new(Preferences::open(world.home.path().join("settings.json")).0));
    let source = desk.clone();
    let (settings, cx) = cx.add_window_view(|window, cx| {
        let mut settings = SettingsWindow::new(source, Target::Plugin("@demo/two".into()), window, cx);
        settings.wait_for_plugin_pages();
        settings
    });
    cx.simulate_resize(size(px(1100.0), px(1150.0)));
    cx.run_until_parked();
    desk.ready(world.kernel.clone());
    teller.ready(world.kernel.clone());
    cx.update(|window, cx| settings.update(cx, |settings, cx| {
        for _ in 0..2 { bridge.connect_settings(world.kernel.clone(), settings, window, cx); }
        settings.reload(window, cx);
    }));
    let at = At::new("@demo/one", Point::Settings, "sample");
    let host = At::new("@demo/two", Point::Settings, "sample");
    until(cx, |_| bridge.element(&at).is_some() && bridge.element(&host).is_some());
    let first = bridge.element(&at).unwrap();
    let second = bridge.element(&host).unwrap();
    assert_ne!(first.entity_id(), second.entity_id());
    assert!(bridge.element(&At::new("@demo/one", Point::IslandPage, "sample")).is_none());
    cx.update(|window, cx| settings.update(cx, |settings, cx| settings.reload(window, cx)));
    cx.run_until_parked();
    assert_eq!(bridge.element(&at).unwrap().entity_id(), first.entity_id());
    cx.update(|_, cx| {
        let input = first.read(cx).input("label").unwrap();
        input.update(cx, |_, cx| cx.emit(InputSent::Entered("typed".into())));
    });
    until(cx, |cx| {
        for msg in std::mem::take(&mut *fake::lock(&world.news)) {
            if matches!(msg, News::Changed { .. }) { teller.news(msg); }
        }
        first.read(cx).input("again").is_some()
    });
    cx.update(|_, cx| assert!(second.read(cx).input("label").is_some()));
    cx.update(|window, cx| settings.update(cx, |settings, cx| settings.go(Target::Overview, window, cx)));
    until(cx, |_| bridge.face(&at).is_none() && bridge.face(&host).is_none() && !bridge.shown.borrow().contains(&at));
    let visible = || fake::lock(&world.fakes.heard).iter().filter_map(|(id, message)| {
        if **id != *at.plugin { return None; }
        let Inbound::Visible { surface, visible } = serde_json::from_str(message).ok()? else { return None };
        (surface == at.surface).then_some(visible)
    }).collect::<Vec<_>>();
    until(cx, |_| visible().last() == Some(&false));
    assert_eq!(visible(), [true, false]);
    cx.update(|window, cx| bridge.settings_closed(window.window_handle().window_id(), cx));
    runtime.block_on(world.kernel.close());
}

const ID: &str = "@demo/label";
const DECLARATION: &str = r#"
points = [{kind="settings.page/v2", id="sample", title={zh="预览", en="Preview"}}]
settings = [{key="caption", kind="text", title={zh="标签", en="Label"}, default="saved"}]
settings_blocks = [{id="swatch", kind="preview", view_id="sample", watch=["caption"], height=320}]
"#;

struct Second {
    form: Entity<Form>,
    views: ViewMount,
    entries: Vec<Entry>,
    typed: HashMap<SharedString, Typed>,
}

impl Second {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let form = cx.new(|cx| Form::new(FormSpec::default(), cx));
        let views = ViewMount::subscribe(&form, window, cx, |this, _| {
            Some(ViewForm::new(&this.form, &this.entries, &this.typed))
        });
        Self { form, views, entries: Vec::new(), typed: HashMap::new() }
    }

    fn show(&mut self, entries: Vec<Entry>, window: &mut Window, cx: &mut Context<Self>) {
        self.entries = entries;
        let sections = plugin_sections(&self.entries, Lang::En).into_iter().map(|(_, section)| section).collect();
        let made = FormSpec { sections, ..FormSpec::default() };
        self.views.respec(&self.form, made, &self.entries, Lang::En, window, cx);
    }

    fn type_caption(&mut self, text: Option<&str>, cx: &mut Context<Self>) {
        let key: SharedString = format!("{ID} caption").into();
        let value = text.map(|text| Typed::Text(text.to_owned().into()));
        match &value {
            Some(value) => self.typed.insert(key.clone(), value.clone()),
            None => self.typed.remove(&key),
        };
        self.form.update(cx, |_, cx| cx.emit(FormTyped { key, value }));
    }
}

impl Render for Second {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.form.clone())
    }
}

struct Pair {
    runtime: tokio::runtime::Runtime,
    world: fake::World,
    bridge: Rc<Bridge>,
    teller: Teller,
    at: At,
}

fn editor() -> fake::Act {
    Box::new(|message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({"serves": []})),
            Inbound::Stop { id } => out.done(*id, Value::Null),
            Inbound::Render { id, .. } => {
                let status = Field::new("caption", "标签", Control::status("saved".into(), Tone::Plain));
                let mut nodes = vec![
                    Node::from(input("label", "标签").value("initial").autofocus().submit("send")),
                    form([Section::new(vec![status])]).into(),
                    fuyu_view::slider("level", 0.0, 1.0, 0.0).bind("level").into(),
                ];
                if out.state == json!("sent") { nodes.push(input("reply", "回包").into()); }
                out.done(*id, json!(Node::from(column(nodes))));
            }
            Inbound::Act { surface, act, .. } => {
                out.state = act.value.clone().unwrap_or_default();
                out.said.push(Outbound::Changed { surface: surface.clone(), list: None });
            }
            _ => {}
        }
        Ok(())
    })
}

impl Pair {
    fn new(cx: &mut TestAppContext, script: fn() -> fake::Act) -> Self {
        Self::with_package(cx, |world| {
            world.fakes.script("editor", script);
            world.package(ID, "1.0.0", "editor", DECLARATION)
        })
    }

    fn with_package(cx: &mut TestAppContext, package: impl FnOnce(&fake::World) -> std::path::PathBuf) -> Self {
        cx.executor().allow_parking();
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_time().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::new();
            world.kernel.install(package(&world), false, Patience::User).await.unwrap();
            world.until(|world| matches!(world.kernel.status(ID), Some(Status::Idle | Status::Running))).await;
            world
        });
        let (bridge, teller) = Bridge::new(false);
        let host = bridge.settings_host(world.kernel.clone());
        cx.update(|cx| {
            install(Theme::new(&Spec::default()), cx);
            bridge.feed_settings(cx);
            ViewHost::provide(cx, move |_| Some(host.clone()));
            let weak = Rc::downgrade(&bridge);
            cx.on_window_closed(move |cx, id| {
                if let Some(bridge) = weak.upgrade() { bridge.settings_closed(id, cx); }
            }).detach();
        });
        teller.ready(world.kernel.clone());
        Self { runtime, world, bridge, teller, at: At::new(ID, Point::Settings, "sample") }
    }

    fn wait(&self, cx: &mut TestAppContext, mut ready: impl FnMut(&mut App) -> bool) {
        let began = Instant::now();
        loop {
            for news in fake::lock(&self.world.news).drain(..) { self.teller.news(news); }
            cx.run_until_parked();
            if cx.update(|cx| ready(cx)) { return; }
            assert!(began.elapsed() < Duration::from_secs(15), "没有等到窗口变化");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn original(&self, cx: &mut TestAppContext) -> WindowHandle<SettingsWindow> {
        let desk = Arc::new(Desk::new(Preferences::open(self.world.home.path().join("settings.json")).0));
        desk.ready(self.world.kernel.clone());
        let (_, view) = cx.add_window_view(move |window, cx| SettingsWindow::new(desk, Target::Plugin(ID.into()), window, cx));
        view.simulate_resize(size(px(1100.0), px(1150.0)));
        let handle = view.update(|window, _| window.window_handle().downcast::<SettingsWindow>().unwrap());
        handle.update(cx, |settings, window, cx| {
            self.bridge.connect_settings(self.world.kernel.clone(), settings, window, cx);
        }).unwrap();
        self.wait(cx, |_| self.page(handle.window_id()).is_some());
        handle
    }

    fn entry(&self) -> Entry {
        let plugin = self.world.kernel.plugins().into_iter().find(|one| &*one.id == ID).unwrap();
        Entry::from_manifest(&plugin.manifest.unwrap(), self.world.kernel.settings(ID), true)
    }

    fn second(&self, cx: &mut TestAppContext) -> WindowHandle<Second> {
        let (_, view) = cx.add_window_view(Second::new);
        view.simulate_resize(size(px(840.0), px(900.0)));
        let handle = view.update(|window, _| window.window_handle().downcast::<Second>().unwrap());
        let entry = self.entry();
        handle.update(cx, |second, window, cx| second.show(vec![entry], window, cx)).unwrap();
        self.wait(cx, |_| self.page(handle.window_id()).is_some());
        handle
    }

    fn block(&self, id: WindowId) -> Option<Rc<Block>> {
        self.bridge.settings_views.at(&self.at).into_iter()
            .find(|block| block.current().is_some_and(|slot| slot.window.window_id() == id))
    }

    fn page(&self, id: WindowId) -> Option<Entity<Page>> {
        self.block(id).map(|block| block.page.clone())
    }

    fn caption(&self, id: WindowId) -> Option<Value> {
        self.block(id)?.draft.borrow().as_ref()?.get("caption").cloned()
    }

    fn messages(&self) -> Vec<Inbound> {
        fake::lock(&self.world.fakes.heard).iter().filter(|(plugin, _)| &**plugin == ID)
            .map(|(_, message)| serde_json::from_str(message).unwrap()).collect()
    }

    fn visibility(&self) -> Vec<bool> {
        self.messages().into_iter().filter_map(|msg| match msg {
            Inbound::Visible { surface, visible } if surface == self.at.surface => Some(visible),
            _ => None,
        }).collect()
    }

    fn edit(&self, text: &str) {
        self.teller.news(News::Edit {
            plugin: ID.into(), surface: self.at.surface.clone(), key: "label".into(), edit: Edit::Set(text.into()),
        });
    }

    fn finish(self) {
        self.runtime.block_on(self.world.kernel.close());
    }
}

fn label(page: &Entity<Page>, cx: &App) -> SharedString {
    page.read(cx).input("label").unwrap().read(cx).text(cx)
}

#[gpui::test]
fn old_first_same_block_keeps_both_inputs_and_the_last_visible_copy(cx: &mut TestAppContext) {
    let pair = Pair::new(cx, editor);
    let old = pair.original(cx);
    let a = pair.page(old.window_id()).unwrap();
    let mut other = pair.at.clone();
    other.surface.instance = Some("1".into());
    assert!(pair.bridge.element(&other).is_none());
    pair.teller.news(News::Edit {
        plugin: ID.into(), surface: other.surface, key: "label".into(), edit: Edit::Clear,
    });
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| label(&a, cx)), "initial");
    pair.edit("before");
    pair.wait(cx, |cx| label(&a, cx) == "before");
    let new = pair.second(cx);
    let b = pair.page(new.window_id()).unwrap();
    assert_ne!(a.entity_id(), b.entity_id());
    assert!(pair.bridge.element(&pair.at).is_none());
    pair.edit("ambiguous");
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(label(&a, cx), "before");
        assert_eq!(label(&b, cx), "initial");
        assert_ne!(a.read(cx).input("label").unwrap().entity_id(), b.read(cx).input("label").unwrap().entity_id());
    });
    let observers = [&a, &b].map(|page| cx.new(|cx| {
        cx.observe(page, |changed: &mut bool, _, _| *changed = true).detach();
        false
    }));
    pair.teller.news(News::Live { plugin: ID.into(), name: "level".into(), seq: 1, value: LiveValue::Number(0.6) });
    cx.run_until_parked();
    cx.update(|cx| {
        for changed in observers { assert!(*changed.read(cx)); }
        let input = b.read(cx).input("label").unwrap();
        input.update(cx, |_, cx| cx.emit(InputSent::Entered("sent".into())));
    });
    pair.wait(cx, |cx| [&a, &b].iter().all(|page| page.read(cx).input("reply").is_some()));
    new.update(cx, |_, window, cx| {
        let input = b.read(cx).input("label").unwrap();
        input.update(cx, |input, cx| input.focus(window, cx));
    }).unwrap();
    old.update(cx, |_, window, _| window.remove_window()).unwrap();
    pair.wait(cx, |_| pair.bridge.element(&pair.at).is_some_and(|page| page.entity_id() == b.entity_id()));
    assert_eq!(pair.visibility(), [true]);
    assert!(pair.bridge.active(&pair.at));
    pair.edit("late");
    cx.update(|cx| {
        let input = a.read(cx).input("label").unwrap();
        input.update(cx, |_, cx| cx.emit(InputSent::Entered("stale".into())));
    });
    cx.run_until_parked();
    new.update(cx, |_, window, cx| {
        assert_eq!(label(&b, cx), "initial");
        assert!(b.read(cx).input("label").unwrap().read(cx).is_focused(window, cx));
        window.remove_window();
    }).unwrap();
    pair.wait(cx, |_| pair.visibility().last() == Some(&false));
    assert_eq!(pair.visibility(), [true, false]);
    let acts: Vec<_> = pair.messages().into_iter().filter_map(|msg| match msg {
        Inbound::Act { surface, act, .. } => Some((surface, act.value)),
        _ => None,
    }).collect();
    assert_eq!(acts, [(pair.at.surface.clone(), Some(json!("sent")))]);
    pair.finish();
}

#[gpui::test]
fn second_first_preview_restores_each_original_and_only_reloads_its_own_form(cx: &mut TestAppContext) {
    let pair = Pair::new(cx, editor);
    let new = pair.second(cx);
    let old = pair.original(cx);
    let original = pair.page(old.window_id()).unwrap();
    let mut page = pair.page(new.window_id()).unwrap();
    for (saved, draft) in [("saved", "draft-one"), ("other", "draft-two")] {
        let mut entry = pair.entry();
        entry.values.insert("caption".into(), json!(saved));
        new.update(cx, |second, window, cx| second.show(vec![entry], window, cx)).unwrap();
        pair.wait(cx, |_| pair.caption(new.window_id()) == Some(json!(saved)));
        new.update(cx, |second, _, cx| second.type_caption(Some(draft), cx)).unwrap();
        pair.wait(cx, |_| pair.caption(new.window_id()) == Some(json!(draft)));
        assert_eq!(pair.caption(old.window_id()), Some(json!("saved")));
        new.update(cx, |second, _, cx| second.type_caption(None, cx)).unwrap();
        pair.wait(cx, |_| pair.caption(new.window_id()) == Some(json!(saved)));
        assert_eq!(pair.page(new.window_id()).unwrap().entity_id(), page.entity_id());
        assert_eq!(pair.world.kernel.settings(ID).unwrap()["caption"], json!("saved"));
        assert!(!fake::lock(&pair.world.fakes.heard).iter().any(|(_, message)| message.contains(draft)));
        new.update(cx, |second, window, cx| second.show(vec![], window, cx)).unwrap();
        pair.wait(cx, |_| pair.page(new.window_id()).is_none());
        assert_eq!(pair.page(old.window_id()).unwrap().entity_id(), original.entity_id());
        let entry = pair.entry();
        new.update(cx, |second, window, cx| second.show(vec![entry], window, cx)).unwrap();
        pair.wait(cx, |_| pair.page(new.window_id()).is_some());
        let reopened = pair.page(new.window_id()).unwrap();
        assert_ne!(page.entity_id(), reopened.entity_id());
        page = reopened;
    }
    new.update(cx, |second, window, cx| {
        second.views.close(cx);
        window.remove_window();
    }).unwrap();
    pair.wait(cx, |_| pair.page(new.window_id()).is_none());
    assert_eq!(pair.visibility(), [true]);
    old.update(cx, |settings, window, cx| settings.go(Target::Overview, window, cx)).unwrap();
    pair.wait(cx, |_| pair.visibility().last() == Some(&false));
    assert_eq!(pair.visibility(), [true, false]);
    old.update(cx, |_, window, _| window.remove_window()).unwrap();
    pair.finish();
}

#[gpui::test]
fn reload_disable_and_uninstall_revoke_both_forms_and_all_old_events(cx: &mut TestAppContext) {
    let pair = Pair::new(cx, editor);
    let old = pair.original(cx);
    let new = pair.second(cx);
    let gone = pair.page(new.window_id()).unwrap();
    let prior = pair.page(old.window_id()).unwrap();
    let kernel = &pair.world.kernel;
    let folder = pair.world.package(ID, "1.1.0", "editor", DECLARATION);
    pair.runtime.block_on(kernel.install(folder, false, Patience::User)).unwrap();
    pair.wait(cx, |_| pair.bridge.settings_views.at(&pair.at).is_empty());
    let entry = pair.entry();
    new.update(cx, |second, window, cx| second.show(vec![entry], window, cx)).unwrap();
    old.update(cx, |settings, window, cx| settings.reload(window, cx)).unwrap();
    pair.wait(cx, |_| pair.page(old.window_id()).is_some() && pair.page(new.window_id()).is_some());
    assert_ne!(pair.page(old.window_id()).unwrap().entity_id(), prior.entity_id());
    let reloaded = pair.page(new.window_id()).unwrap();
    assert_ne!(reloaded.entity_id(), gone.entity_id());
    cx.update(|cx| {
        for stale in [&gone, &prior] {
            let input = stale.read(cx).input("label").unwrap();
            input.update(cx, |_, cx| cx.emit(InputSent::Entered("expired".into())));
        }
        let input = reloaded.read(cx).input("label").unwrap();
        input.update(cx, |_, cx| cx.emit(InputSent::Entered("sent".into())));
    });
    pair.wait(cx, |cx| reloaded.read(cx).input("reply").is_some());
    assert!(!fake::lock(&pair.world.fakes.heard).iter().any(|(_, message)| message.contains("expired")));
    pair.runtime.block_on(kernel.turn_off(ID, Why::User)).unwrap();
    pair.wait(cx, |_| pair.bridge.settings_views.at(&pair.at).is_empty());
    pair.runtime.block_on(kernel.turn_on(ID)).unwrap();
    pair.runtime.block_on(pair.world.until(|world| matches!(world.kernel.status(ID), Some(Status::Idle | Status::Running))));
    let entry = pair.entry();
    new.update(cx, |second, window, cx| second.show(vec![entry], window, cx)).unwrap();
    old.update(cx, |settings, window, cx| settings.reload(window, cx)).unwrap();
    pair.wait(cx, |_| pair.bridge.settings_views.at(&pair.at).len() == 2);
    pair.runtime.block_on(kernel.uninstall(ID, false)).unwrap();
    pair.wait(cx, |_| pair.bridge.settings_views.at(&pair.at).is_empty());
    assert!(pair.bridge.shown.borrow().iter().all(|key| key.surface.point != Point::Settings));
    old.update(cx, |_, window, _| window.remove_window()).unwrap();
    new.update(cx, |_, window, _| window.remove_window()).unwrap();
    pair.finish();
}

fn delayed_rows() -> fake::Act {
    let mut pending = None;
    let mut hold = true;
    let mut current = "current";
    Box::new(move |message, out| {
        let rows = |name: &str| json!(Rows::new().with_rows(vec![
            fuyu_view::row_item("one", "第一行").extra(input(name, "回复").autofocus())
        ]));
        match message {
            Inbound::Start(start) => out.done(start.id, json!({"serves": []})),
            Inbound::Stop { id } => out.done(*id, Value::Null),
            Inbound::Render { id, .. } => {
                out.done(*id, json!(Node::from(column([
                    Node::from(input("label", "标签").submit("release")),
                    fuyu_view::list("items", 1).into(),
                ]))));
            }
            Inbound::Rows { id, .. } if hold => {
                hold = false;
                pending = Some(*id);
            }
            Inbound::Rows { id, .. } => out.done(*id, rows(current)),
            Inbound::Act { surface, .. } => {
                if let Some(id) = pending.take() { out.done(id, rows("stale")); }
                current = "fresh";
                out.said.push(Outbound::Changed { surface: surface.clone(), list: Some("items".into()) });
            }
            _ => {}
        }
        Ok(())
    })
}

#[gpui::test]
fn late_rows_cannot_reach_the_other_window_or_a_reopened_page(cx: &mut TestAppContext) {
    let pair = Pair::new(cx, delayed_rows);
    let a = pair.second(cx);
    pair.wait(cx, |_| pair.messages().iter().any(|msg| matches!(msg, Inbound::Rows { .. })));
    let b = pair.original(cx);
    let retained = pair.page(b.window_id()).unwrap();
    pair.wait(cx, |cx| retained.read(cx).input("current").is_some());
    a.update(cx, |_, window, _| window.remove_window()).unwrap();
    pair.wait(cx, |_| pair.page(a.window_id()).is_none());
    let again = pair.second(cx);
    let reopened = pair.page(again.window_id()).unwrap();
    pair.wait(cx, |cx| reopened.read(cx).input("current").is_some());
    cx.update(|cx| {
        let input = retained.read(cx).input("label").unwrap();
        input.update(cx, |_, cx| cx.emit(InputSent::Entered("release".into())));
    });
    pair.wait(cx, |cx| [&retained, &reopened].into_iter().all(|page| {
        page.read(cx).input("fresh").is_some_and(|input| !input.read(cx).wants_focus())
    }));
    cx.update(|cx| {
        for page in [&retained, &reopened] {
            assert!(page.read(cx).input("stale").is_none());
        }
    });
    for msg in pair.messages() {
        match msg {
            Inbound::Render { surface, .. } | Inbound::Act { surface, .. }
            | Inbound::Rows { surface, .. } | Inbound::Visible { surface, .. } => assert_eq!(surface, pair.at.surface),
            _ => {}
        }
    }
    again.update(cx, |_, window, _| window.remove_window()).unwrap();
    b.update(cx, |_, window, _| window.remove_window()).unwrap();
    pair.finish();
}

fn delayed_tree() -> fake::Act {
    let mut pending = None;
    Box::new(move |message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({"serves": []})),
            Inbound::Stop { id } => out.done(*id, Value::Null),
            Inbound::Render { id, .. } => {
                if let Some(old) = pending.replace(*id) {
                    out.done(old, json!(Node::from(input("expired", "旧表单"))));
                }
            }
            Inbound::Act { .. } => {
                if let Some(id) = pending.take() {
                    out.done(id, json!(Node::from(input("current", "新表单"))));
                }
            }
            _ => {}
        }
        Ok(())
    })
}

#[gpui::test]
fn equal_tickets_in_replaced_forms_cannot_claim_each_others_reply(cx: &mut TestAppContext) {
    use app_kit::form::FormAction;

    let pair = Pair::new(cx, delayed_tree);
    let (_, view) = cx.add_window_view(Second::new);
    view.simulate_resize(size(px(840.0), px(900.0)));
    let handle = view.update(|window, _| window.window_handle().downcast::<Second>().unwrap());
    let seen = Rc::new(RefCell::new(Vec::new()));
    let entry = pair.entry();
    let show = |second: &mut Second, window: &mut Window, cx: &mut Context<Second>| {
        let loads = seen.clone();
        cx.subscribe(&second.form, move |_, _, event: &FormAction, _| {
            if let FormAction::Load { key, request } = event {
                loads.borrow_mut().push((key.clone(), *request));
            }
        }).detach();
        second.show(vec![entry.clone()], window, cx);
        cx.notify();
    };
    handle.update(cx, show).unwrap();
    pair.wait(cx, |_| pair.messages().iter().any(|msg| matches!(msg, Inbound::Render { .. })));
    let old = handle.update(cx, |second, window, cx| {
        let old = std::mem::replace(second, Second::new(window, cx));
        show(second, window, cx);
        old
    }).unwrap();
    let (key, request) = seen.borrow()[0].clone();
    pair.wait(cx, |cx| !old.form.read(cx).current(&key, request));
    assert_eq!(seen.borrow()[0], seen.borrow()[1]);
    handle.update(cx, |second, _, cx| {
        assert_ne!(old.form.entity_id(), second.form.entity_id());
        assert!(second.form.read(cx).current(&key, request));
    }).unwrap();
    assert!(pair.page(handle.window_id()).is_none());
    assert_eq!(pair.visibility(), [true]);
    pair.world.kernel.act(ID, pair.at.surface.clone(), fuyu_api::UserAct::new(fuyu_view::Action::of(&"release")));
    pair.wait(cx, |cx| pair.page(handle.window_id()).is_some_and(|page| page.read(cx).input("current").is_some()));
    assert!(cx.update(|cx| pair.page(handle.window_id()).unwrap().read(cx).input("expired").is_none()));
    handle.update(cx, |_, window, _| window.remove_window()).unwrap();
    pair.wait(cx, |_| pair.visibility().last() == Some(&false));
    assert_eq!(pair.visibility(), [true, false]);
    pair.finish();
}

#[gpui::test]
fn repeated_windows_cannot_accept_edits_or_submits_from_a_previous_owner(cx: &mut TestAppContext) {
    let pair = Pair::new(cx, editor);
    let mut closed: Vec<Entity<Page>> = Vec::new();
    let mut visibility = Vec::new();
    for _ in 0..3 {
        let next = pair.second(cx);
        let page = pair.page(next.window_id()).unwrap();
        visibility.push(true);
        pair.wait(cx, |_| pair.visibility() == visibility);
        if let Some(previous) = closed.last() {
            assert_ne!(page.entity_id(), previous.entity_id());
            pair.edit("old reply");
            cx.update(|cx| {
                let old = previous.read(cx).input("label").unwrap();
                old.update(cx, |_, cx| cx.emit(InputSent::Entered("expired".into())));
            });
            cx.run_until_parked();
            assert_eq!(cx.update(|cx| label(&page, cx)), "initial");
        }
        closed.push(page);
        next.update(cx, |_, window, _| window.remove_window()).unwrap();
        visibility.push(false);
        pair.wait(cx, |_| pair.visibility() == visibility);
        assert!(pair.bridge.element(&pair.at).is_none());
        assert!(!pair.bridge.active(&pair.at));
    }
    assert!(!pair.messages().iter().any(|msg| matches!(msg, Inbound::Act { .. })));
    pair.finish();
}

#[gpui::test]
fn plugin_password_fields_load_save_and_clear_once_per_window(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use app_system_machine::secrets::{MemoryVault, Secrets, Vault};

    struct CountingVault {
        inner: MemoryVault,
        lists: AtomicUsize,
        writes: AtomicUsize,
        deletes: AtomicUsize,
    }
    impl Vault for CountingVault {
        fn room(&self) -> usize { self.inner.room() }
        fn read(&self, service: &str, account: &str) -> app_system_base::Result<Option<String>> {
            self.inner.read(service, account)
        }
        fn write(&self, service: &str, account: &str, value: &str) -> app_system_base::Result<()> {
            self.writes.fetch_add(1, Ordering::SeqCst);
            self.inner.write(service, account, value)
        }
        fn delete(&self, service: &str, account: &str) -> app_system_base::Result<()> {
            self.deletes.fetch_add(1, Ordering::SeqCst);
            self.inner.delete(service, account)
        }
        fn accounts(&self, service: &str) -> app_system_base::Result<Option<Vec<String>>> {
            self.lists.fetch_add(1, Ordering::SeqCst);
            self.inner.accounts(service)
        }
    }

    const PLUGIN: &str = "@demo/secret";
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_time().build().unwrap();
    let world = runtime.block_on(async {
        let world = fake::World::new();
        world.fakes.script("plain", fake::quiet);
        world.install(PLUGIN, "plain", r#"
            settings = [{ key = "token", kind = "password", secret_id = "api_token", title = { zh = "令牌", en = "Token" } }]
        "#).await;
        world
    });
    let vault = Arc::new(CountingVault {
        inner: MemoryVault::new(256, true),
        lists: AtomicUsize::new(0),
        writes: AtomicUsize::new(0),
        deletes: AtomicUsize::new(0),
    });
    let secrets = Secrets::new(vault.clone(), world.home.path(), "test.", Arc::new(|_| {}));
    let (bridge, teller) = Bridge::new(false);
    teller.secrets(secrets.clone());
    cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        bridge.feed_settings(cx);
    });
    let desk = Arc::new(Desk::new(Preferences::open(world.home.path().join("settings.json")).0));
    desk.ready(world.kernel.clone());
    teller.ready(world.kernel.clone());
    let (settings, cx) = cx.add_window_view(|window, cx| {
        let mut settings = SettingsWindow::new(desk, Target::Plugin(PLUGIN.into()), window, cx);
        for _ in 0..3 {
            bridge.connect_settings(world.kernel.clone(), &mut settings, window, cx);
        }
        settings
    });
    cx.simulate_resize(size(px(1100.0), px(900.0)));
    cx.simulate_accessibility_activation();
    until(cx, |_| vault.lists.load(Ordering::SeqCst) > 0);
    cx.run_until_parked();
    assert_eq!(vault.lists.load(Ordering::SeqCst), 1);

    let find = |cx: &mut VisualTestContext, role: gpui::accesskit::Role, name: &str| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.update(|window, _| {
            let tree = window.last_a11y_tree_update()?;
            let node = tree.nodes.iter().map(|(_, node)| node)
                .find(|node| node.role() == role && node.label() == Some(name))?;
            let bounds = node.bounds()?;
            let scale = f64::from(window.scale_factor());
            Some(gpui::point(
                px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32),
                px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32),
            ))
        })
    };
    let press = |cx: &mut VisualTestContext, role: gpui::accesskit::Role, name: &str| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) {
            if let Some(spot) = find(cx, role, name) {
                cx.simulate_click(spot, gpui::Modifiers::none());
                cx.run_until_parked();
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("missing {role:?} named {name}");
    };

    press(cx, gpui::accesskit::Role::PasswordInput, "令牌");
    cx.simulate_input("sk-live");
    cx.simulate_keystrokes("enter");
    until(cx, |_| secrets.get(PLUGIN, None, "api_token").ok().as_deref() == Some("sk-live"));

    press(cx, gpui::accesskit::Role::Button, "清空 令牌");
    assert_eq!(secrets.get(PLUGIN, None, "api_token").unwrap(), "sk-live");
    assert_eq!(vault.deletes.load(Ordering::SeqCst), 0);
    cx.executor().advance_clock(Duration::from_millis(300));
    press(cx, gpui::accesskit::Role::Button, "真的清空？");
    until(cx, |_| secrets.get(PLUGIN, None, "api_token").is_err());
    press(cx, gpui::accesskit::Role::PasswordInput, "令牌");
    cx.simulate_keystrokes("enter");
    let start = Instant::now();
    while ["清空 令牌", "真的清空？"].iter().any(|name| find(cx, gpui::accesskit::Role::Button, name).is_some()) {
        assert!(start.elapsed() < Duration::from_secs(15), "清掉以后清空按钮还在");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(secrets.list(PLUGIN, None).unwrap().is_empty());
    assert_eq!(vault.writes.load(Ordering::SeqCst), 1);
    assert_eq!(vault.deletes.load(Ordering::SeqCst), 1);
    let _ = settings;
    runtime.block_on(world.kernel.close());
}
