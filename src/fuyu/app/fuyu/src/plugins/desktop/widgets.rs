use std::{cell::RefCell, rc::Rc, sync::Arc};

use app_kit::icon::IconSource;
use app_shell_core::desktop::{frame::Frame, settings::Saved};
use app_shell_native::{Desk, Pixels, Screen, Seen};
use app_shell_ui::{Standing, board::WidgetKind, desktop::Eyes};
use fuyu_api::{BoxFuture, Caller, Failure};
use fuyu_contracts_island::{AddWidget, RemoveWidget, WindowHost};
use futures::FutureExt;
use gpui::TestAppContext;
use serde_json::json;

use super::Bridge;

const ONE: &str = "@a/one";
const TWO: &str = "@a/two";

fn kind(plugin: &'static str) -> WidgetKind {
    WidgetKind {
        plugin: plugin.into(),
        widget: "clock".into(),
        title: "钟".into(),
        maker: plugin.into(),
        icon: IconSource::Name("clock".into()),
        sizes: Vec::new(),
        standing: Standing::Ready,
        settings: true,
    }
}

struct World {
    bridge: Rc<Bridge>,
    host: Arc<dyn WindowHost>,
    saves: Rc<RefCell<Vec<Saved>>>,
}

fn world(on: bool, cx: &mut TestAppContext) -> World {
    let (bridge, _) = Bridge::new(true);
    let area = Pixels::new(0, 0, 1920, 1080);
    let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
    let eyes = Eyes {
        desks: Arc::new(move || vec![Desk { screen: screen.clone(), seen: Seen::Open }]),
        cursor: Rc::new(|| None),
        points: false,
        ..Eyes::default()
    };
    let mut saved = Saved::default();
    saved.settings.on = on;
    let frame = Frame::new(16.0, 16.0, 320.0, 176.0);
    saved.cards.add(ONE, "clock", Default::default(), frame).unwrap();
    let city = serde_json::from_value(json!("Paris")).unwrap();
    saved.cards.items[0].settings.insert("city".to_owned(), city);
    let saves: Rc<RefCell<Vec<Saved>>> = Rc::default();
    let kept = saves.clone();
    let host = cx.update(|cx| {
        bridge.keeps_desktop(eyes, move |proposal| kept.borrow_mut().push(proposal), cx);
        bridge.set_desktop(saved, cx);
        bridge.furnish_desktop(&[kind(ONE), kind(TWO)], cx);
        bridge.window_host(cx)
    });
    cx.run_until_parked();
    World { bridge, host, saves }
}

fn by(plugin: &str, press: bool) -> Caller {
    Caller::of(&Arc::from(plugin)).with_by_user(press)
}

fn answer<T>(cx: &mut TestAppContext, mut future: BoxFuture<'_, Result<T, Failure>>) -> Result<T, Failure> {
    if let Some(early) = future.as_mut().now_or_never() {
        return early;
    }
    cx.run_until_parked();
    future.now_or_never().expect("the desktop answers")
}

impl World {
    fn says(&self, yes: bool) -> Arc<std::sync::Mutex<Vec<String>>> {
        let asked: Arc<std::sync::Mutex<Vec<String>>> = Arc::default();
        let heard = asked.clone();
        self.bridge.desktop.borrow_mut().as_mut().unwrap().confirm = Arc::new(move |text, _, _| {
            heard.lock().unwrap().push(text.to_owned());
            yes
        });
        asked
    }

    fn count(&self, plugin: &str, cx: &mut TestAppContext) -> usize {
        let host = self.host.widget_host().unwrap();
        answer(cx, host.list_widgets(by(plugin, false), ())).unwrap().len()
    }
}

#[gpui::test]
fn adding_takes_a_press_and_only_reaches_the_callers_own_widgets(cx: &mut TestAppContext) {
    let world = world(true, cx);
    let host = world.host.widget_host().unwrap();
    let add = |plugin: &str, press: bool, widget: &str| host.add_widget(by(plugin, press), AddWidget::new(widget.into()));
    assert!(answer(cx, add(TWO, false, "clock")).unwrap_err().is(Failure::UNSUPPORTED));
    assert!(answer(cx, add(TWO, true, "other")).unwrap_err().is(Failure::NOT_FOUND));
    assert_eq!(world.count(TWO, cx), 0);
    let card = answer(cx, add(TWO, true, "clock")).unwrap();
    assert!(!card.configured);
    assert_eq!((world.count(ONE, cx), world.count(TWO, cx)), (1, 1));
    let saved = world.saves.borrow().last().cloned().expect("the new card is saved");
    assert_eq!(saved.cards.items.len(), 2);
}

#[gpui::test]
fn a_switched_off_desktop_refuses_to_add(cx: &mut TestAppContext) {
    let world = world(false, cx);
    let host = world.host.widget_host().unwrap();
    let refused = answer(cx, host.add_widget(by(TWO, true), AddWidget::new("clock".into())));
    assert!(refused.unwrap_err().is(Failure::NOT_READY));
    assert_eq!(world.count(TWO, cx), 0);
}

#[gpui::test]
fn a_yes_after_the_call_is_over_keeps_the_card(cx: &mut TestAppContext) {
    let world = world(true, cx);
    let host: &'static Arc<dyn WindowHost> = Box::leak(Box::new(world.host.clone()));
    let mut asking = host.widget_host().unwrap().remove_widget(by(ONE, true), RemoveWidget::new("desktop/1".into()));
    assert!((&mut asking).now_or_never().is_none());
    let waiting = Arc::new(std::sync::Mutex::new(Some(asking)));
    let caller = waiting.clone();
    world.bridge.desktop.borrow_mut().as_mut().unwrap().confirm = Arc::new(move |_, _, _| {
        drop(caller.lock().unwrap().take());
        true
    });
    cx.run_until_parked();
    assert!(waiting.lock().unwrap().is_none());
    assert_eq!(world.count(ONE, cx), 1);
}

#[gpui::test]
fn a_card_with_settings_only_leaves_when_the_user_agrees(cx: &mut TestAppContext) {
    let world = world(true, cx);
    let host = world.host.widget_host().unwrap();
    let remove = |plugin: &str, press: bool| host.remove_widget(by(plugin, press), RemoveWidget::new("desktop/1".into()));
    let asked = world.says(false);
    assert!(answer(cx, remove(TWO, true)).unwrap_err().is(Failure::NOT_FOUND));
    assert!(answer(cx, remove(ONE, false)).unwrap_err().is(Failure::UNSUPPORTED));
    assert!(asked.lock().unwrap().is_empty());
    assert!(answer(cx, remove(ONE, true)).unwrap_err().is(Failure::CANCELLED));
    assert_eq!(asked.lock().unwrap().len(), 1);
    assert_eq!(world.count(ONE, cx), 1);
    world.says(true);
    answer(cx, remove(ONE, true)).unwrap();
    assert_eq!(world.count(ONE, cx), 0);
    assert!(world.saves.borrow().last().unwrap().cards.items.is_empty());
}
