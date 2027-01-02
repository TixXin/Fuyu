use std::{cell::RefCell, rc::Rc, sync::Arc, time::Instant};

use app_kernel::Preferences;
use app_shell_core::{
    arbiter::banner::Room,
    wing::{Side, WingEdge, WingSettings},
};
use app_shell_ui::{Island, IslandRoute};
use futures::channel::mpsc::UnboundedSender;
use gpui::{App, AsyncApp, WindowHandle};
use serde_json::{Value, json};

use crate::{
    app::Event,
    page_program::{ForSettings, Slot},
    plugins::Bridge,
    tastes::{Tastes, WINGS},
};

#[derive(Debug, PartialEq)]
enum Step {
    Write(WingSettings),
    Done { resync: bool },
}

#[derive(Default)]
struct State {
    confirmed: WingSettings,
    pending: Option<WingSettings>,
    writing: bool,
}

impl State {
    fn begin(&mut self, settings: WingSettings) -> Option<WingSettings> {
        let cleaned = settings.cleaned();
        if self.writing {
            self.pending = Some(cleaned);
            return None;
        }
        if cleaned == self.confirmed {
            return None;
        }
        self.writing = true;
        Some(cleaned)
    }

    fn finish_step(&mut self, submitted: WingSettings, stored: WingSettings) -> Step {
        if let Some(pending) = self.pending.take()
            && pending != stored
        {
            return Step::Write(pending);
        }
        self.writing = false;
        if stored == submitted {
            self.confirmed = stored;
            Step::Done { resync: false }
        } else {
            self.confirmed = submitted;
            Step::Done { resync: true }
        }
    }

    fn receive(&mut self, latest: WingSettings) -> Option<WingSettings> {
        if self.writing || self.pending.is_some() || latest == self.confirmed {
            return None;
        }
        self.confirmed = latest.clone();
        Some(latest)
    }
}

#[derive(Clone, Default)]
pub struct WingSaves(Rc<RefCell<State>>);

fn patch_sides(kept: &Preferences, chosen: &WingSettings) -> WingSettings {
    let result = kept.edit(|parts| {
        let current = parts
            .get(WINGS)
            .and_then(|raw| serde_json::from_value::<WingSettings>(raw.clone()).ok())
            .unwrap_or_else(|| chosen.clone())
            .cleaned();
        let mut merged = current;
        for edge in WingEdge::BOTH {
            let from = chosen.side(edge);
            let on = merged.side(edge).on;
            *merged.side_mut(edge) = Side {
                on,
                ..from.clone()
            };
        }
        let raw = parts.entry(WINGS.to_owned()).or_insert_with(|| json!({}));
        if !raw.is_object() {
            *raw = serde_json::to_value(&merged).map_err(|e| e.to_string())?;
        } else if let Ok(Value::Object(fields)) = serde_json::to_value(&merged) {
            for key in ["left", "right"] {
                if let Some(Value::Object(side)) = fields.get(key) {
                    if let Some(target) = raw.get_mut(key).and_then(Value::as_object_mut) {
                        for field in ["along", "pinned", "last_page"] {
                            if let Some(value) = side.get(field) {
                                target.insert(field.to_owned(), value.clone());
                            }
                        }
                    } else {
                        raw[key] = Value::Object(side.clone());
                    }
                }
            }
        }
        Ok(())
    });
    if let Err(error) = result {
        log::warn!("wings were not kept: {error}");
    }
    kept.read::<WingSettings>(WINGS).0.cleaned()
}

impl WingSaves {
    fn save(
        &self,
        settings: WingSettings,
        kept: &Preferences,
        events: UnboundedSender<Event>,
        reload: Rc<dyn Fn(&mut App)>,
        cx: &mut App,
    ) {
        let Some(mut target) = self.0.borrow_mut().begin(settings) else { return };
        let state = Rc::clone(&self.0);
        let kept = kept.clone();
        cx.spawn(async move |cx| {
            let resync = loop {
                let submitted = target.clone();
                let writer = kept.clone();
                let stored = cx.background_executor().spawn(async move { patch_sides(&writer, &target) }).await;
                match state.borrow_mut().finish_step(submitted, stored) {
                    Step::Write(next) => target = next,
                    Step::Done { resync } => break resync,
                }
            };
            if resync {
                drop(events.unbounded_send(Event::Wings));
            } else {
                cx.update(|cx| reload(cx));
            }
        })
        .detach();
    }

    pub fn heard(&self, latest: WingSettings, bridge: &Bridge, cx: &mut App) -> bool {
        let Some(apply) = self.0.borrow_mut().receive(latest) else { return false };
        bridge.set_wings(apply, cx);
        true
    }
}

pub fn picks(bridge: &Bridge, tastes: &Tastes, cx: &AsyncApp) {
    cx.update(|cx| {
        bridge.set_plain(tastes.plain_plugins(), cx);
        bridge.set_paged(tastes.page_plugins(), cx);
    });
}

pub fn windows(bridge: &Bridge, tastes: &Tastes, settings: &app_shell_settings::Desk) -> Slot {
    let pages = Slot::default();
    settings.native_pages_ready(Arc::new(ForSettings(Arc::clone(&pages))));
    bridge.runs_native_pages_with(Arc::clone(&pages));
    let windows = tastes.windows();
    let dismissed = tastes.taskbar_dismissed();
    let flush = windows.clone();
    let flush_dismissed = dismissed.clone();
    bridge.flushes_windows(move || {
        flush.save();
        flush_dismissed.save();
    });
    bridge.keeps_windows(windows.read().unwrap_or_default(), move |put, cx| {
        let windows = windows.clone();
        windows.note(put);
        cx.background_executor().spawn(async move { windows.save() }).detach();
    });
    bridge.keeps_taskbar_dismissed(dismissed.read().unwrap_or_default(), move |set, cx| {
        let dismissed = dismissed.clone();
        dismissed.note(set);
        cx.background_executor().spawn(async move { dismissed.save() }).detach();
    });
    pages
}

