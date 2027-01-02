use std::{
    cell::{Cell, RefCell},
    fs,
    rc::Rc,
    sync::{Arc, atomic::{AtomicUsize, Ordering}},
    time::{Duration, Instant},
};

use app_kernel::{Hears, Kernel, Launch, Launching, Options, Patience, PluginRecord, PluginState, Preferences, Refusal, Runner, Source as PackageSource};
use app_kit::{Theme, Tone};
use fuyu_api::PluginRuntime;
use gpui::{App, Background, Entity, TestAppContext, VisualTestContext};

use super::{CheckedVisit, FreshSettings, Target};
use crate::{
    Desk, Source, Word,
    fresh::pages::plugin_page,
    pages::{GENERAL, PLUGINS},
    tests::{installed::{FIRST, Installed, SECOND}, lock, screen::open_on, source::Told},
    widget_target::{Destination::Fresh, Failure, Identity, Opening, Openings, Place, Request, WidgetTarget},
};

fn widget(place: Place) -> WidgetTarget {
    WidgetTarget {
        identity: Identity {
            place, plugin: FIRST.into(), widget: "weather".into(), stored_id: "1".into(),
            sdk_instance: if place == Place::Home { "1" } else { "desktop/1" }.into(),
        },
        settings: Default::default(), revision: 7,
    }
}

fn request(openings: &Openings, now: Rc<RefCell<WidgetTarget>>, cx: &mut App) -> Rc<Request> {
    let pending = openings.begin(Fresh, Ok(now.borrow().clone()));
    Rc::new(pending.deliver_checked(move |_, _| Ok(now.borrow().clone()), cx).unwrap().unwrap())
}

#[gpui::test]
fn the_fallback_keeps_the_original_card_and_ticket(cx: &mut TestAppContext) {
    let openings = Openings::default();
    cx.update(|cx| {
        let now = Rc::new(RefCell::new(widget(Place::Home)));
        let first = request(&openings, now.clone(), cx);
        now.borrow_mut().revision += 1;
        assert_eq!(first.check(cx), Err(Failure::Conflict));
        assert_eq!(first.target().revision, 7);
        now.replace(widget(Place::Desktop));
        assert_eq!(first.check(cx), Err(Failure::Replaced));
        let second = request(&openings, now.clone(), cx);
        now.replace(widget(Place::Home));
        let last = request(&openings, now, cx);
        assert_eq!(first.check(cx), Err(Failure::Superseded));
        assert_eq!(second.check(cx), Err(Failure::Superseded));
        assert_eq!(last.check(cx), Ok(()));
    });
}

