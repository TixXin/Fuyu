use std::rc::{Rc, Weak};

use gpui::{AnyWindowHandle, App, Context, SharedString};

use super::{Arrival, PageEntry, SideWing, Target};
use crate::Standing;

pub(super) enum Tray {
    Waiting(Rc<()>),
    Withdrawn,
}

impl Arrival {
    pub(super) fn stuck_in_tray(&self, pages: &[PageEntry]) -> bool {
        matches!(self.tray, Some(Tray::Waiting(_)))
            && pages.iter().any(|page| page.key == self.target.key && page.standing == Standing::Stuck)
    }
}

impl SideWing {
    pub fn open_tray_page(
        &mut self,
        entry: &PageEntry,
        reported: Option<AnyWindowHandle>,
        turn: Rc<()>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(page) = self.pages.iter().find(|page| page.key == entry.key) else { return false };
        if !self.visible() || entry.standing == Standing::Stuck
            || page.plugin != entry.plugin || page.standing == Standing::Stuck
        {
            return false;
        }
        let seen = self.seen.as_ref() == Some(&Target::of(page));
        let displayed = seen && !self.seen_retired && self.drawer.visible()
            && self.drawer.window() == reported && page.standing == Standing::Ready;
        if !self.begin_arrival(&entry.key, true) {
            return false;
        }
        if !displayed && let Some(arrival) = &mut self.arrival {
            self.seen_retired |= seen;
            arrival.tray = Some(Tray::Waiting(turn));
        }
        self.select_page(&entry.key, cx);
        true
    }

    pub fn check_tray_page(
        &mut self,
        report: Option<(&SharedString, AnyWindowHandle)>,
        current: impl FnOnce(Weak<()>, &PageEntry, &App) -> bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(arrival) = &self.arrival else { return true };
        let Some(tray) = &arrival.tray else { return true };
        if let Some((key, window)) = report
            && (self.seen_retired || self.drawer.window() != Some(window) || arrival.target.key != *key
                || self.seen.as_ref() != Some(&arrival.target))
        {
            return false;
        }
        let Tray::Waiting(turn) = tray else {
            if report.is_some() {
                self.seen = None;
            }
            return false;
        };
        let valid = self.is_open() && self.visible()
            && (report.is_none() || self.showing().is_some_and(|(page, _)| page == *arrival.target))
            && self.active().is_some_and(|entry| {
                Target::of(entry) == *arrival.target && entry.standing != Standing::Stuck
                    && current(Rc::downgrade(turn), entry, cx)
            });
        if !valid {
            if report.is_some() {
                self.seen = None;
            }
            if let Some(arrival) = self.arrival.take() {
                self.restore_arrival(arrival);
                self.sync(cx);
            }
        } else if report.is_some() && let Some(arrival) = &mut self.arrival {
            arrival.tray = None;
        }
        valid
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use app_shell_core::{place::Rect, wing::{WingEdge, WingSettings}};
    use gpui::{AnyElement, AppContext, IntoElement, Pixels, Size, TestAppContext, WeakEntity, Window, div};

    use super::*;
    use crate::wing::{Ground, Seen, WingDeed, WingHost};

    #[derive(Default)]
    struct Counts {
        cancel: Cell<usize>,
        visible: Cell<usize>,
        keyboard: Cell<usize>,
    }

    struct Host {
        wing: WeakEntity<SideWing>,
        allow: Rc<Cell<bool>>,
        counts: Rc<Counts>,
    }

    impl WingHost for Host {
        fn page(&self, _: &PageEntry, _: Size<Pixels>, _: &mut Window, _: &mut App) -> AnyElement {
            div().into_any_element()
        }

        fn seen(&self, key: &SharedString, size: Option<Size<Pixels>>, window: &mut Window, cx: &mut App) {
            if size.is_none() {
                return;
            }
            self.wing.update(cx, |wing, cx| {
                let target = wing.arrival.as_ref().unwrap().target.clone();
                let report = Some((key, window.window_handle()));
                let accepted = wing.check_tray_page(report, |_, _, _| self.allow.get(), cx);
                let count = if accepted { &self.counts.visible } else { &self.counts.cancel };
                count.set(count.get() + 1);
                for _ in 0..2 {
                    if wing.finish_frame(&target, false) {
                        self.counts.keyboard.set(self.counts.keyboard.get() + 1);
                    }
                }
            }).unwrap();
        }

        fn told(&self, _: WingEdge, _: WingDeed, _: &mut App) {}
    }

    fn page(key: &'static str) -> PageEntry {
        PageEntry {
            key: key.into(),
            plugin: "@a/one".into(),
            title: "同名".into(),
            icon: "house".into(),
            rank: None,
            height: None,
            takes_files: false,
            standing: Standing::Ready,
        }
    }

    #[gpui::test]
    fn only_the_current_confirmed_user_choice_can_ask_for_the_keyboard(cx: &mut TestAppContext) {
        let counts = Rc::<Counts>::default();
        let allow = Rc::new(Cell::new(false));
        let a = page("@a/one#a");
        let b = page("@a/one#b");
        let wing = cx.update(|cx| {
            app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
            cx.new(|cx| {
                let host = Rc::new(Host { wing: cx.weak_entity(), allow: allow.clone(), counts: counts.clone() });
                let eyes = Rc::new(|| {
                    let frame = Rect::new(0, 0, 1440, 900);
                    Seen { screens: vec![Ground { frame, work: frame, scale: 1.0 }], ..Seen::default() }
                });
                let mut wing = SideWing::seeing(eyes, WingEdge::Left, host, cx);
                let mut settings = WingSettings::default();
                settings.left.on = true;
                wing.set_pages(vec![a.clone(), b.clone()], Vec::new(), cx);
                wing.set_settings(settings, true, cx);
                wing
            })
        });
        cx.run_until_parked();
        cx.update(|cx| wing.update(cx, |wing, cx| {
            assert!(wing.open_tray_page(&a, None, Rc::new(()), cx));
            let target = wing.arrival.as_ref().unwrap().target.clone();
            assert!(!wing.finish_frame(&target, false));
        }));
        cx.run_until_parked();
        assert_eq!(counts.cancel.get(), 1);
        assert_eq!(counts.visible.get(), 0);
        assert_eq!(counts.keyboard.get(), 0);
        assert!(cx.read(|cx| {
            let wing = wing.read(cx);
            !wing.is_open() && wing.seen.is_none() && !wing.wants_keyboard && wing.loan.is_none()
        }));
        allow.set(true);
        cx.update(|cx| wing.update(cx, |wing, cx| {
            assert!(wing.open_tray_page(&a, None, Rc::new(()), cx));
            let old = wing.arrival.as_ref().unwrap().target.clone();
            assert!(wing.open_tray_page(&b, None, Rc::new(()), cx));
            assert!(wing.open_tray_page(&a, None, Rc::new(()), cx));
            wing.open_page(&a.key, false, cx);
            assert!(!wing.finish_frame(&old, false));
        }));
        cx.run_until_parked();
        let expected = usize::from(!cfg!(target_os = "macos"));
        assert_eq!(counts.cancel.get(), 1);
        assert_eq!(counts.visible.get(), 1);
        assert_eq!(counts.keyboard.get(), expected);
        cx.update(|cx| wing.update(cx, |wing, cx| wing.open_page(&b.key, false, cx)));
        cx.run_until_parked();
        assert_eq!(counts.visible.get(), 2);
        assert_eq!(counts.keyboard.get(), expected);
    }
}