pub fn interrupting(bridge: &Bridge, island: IslandRoute) {
    bridge.keeps_quiet_from(move |plugin, cx| {
        let asked = island.handle().update(cx, |island, _, _| {
            let desk = island.desk();
            !desk.is_quiet() && desk.room() != Room::Covered && desk.switches(plugin).interrupts
        });
        asked.unwrap_or(false)
    });
}

pub fn wings(
    bridge: &Rc<Bridge>,
    tastes: &Tastes,
    events: UnboundedSender<Event>,
    reload: impl Fn(&mut App) + 'static,
    cx: &mut AsyncApp,
) -> WingSaves {
    let initial = tastes.wings();
    let saves = WingSaves(Rc::new(RefCell::new(State {
        confirmed: initial.clone(),
        pending: None,
        writing: false,
    })));
    let kept = tastes.kept();
    let writer = saves.clone();
    let sync_events = events.clone();
    let presses = events.clone();
    let reload: Rc<dyn Fn(&mut App)> = Rc::new(reload);
    bridge.keeps_wings(
        move |settings, cx| writer.save(settings, &kept, sync_events.clone(), Rc::clone(&reload), cx),
        move |_| drop(events.unbounded_send(Event::ChooseWings)),
        move |plugin, command, input, _| drop(presses.unbounded_send(Event::WingPressed { plugin, command, input })),
    );
    cx.update(|cx| bridge.set_wings(initial, cx));
    saves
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use futures::channel::mpsc::unbounded;
    use gpui::TestAppContext;

    use super::*;

    #[test]
    fn in_flight_saves_ignore_echoes_and_coalesce_consecutive_wing_edits() {
        let mut state = State::default();
        let mut first = WingSettings::default();
        first.left.pinned = true;
        assert_eq!(state.begin(first.clone()), Some(first.clone()));
        assert_eq!(state.receive(first.clone()), None);

        let mut second = first.clone();
        second.right.last_page = Some("@a/one#main".into());
        assert_eq!(state.begin(second.clone()), None);
        assert_eq!(state.receive(first.clone()), None);
        assert_eq!(state.finish_step(first.clone(), first), Step::Write(second.clone()));
        assert_eq!(state.finish_step(second.clone(), second.clone()), Step::Done { resync: false });
        assert_eq!(state.receive(second.clone()), None);

        let mut external = second.clone();
        external.drawer_width = 460.0;
        assert_eq!(state.receive(external.clone()), Some(external.clone()));

        let mut pinned = external.clone();
        pinned.left.pinned = false;
        assert_eq!(state.begin(pinned.clone()), Some(pinned.clone()));
        let mut concurrent = pinned.clone();
        concurrent.right.on = true;
        concurrent.drawer_width = 500.0;
        assert_eq!(state.finish_step(pinned, concurrent.clone()), Step::Done { resync: true });
        assert_eq!(state.receive(concurrent.clone()), Some(concurrent));
    }

    #[gpui::test]
    fn consecutive_pin_and_page_changes_keep_settings_drawer_width_and_never_revert(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let (events, mut inbox) = unbounded();
        let tastes = Tastes::open(folder.path().join("settings.json"), events.clone());
        let mut initial = WingSettings::default();
        initial.left.on = true;
        initial.right.on = true;
        initial.drawer_width = 440.0;
        tastes.kept().set(WINGS, &initial).unwrap();
        let _ = inbox.try_recv();

        let (bridge, _) = Bridge::new(false);
        let reloads = Rc::new(Cell::new(0usize));
        let count = Rc::clone(&reloads);
        let saves = wings(&bridge, &tastes, events.clone(), move |_| count.set(count.get() + 1), &mut cx.to_async());

        let mut left_pinned = initial.clone();
        left_pinned.left.pinned = true;
        let mut right_switched = left_pinned.clone();
        right_switched.right.last_page = Some("@a/notes#main".into());
        let reload_cb: Rc<dyn Fn(&mut App)> = {
            let reloads = Rc::clone(&reloads);
            Rc::new(move |_| reloads.set(reloads.get() + 1))
        };

        cx.update(|cx| {
            saves.save(left_pinned.clone(), &tastes.kept(), events.clone(), Rc::clone(&reload_cb), cx);
            bridge.set_wings(right_switched.clone(), cx);
            saves.save(right_switched.clone(), &tastes.kept(), events.clone(), Rc::clone(&reload_cb), cx);
            assert!(!saves.heard(left_pinned, &bridge, cx));
        });
        cx.run_until_parked();
        while inbox.try_recv().is_ok() {
            let latest = tastes.wings();
            cx.update(|cx| {
                saves.heard(latest, &bridge, cx);
            });
        }
        let stored = tastes.wings();
        assert!(stored.left.pinned);
        assert_eq!(stored.right.last_page.as_deref(), Some("@a/notes#main"));
        assert_eq!(stored.drawer_width, 440.0);
        assert_eq!(reloads.get(), 1);
    }
}
