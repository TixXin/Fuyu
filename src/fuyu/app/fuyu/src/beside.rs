use std::{rc::Rc, time::Instant};

use app_shell_ui::Island;
use futures::channel::mpsc::UnboundedSender;
use gpui::{AsyncApp, WindowHandle};

use crate::{app::Event, plugins::Bridge, tastes::Tastes};

pub fn windows(bridge: &Bridge, tastes: &Tastes) {
    let windows = tastes.windows();
    bridge.keeps_windows(windows.read().unwrap_or_default(), move |put, cx| {
        let windows = windows.clone();
        windows.note(put);
        cx.background_executor().spawn(async move { windows.save() }).detach();
    });
}

pub fn wings(bridge: &Rc<Bridge>, tastes: &Tastes, events: UnboundedSender<Event>, cx: &mut AsyncApp) {
    let wings = tastes.wings_kept();
    bridge.keeps_wings(
        move |settings, cx| {
            let wings = wings.clone();
            wings.note(settings);
            cx.background_executor().spawn(async move { wings.save() }).detach();
        },
        move |_| drop(events.unbounded_send(Event::ChooseWings)),
    );
    cx.update(|cx| bridge.set_wings(tastes.wings(), cx));
}

pub fn follow(bridge: &Bridge, island: WindowHandle<Island>, cx: &mut AsyncApp) {
    let sides = bridge.wing_sides();
    drop(island.update(cx, |island, _, cx| island.set_sides(sides, cx)));
}

pub fn look(bridge: &Bridge, island: WindowHandle<Island>, begun: Instant, cx: &mut AsyncApp) {
    let Ok((edge, never)) = island.update(cx, |island, _, _| island.beside_wings()) else { return };
    if cx.update(|cx| bridge.look_at_wings(edge, &never, begun.elapsed(), cx)) {
        follow(bridge, island, cx);
    }
}
