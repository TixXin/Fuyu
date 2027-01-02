use std::{path::PathBuf, rc::Rc};

use app_shell_core::{pages::layout::Step, wing::View};
use gpui::{AnyWindowHandle, Context, Window};

use super::{SideWing, Target, WingDeed};
use crate::Standing;

#[derive(PartialEq)]
pub(super) struct Source {
    window: AnyWindowHandle,
    opening: usize,
    visit: u64,
    view: View,
    page: Option<(Target, Standing)>,
    pages: Rc<[Target]>,
}

impl Source {
    pub(super) fn new(wing: &SideWing, window: &Window) -> Self {
        Self {
            window: window.window_handle(),
            opening: wing.openings,
            visit: wing.file_visit,
            view: wing.view.view(),
            page: wing.active().map(|page| (Target::of(page), page.standing)),
            pages: wing.pages.iter().map(Target::of).collect(),
        }
    }

    fn same_drawer(&self, wing: &SideWing, window: &Window) -> bool {
        wing.visible()
            && wing.drawer.visible()
            && wing.drawer.window() == Some(self.window)
            && window.window_handle() == self.window
            && wing.openings == self.opening
    }

    fn same_pages(&self, wing: &SideWing) -> bool {
        self.pages.len() == wing.pages.len()
            && self
                .pages
                .iter()
                .zip(&wing.pages)
                .all(|(before, now)| *before == Target::of(now))
    }

    pub(super) fn current_drawer(&self, wing: &SideWing, window: &Window) -> bool {
        self.same_drawer(wing, window) && *self == Self::new(wing, window)
    }

    pub(super) fn escape(&self, wing: &mut SideWing, window: &Window, cx: &mut Context<SideWing>) {
        if !self.current_drawer(wing, window) {
            return;
        }
        if self.view == View::Drawer
            && let Some((page, Standing::Ready)) = &self.page
            && (wing.seen_retired
                || wing.seen.as_ref() != Some(page)
                || wing.seen_window != Some(self.window)
                || wing.host.escape_from(&page.key, self.window, cx) != Some(false))
        {
            return;
        }
        wing.close(cx);
    }

    pub(super) fn settings(&self, wing: &mut SideWing, window: &Window, cx: &mut Context<SideWing>) {
        if self.same_drawer(wing, window) {
            wing.tell(WingDeed::SettingsWanted, cx);
        }
    }

    pub(super) fn turn_to(&self, digit: usize, wing: &mut SideWing, window: &Window, cx: &mut Context<SideWing>) {
        if self.same_drawer(wing, window)
            && self.same_pages(wing)
            && !wing.awaits_tray_arrival()
            && !wing.layers.is_open()
        {
            wing.go_to(digit, cx);
        }
    }

    pub(super) fn step(&self, step: Step, wing: &mut SideWing, window: &Window, cx: &mut Context<SideWing>) {
        if self.same_drawer(wing, window)
            && self.same_pages(wing)
            && !wing.awaits_tray_arrival()
            && !wing.layers.is_open()
        {
            wing.step(step, cx);
        }
    }
}

impl SideWing {
    pub(super) fn files_dropped(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let (Some(page), Some(window)) = (&self.seen, self.seen_window) else { return };
        if self.drawer.window() == Some(window) && self.file_target().as_ref() == Some(page)
            && self.host.takes_files(&page.key, cx)
        {
            self.host.files_dropped_from(&page.key, window, paths, cx);
        }
    }
}
