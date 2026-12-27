use std::{rc::Rc, sync::Arc};

use app_shell_core::desktop::{edit::merge, settings::Saved};
use app_shell_settings::{DesktopSave, Source};
use app_shell_ui::desktop::Desktop;
use gpui::{App, Entity};

use super::Bridge;

pub(super) enum Write {
    Source(Arc<dyn Source>),
    Callback(Rc<dyn Fn(Saved)>),
}

#[derive(Default)]
pub(super) struct State {
    confirmed: Option<Saved>,
    writing: bool,
    failed_layout: Option<Saved>,
}

impl State {
    pub(super) fn receive(&mut self, saved: &Saved) -> bool {
        if self.writing || self.confirmed.as_ref() == Some(saved) {
            return false;
        }
        self.confirmed = Some(saved.clone());
        self.failed_layout = None;
        true
    }

    fn begin(&mut self, proposed: &Saved) -> Option<Saved> {
        let original = self.confirmed.as_ref()?;
        if self.writing || original == proposed || self.failed_layout.as_ref() == Some(proposed) {
            return None;
        }
        self.writing = true;
        self.failed_layout = None;
        Some(original.clone())
    }

    fn finish(
        &mut self,
        submitted: &Saved,
        visible: &Saved,
        latest: Saved,
        result: Result<DesktopSave, String>,
    ) -> Saved {
        self.writing = false;
        let original = self.confirmed.replace(latest.clone());
        let base = match result {
            Ok(DesktopSave::Saved | DesktopSave::Unchanged) => submitted,
            Ok(DesktopSave::Conflict) => {
                log::warn!("desktop: a concurrent edit took precedence");
                submitted
            }
            Err(_) => original.as_ref().unwrap_or(submitted),
        };
        if visible == submitted {
            return latest;
        }
        match merge(base, &latest, visible) {
            Ok(merged) => {
                if merged.conflict {
                    log::warn!("desktop: a pending edit conflicted with the latest settings");
                }
                merged.desktop
            }
            Err(error) => {
                log::warn!("desktop: could not apply pending changes: {error}");
                latest
            }
        }
    }
}

fn snapshot(desktop: &Entity<Desktop>, cx: &App) -> Saved {
    let now = desktop.read(cx);
    Saved { settings: now.settings(), cards: now.cards().clone() }
}

impl Bridge {
    pub(in super::super) fn save_desktop(&self, desktop: &Entity<Desktop>, cx: &mut App) {
        let (original, proposed, store) = {
            let mut desks = self.desktop.borrow_mut();
            let Some(desk) = desks.as_mut() else { return };
            if desk.state.writing {
                return;
            }
            let proposed = snapshot(desktop, cx);
            let source = match &desk.write {
                Write::Source(source) => Arc::clone(source),
                Write::Callback(save) => {
                    let save = Rc::clone(save);
                    drop(desks);
                    return save(proposed);
                }
            };
            let Some(original) = desk.state.begin(&proposed) else { return };
            (original, proposed, source)
        };
        let task = cx.background_executor().spawn(async move {
            let result = store.set_desktop_from(&original, &proposed)
                .inspect_err(|error| log::warn!("desktop was not saved: {error}"));
            (proposed, result)
        });
        let (me, desktop) = (self.me.clone(), desktop.clone());
        cx.spawn(async move |cx| {
            let (submitted, result) = task.await;
            let Some(bridge) = me.upgrade() else { return };
            cx.update(|cx| bridge.desktop_saved(&desktop, &submitted, result, cx));
        })
        .detach();
    }

