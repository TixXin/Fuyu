use std::ops::Deref;

use app_shell_settings::{Source, Target, widget_target::{Destination, Failure, Pending}};
use app_shell_ui::Island;
use futures::channel::mpsc::UnboundedSender;
use gpui::{App, Entity};

use super::{Bridge, Event, Settings};

pub(super) struct Host(Settings);

impl Deref for Host {
    type Target = Settings;

    fn deref(&self) -> &Settings {
        &self.0
    }
}

impl Host {
    pub(super) fn new(settings: Settings, bridge: &Bridge, events: UnboundedSender<Event>) -> Self {
        let desk = settings.desk();
        bridge.on_widget_settings(move |selection| {
            if let Some(openings) = desk.widget_targets() {
                let request = openings.begin(Destination::Fresh, selection);
                drop(events.unbounded_send(Event::WidgetSettings(Box::new(request))));
            }
        });
        Self(settings)
    }

    pub(super) fn show(&self, target: Target, cx: &mut App) {
        if let Some(openings) = self.desk().widget_targets() {
            openings.fresh(cx);
        }
        self.0.show(target, cx);
    }

    pub(super) fn show_without_island(&self, target: Target, cx: &mut App) {
        if let Some(openings) = self.desk().widget_targets() {
            openings.fresh(cx);
        }
        self.0.show_without_island(target, cx);
    }

    pub(super) fn show_fresh(&self, island: Option<Entity<Island>>, cx: &mut App) {
        if let Some(openings) = self.desk().widget_targets() {
            openings.fresh(cx);
        }
        self.0.show_fresh(island, cx);
    }

