use std::path::PathBuf;

use app_shell_core::wing::View;
use gpui::{AnyWindowHandle, Context, Window};

use super::{SideWing, Target};
use crate::Standing;

#[derive(PartialEq)]
pub(super) struct Source {
    window: AnyWindowHandle,
    opening: usize,
    visit: u64,
    view: View,
    page: Option<(Target, Standing)>,
}

impl Source {
    pub(super) fn new(wing: &SideWing, window: &Window) -> Self {
        Self {
            window: window.window_handle(),
            opening: wing.openings,
            visit: wing.file_visit,
            view: wing.view.view(),
            page: wing.active().map(|page| (Target::of(page), page.standing)),
        }
    }

    pub(super) fn escape(&self, wing: &mut SideWing, window: &Window, cx: &mut Context<SideWing>) {
        if !wing.visible() || !wing.drawer.visible() || wing.drawer.window() != Some(self.window)
            || *self != Self::new(wing, window)
        {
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