    fn desktop_saved(
        &self,
        desktop: &Entity<Desktop>,
        submitted: &Saved,
        result: Result<DesktopSave, String>,
        cx: &mut App,
    ) {
        let (show, pending, failed) = {
            let mut desk = self.desktop.borrow_mut();
            let Some(desk) = desk.as_mut() else { return };
            if desk.desktop.entity_id() != desktop.entity_id() {
                return;
            }
            let Write::Source(source) = &desk.write else { return };
            let (latest, trouble) = source.desktop();
            let failed = result.is_err() || trouble.is_some();
            let show = if let Some(error) = trouble {
                log::warn!("desktop could not be fully read: {error}");
                desk.state.writing = false;
                let Some(confirmed) = desk.state.confirmed.clone() else { return };
                confirmed
            } else {
                desk.state.finish(submitted, &snapshot(desktop, cx), latest, result)
            };
            let pending = desk.state.confirmed.as_ref() != Some(&show);
            (show, pending, failed)
        };
        self.show_desktop(desktop, show, cx);
        if pending {
            self.save_desktop(desktop, cx);
        } else if failed {
            if let Some(desk) = self.desktop.borrow_mut().as_mut() {
                desk.state.failed_layout = Some(snapshot(desktop, cx));
            }
        } else {
            self.first_cards(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use app_kernel::Preferences;
    use app_shell_core::{
        board::layout::Setting,
        desktop::{frame::Frame, ground::Home},
    };
    use app_shell_settings::Desk;
    use app_shell_ui::desktop::Eyes;
    use gpui::TestAppContext;
    use serde_json::Value;

    use super::*;

    fn pair() -> Saved {
        let mut saved = Saved::default();
        for x in [16.0, 256.0] {
            saved.cards.add("p", "clock", Home::default(), Frame::new(x, 16.0, 208.0, 144.0)).unwrap();
        }
        saved.cards.items[0].click_through = true;
        saved
    }

    #[gpui::test]
    fn queued_drags_and_plugin_changes_follow_the_stored_base_without_replaying_echoes(cx: &mut TestAppContext) {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings.json");
        let kept = Preferences::open(path.clone()).0;
        let source = Arc::new(Desk::new(kept));
        let before = pair();
        source.set_desktop(&before).unwrap();
        let (bridge, _) = Bridge::new(false);
        cx.update(|cx| {
            let eyes = Eyes { points: false, ..Eyes::default() };
            bridge.keeps_desktop_from(eyes, source.clone(), cx);
            bridge.set_desktop(before.clone(), cx);
        });
        let mut switched = before.clone();
        switched.cards.set_click_through("1", false);
        assert_eq!(source.set_desktop_from(&before, &switched), Ok(DesktopSave::Saved));
        let desktop = bridge.desktop().unwrap();
        cx.update(|cx| {
            for x in [320.0, 352.0, 400.0] {
                let mut cards = desktop.read(cx).cards().clone();
                cards.items[1].frame.left = x;
                desktop.update(cx, |d, cx| d.set(d.settings(), cards, cx));
                bridge.save_desktop(&desktop, cx);
            }
            let patch = |name: &str| BTreeMap::from([("city".to_owned(), Value::from(name))]);
            bridge.update_widget("p", "desktop/2", 0, patch("Oslo"), cx);
            bridge.update_widget("p", "desktop/2", 0, patch("Paris"), cx);
            bridge.set_desktop(switched.clone(), cx);
            assert_eq!(snapshot(&desktop, cx).cards.items[1].frame.left, 400.0);
        });
        cx.run_until_parked();
        let mut expected = switched;
        expected.cards.items[1].frame.left = 400.0;
        expected.cards.items[1].revision = 1;
        expected.cards.items[1].settings.insert("city".into(), Setting::Text("Oslo".into()));
        assert_eq!(cx.update(|cx| snapshot(&desktop, cx)), expected);
        assert_eq!(Desk::new(Preferences::open(path.clone()).0).desktop().0, expected);

        let mut winner = expected.clone();
        winner.cards.items[1].revision = 2;
        winner.cards.items[1].settings.insert("city".into(), Setting::Text("Rome".into()));
        assert_eq!(source.set_desktop_from(&expected, &winner), Ok(DesktopSave::Saved));
        cx.update(|cx| {
            let patch = BTreeMap::from([("city".to_owned(), Value::from("Paris"))]);
            bridge.update_widget("p", "desktop/2", 1, patch, cx);
        });
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| snapshot(&desktop, cx)), winner);
        assert_eq!(Desk::new(Preferences::open(path).0).desktop().0, winner);
    }

    #[test]
    fn a_save_only_advances_the_base_when_confirmed_and_can_move_back_to_the_start() {
        let mut state = State::default();
        let before = pair();
        state.receive(&before);
        let mut first = before.clone();
        first.cards.items[1].frame.left = 512.0;
        assert_eq!(state.begin(&first), Some(before.clone()));
        assert!(!state.receive(&first));
        assert_eq!(state.begin(&before), None);
        let next = state.finish(&first, &before, first.clone(), Ok(DesktopSave::Saved));
        assert_eq!(next, before);
        assert_eq!(state.begin(&next), Some(first));
        let shown = state.finish(&next, &next, next.clone(), Ok(DesktopSave::Unchanged));
        assert_eq!(shown, before);
        assert_eq!(state.begin(&shown), None);
    }

    #[test]
    fn a_conflict_drops_the_losing_drag_but_keeps_an_independent_pending_change() {
        let mut state = State::default();
        let before = pair();
        state.receive(&before);
        let mut submitted = before.clone();
        submitted.cards.items[1].frame.left = 320.0;
        assert_eq!(state.begin(&submitted), Some(before.clone()));
        let mut visible = submitted.clone();
        visible.cards.items[1].frame.left = 384.0;
        visible.cards.items[0].click_through = false;
        let mut latest = before;
        latest.cards.items[1].frame.left = 448.0;
        let show = state.finish(&submitted, &visible, latest.clone(), Ok(DesktopSave::Conflict));
        assert_eq!(show.cards.items[1].frame.left, 448.0);
        assert!(!show.cards.items[0].click_through);
        assert_eq!(state.begin(&show), Some(latest));
    }

    #[test]
    fn a_write_error_restores_the_stored_revision_and_the_next_drag_can_still_save() {
        let mut state = State::default();
        let before = pair();
        state.receive(&before);
        let mut submitted = before.clone();
        submitted.cards.items[0].revision = 1;
        assert_eq!(state.begin(&submitted), Some(before.clone()));
        let shown = state.finish(&submitted, &submitted, before.clone(), Err("disk full".into()));
        assert_eq!(shown, before);
        let mut drag = shown;
        drag.cards.items[1].frame.left = 480.0;
        assert_eq!(state.begin(&drag), Some(before.clone()));
        let mut newer = drag.clone();
        newer.cards.items[1].frame.left = 560.0;
        let shown = state.finish(&drag, &newer, before.clone(), Err("disk full".into()));
        assert_eq!(shown, newer);
        assert_eq!(state.begin(&shown), Some(before));
    }
}