    pub(super) fn widget(&self, bridge: &Bridge, pending: Pending, cx: &mut App) {
        match bridge.deliver_widget(pending, cx) {
            Ok(Some(target)) => self.0.show(target, cx),
            Ok(None) | Err(Failure::Superseded) => {}
            Err(error) => log::debug!("widget settings request rejected: {error:?}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc, sync::{Arc, mpsc}};

    use app_kernel::{Patience, Preferences, Why};
    use app_kit::{Spec, Theme};
    use app_shell_core::{arbiter::desk::{Desk, Wishes}, board::layout::Setting, desktop::settings::Saved, settings::IslandSettings};
    use app_shell_native::{Desk as ScreenDesk, Pixels, Row, Screen, Seen};
    use app_shell_settings::{FreshSettings, widget_target::Opening};
    use app_shell_ui::{Room, desktop::Eyes};
    use futures::channel::mpsc::unbounded;
    use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};

    use super::*;
    use crate::offer::fake;

    #[gpui::test]
    fn a_widget_event_goes_to_the_new_consumer_or_opens_the_existing_plugin_route(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::new();
            world.fakes.script("clock", || fake::plain(&[], |message, out| {
                if let fuyu_api::Inbound::RenderWidget { id, .. } = message { out.done(*id, fake::page()); }
                Ok(())
            }));
            let points = r#"points = [{ kind = "widget/v2", id = "clock", title = { zh = "钟", en = "Clock" }, settings = true }]"#;
            world.install("@a/time", "clock", points).await;
            world.fakes.node.store(true, std::sync::atomic::Ordering::SeqCst);
            let folder = world.package("@a/zones", "1.0.0", "clock", &format!("runtime = \"node\"\n{points}"));
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
            world.kernel.install(folder, false, Patience::User).await.unwrap();
            world.up("@a/time").await;
            world.up("@a/zones").await;
            world
        });
        let (bridge, teller) = Bridge::new(false);
        let (events, mut inbox) = unbounded();
        let kept = Preferences::open(world.home.path().join("settings.json")).0;
        let mut saved = Saved::default();
        saved.settings.on = true;
        for plugin in ["@a/time", "@a/zones"] {
            saved.cards.add(plugin, "clock", Default::default(), Default::default()).unwrap();
        }
        for item in &mut saved.cards.items {
            item.click_through = true;
            item.revision = 8;
            item.settings.insert("seconds".into(), Setting::Flag(true));
        }
        let rows: Rc<RefCell<Vec<Row>>> = Rc::default();
        let settings = cx.update(|cx| {
            app_kit::install(Theme::new(&Spec::default()), cx);
            let area = Pixels::new(0, 0, 1920, 1080);
            let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
            let desks = Arc::new(move || vec![ScreenDesk { screen: screen.clone(), seen: Seen::Open }]);
            let capture = Rc::clone(&rows);
            let eyes = Eyes { desks, menu: Rc::new(move |items, _, _| *capture.borrow_mut() = items), cursor: Rc::new(|| None), points: false };
            bridge.keeps_desktop(eyes, |_| {}, cx);
            bridge.set_desktop(saved.clone(), cx);
            Host::new(Settings::new(kept, cx), &bridge, events)
        });
        let host = bridge.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(host, IslandSettings::default(), Desk::new(Wishes::default(), []), Room { width: 1000.0, height: 700.0 })
        });
        cx.update(|cx| bridge.feed(island, cx));
        teller.ready(world.kernel.clone());
        cx.run_until_parked();
        let desk = settings.desk();
        desk.ready(world.kernel.clone());
        let openings = desk.widget_targets().unwrap();
        let (send, heard) = mpsc::channel();
        let _classic = openings.subscribe(Destination::Classic, |_, _| panic!("wrong window"));
        let fresh = openings.subscribe(Destination::Fresh, move |opening, cx| {
            let (mut request, status) = match opening {
                Opening::Widget(request) => (request, Ok(())),
                Opening::Conflict(request) => (request, Err(Failure::Conflict)),
                Opening::Invalid(error) => return send.send(Err(error)).unwrap(),
                _ => panic!("expected a widget"),
            };
            assert_eq!(request.target().settings["seconds"], Setting::Flag(true));
            let current = request.refresh(cx).unwrap();
            assert_eq!(current.settings["seconds"], Setting::Flag(current.revision == 8));
            send.send(Ok((current.identity.sdk_instance.clone(), status, current.revision))).unwrap();
        });
        let cards: Vec<_> = cx.windows().into_iter().filter(|w| *w != island.into()).collect();
        assert_eq!(cards.len(), 2);
        let mut click = |id: &str, cx: &mut TestAppContext| {
            let row = cards.iter().find_map(|window| {
                let mut pane = VisualTestContext::from_window(*window, cx);
                pane.run_until_parked();
                pane.simulate_mouse_down(point(px(80.0), px(80.0)), MouseButton::Right, Modifiers::default());
                let menu = rows.take();
                let marker = format!("#{id} ");
                menu.iter().find(|r| matches!(r, Row::Command { label, .. } if label.contains(&marker)))?;
                menu.into_iter().find_map(|row| match row {
                    Row::Command { id, label, enabled: true, .. } if label == "组件设置" => Some(id),
                    _ => None,
                })
            }).unwrap();
            assert!(cx.update(|cx| bridge.desktop_picked(&row, cx)));
            cx.run_until_parked();
            let Event::WidgetSettings(pending) = inbox.try_recv().unwrap() else { panic!("missing widget event") };
            *pending
        };
        let others = |cx: &mut TestAppContext| cx.windows().into_iter().filter(|w| !cards.contains(w)).collect::<Vec<_>>();
        let deliver = |pending, cx: &mut TestAppContext| {
            cx.update(|cx| settings.widget(&bridge, pending, cx));
            cx.run_until_parked();
        };
        for id in ["1", "2"] {
            deliver(click(id, cx), cx);
            assert_eq!(heard.try_recv().unwrap(), Ok((format!("desktop/{id}"), Ok(()), 8)));
        }
        let stale = click("2", cx);
        saved.cards.items[1].revision = 9;
        saved.cards.items[1].settings.insert("seconds".into(), Setting::Flag(false));
        cx.update(|cx| bridge.set_desktop(saved, cx));
        deliver(stale, cx);
        assert_eq!(heard.try_recv().unwrap(), Ok(("desktop/2".into(), Err(Failure::Conflict), 9)));
        let disabled = click("1", cx);
        runtime.block_on(world.kernel.turn_off("@a/time", Why::User)).unwrap();
        deliver(disabled, cx);
        assert_eq!(heard.try_recv().unwrap(), Err(Failure::Unavailable));
        assert_eq!(others(cx), [island.into()]);
        drop(fresh);
        deliver(click("2", cx), cx);
        let windows = others(cx);
        assert_eq!(windows.len(), 2);
        let old = windows.into_iter().find_map(|window| window.downcast::<FreshSettings>()).unwrap();
        let until_close = openings.subscribe(Destination::Fresh, |_, _| panic!("window closed"));
        let late = click("2", cx);
        old.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        drop(until_close);
        let (send, received) = mpsc::channel();
        let _again = openings.subscribe(Destination::Fresh, move |opening, _| {
            let Opening::Fresh = opening else { panic!("unexpected widget on reopen") };
            send.send(()).unwrap();
        });
        deliver(late, cx);
        assert_eq!(others(cx), [island.into()]);
        let plain = Target::Plugin("@a/zones".into());
        cx.update(|cx| settings.show(plain, cx));
        cx.run_until_parked();
        assert_eq!(received.try_recv(), Ok(()));
        let new = cx.windows().into_iter().find_map(|window| window.downcast::<FreshSettings>()).unwrap();
        assert_ne!(old.window_id(), new.window_id());
        runtime.block_on(world.kernel.close());
    }
}