#[gpui::test]
fn the_subscriber_can_replace_the_visit_and_gets_no_fallback(cx: &mut TestAppContext) {
    let openings = Arc::new(Openings::default());
    let again = openings.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let _watch = openings.subscribe(Fresh, move |opening, cx| {
        let Opening::Widget(original) = opening else { panic!() };
        seen.fetch_add(1, Ordering::SeqCst);
        drop(again.begin(Fresh, Ok(widget(Place::Desktop))));
        assert_eq!(original.check(cx), Err(Failure::Superseded));
    });
    let pending = openings.begin(Fresh, Ok(widget(Place::Home)));
    assert!(cx.update(|cx| pending.deliver_checked(|_, _| Ok(widget(Place::Home)), cx)).unwrap().is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

fn sample(runtime: PluginRuntime) -> (Installed, Arc<Desk>) {
    let told = Told::default();
    let installed = Installed::of(&told, &[(FIRST, false), (SECOND, false)], runtime);
    let desk = lock(&told.installed).clone().unwrap();
    (installed, desk)
}

fn owner(desk: &Desk, id: &str) -> PluginState {
    let Some(PluginRecord::Installed(owner)) = desk.plugin_states().unwrap().remove(id) else { panic!() };
    owner
}

fn settled(installed: &Installed, view: &Entity<FreshSettings>, cx: &mut VisualTestContext) -> String {
    installed.settle(cx, |cx| view.read_with(cx, |view, _| view.loaded && view.plugin_edit.has_read(view.reading.get())));
    view.read_with(cx, |view, _| view.shown_page())
}

#[gpui::test]
fn a_late_delivery_cannot_discard_the_newer_visit(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (installed, desk) = sample(PluginRuntime::Rust);
    let (view, cx) = open_on(cx, desk.clone(), Target::Page(GENERAL), 980.);
    view.update_in(cx, |view, window, cx| {
        view.connect_plugins(desk.plugin_kernel().unwrap(), cx);
        view.expect_locate_focus(window, cx);
        view.arm_locate_focus("general/language".into());
        view.reload(cx);
        let openings = desk.widget_targets().unwrap();
        let original = request(openings, Rc::new(RefCell::new(widget(Place::Home))), cx);
        let old = CheckedVisit::new(Target::Plugin(FIRST.into()), owner(&desk, FIRST), |_| true).with_request(original);
        let latest = request(openings, Rc::new(RefCell::new(widget(Place::Desktop))), cx);
        let next = CheckedVisit::new(Target::Plugin(FIRST.into()), owner(&desk, FIRST), |_| true).with_request(latest.clone());
        let wrong = CheckedVisit::new(Target::Plugin(SECOND.into()), owner(&desk, SECOND), |_| true).with_request(latest);
        assert!(view.visit_checked(next, window, cx));
        assert!(view.locate_focus.is_none());
        assert!(!view.visit_checked(old, window, cx));
        assert!(!view.visit_checked(wrong, window, cx));
        assert_eq!(view.at, GENERAL);
    });
    assert_eq!(settled(&installed, &view, cx), plugin_page(FIRST));
    view.update_in(cx, |view, window, cx| {
        let next = CheckedVisit::new(Target::Plugin(SECOND.into()), owner(&desk, SECOND), |_| true);
        assert!(view.visit_checked(next, window, cx));
        assert_eq!(view.shown_page(), plugin_page(SECOND));
    });
    assert_eq!(settled(&installed, &view, cx), plugin_page(SECOND));
}

#[gpui::test]
fn a_new_installation_or_intent_cancels_the_pending_jump(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (installed, desk) = sample(PluginRuntime::Node);
    let (view, cx) = open_on(cx, desk.clone(), Target::Page(GENERAL), 980.);
    let (replacement, other) = sample(PluginRuntime::Node);
    for step in 0..4 {
        view.update_in(cx, |view, window, cx| {
            view.connect_plugins(desk.plugin_kernel().unwrap(), cx);
            view.reload(cx);
            let now = Rc::new(RefCell::new(widget(Place::Home)));
            let original = request(desk.widget_targets().unwrap(), now.clone(), cx);
            let current = Rc::new(Cell::new(true));
            let live = current.clone();
            let visit = CheckedVisit::new(Target::Plugin(FIRST.into()), owner(&desk, FIRST), move |_| live.get());
            assert!(view.visit_checked(visit.with_request(original), window, cx));
            match step {
                0 => current.set(false),
                1 => view.go(GENERAL.into(), window, cx),
                2 => now.borrow_mut().revision += 1,
                _ => {
                    let kernel = other.plugin_kernel().unwrap();
                    desk.ready(kernel.clone());
                    view.connect_plugins(kernel, cx);
                }
            }
        });
        assert_eq!(settled(&installed, &view, cx), GENERAL);
        view.read_with(cx, |view, _| assert!(view.later.is_none()));
    }
    view.update_in(cx, |view, _, cx| view.reload(cx));
    assert_eq!(settled(&replacement, &view, cx), GENERAL);
}

struct SilentRunner;

impl Runner for SilentRunner {
    fn available(&self, _: PluginRuntime) -> bool {
        true
    }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(async { Err(Refusal::Failed("not started".into())) })
    }
}

fn form_highlights(view: &Entity<FreshSettings>, cx: &mut VisualTestContext) -> usize {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let ground = view.read_with(cx, |view, _| view.ground);
    cx.update(|window, cx| {
        let min_x = 240.0 * window.scale_factor();
        let wash: Background = Theme::of(cx).on_sheet(ground).wash(Tone::Accent).into();
        window.painted_quads().into_iter()
            .filter(|quad| quad.bounds.origin.x.0 > min_x && quad.background == wash)
            .count()
    })
}

#[gpui::test]
fn attached_action_checked_visit_points_on_host_and_redirects_to_hidden_gate(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    let home = tempfile::tempdir().unwrap();
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("engine"),
        runner: Arc::new(SilentRunner),
        tells: Arc::new(|_| {}),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: runtime.handle().clone(),
    }));
    let first_body = format!(
        "settings = [{{ key = \"gate\", kind = \"toggle\", default = false, title = {{ zh = \"前置开关\", en = \"Gate\" }} }}]\n\
         commands = [{{ id = \"act\", title = {{ zh = \"某动作\", en = \"Run act\" }} }}]\n\
         settings_blocks = [{{ id = \"act\", kind = \"action\", target = \"{SECOND}\", command = \"act\", title = {{ zh = \"某动作\", en = \"Run act\" }}, show_if = {{ key = \"gate\", is = true }} }}]"
    );
    let second_body = "settings = [{ key = \"memo\", kind = \"text\", default = \"\", title = { zh = \"便签\", en = \"Memo\" } }]";
    for (at, (id, extra)) in [(FIRST, first_body.as_str()), (SECOND, second_body)].into_iter().enumerate() {
        let folder = home.path().join(format!("plugin-{at}"));
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("plugin.wasm"), "").unwrap();
        fs::write(folder.join("plugin.toml"), format!(
            "id = \"{id}\"\nruntime = \"rust\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\nicon = \"box\"\n\
             title = {{ zh = \"{id}\", en = \"{id}\" }}\nsummary = {{ zh = \"\", en = \"\" }}\n{extra}\n"
        )).unwrap();
        runtime.block_on(kernel.install_local(folder, PackageSource::File, Patience::User, false)).unwrap();
    }
    let desk = Arc::new(Desk::new(Preferences::open(home.path().join("prefs.json")).0));
    desk.ready(kernel.clone());

    let wait_settled = |view: &Entity<FreshSettings>, cx: &mut VisualTestContext| {
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            let ready = view.read_with(cx, |view, _| {
                view.loaded && view.later.is_none() && view.plugin_edit.has_read(view.reading.get())
            });
            if ready {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "没有等到受检跳转完成");
            std::thread::yield_now();
        }
    };

    let (view, cx) = open_on(cx, desk.clone(), Target::Page(GENERAL), 980.);
    let lang = view.update(cx, |_, cx| Theme::of(cx).lang);
    let turn_on_first = Word::TurnOnFirst.text(lang).to_owned();

    view.update_in(cx, |view, window, cx| {
        view.connect_plugins(kernel, cx);
        let target = Target::Field { page: PLUGINS, plugin: Some(SECOND.into()), key: format!("{FIRST} block act") };
        assert!(view.visit_checked(CheckedVisit::new(target, owner(&desk, SECOND), |_| true), window, cx));
    });
    wait_settled(&view, cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.shown_page(), plugin_page(FIRST));
        assert_eq!(view.problem.as_ref().map(|note| note.what.as_ref()), Some(turn_on_first.as_str()));
    });

    view.update_in(cx, |view, window, cx| {
        view.go(GENERAL.into(), window, cx);
        let target = Target::Field { page: PLUGINS, plugin: Some(SECOND.into()), key: format!("{FIRST} block act") };
        assert!(view.visit_checked(CheckedVisit::new(target, owner(&desk, SECOND), |_| true), window, cx));
    });
    wait_settled(&view, cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.shown_page(), plugin_page(FIRST));
        assert_eq!(view.problem.as_ref().map(|note| note.what.as_ref()), Some(turn_on_first.as_str()));
    });

    desk.set(FIRST, "gate", Some(serde_json::json!(true))).unwrap();
    view.update_in(cx, |view, window, cx| {
        view.go(GENERAL.into(), window, cx);
        view.reload(cx);
    });
    wait_settled(&view, cx);

    view.update_in(cx, |view, window, cx| {
        let target = Target::Field { page: PLUGINS, plugin: Some(FIRST.into()), key: "block act".into() };
        assert!(view.visit_checked(CheckedVisit::new(target, owner(&desk, FIRST), |_| true), window, cx));
    });
    wait_settled(&view, cx);
    cx.executor().advance_clock(app_kit::Motion::STANDARD.slide);
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert_eq!(view.shown_page(), plugin_page(SECOND));
        assert!(view.problem.is_none());
    });
    let lit = form_highlights(&view, cx);
    assert!(lit >= 1, "expected pointed highlight on host page, got {lit}");
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(form_highlights(&view, cx), 0);
}
