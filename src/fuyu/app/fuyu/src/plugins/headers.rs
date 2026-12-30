use std::collections::HashSet;

use app_kernel::{Plugin, Status};
use app_shell_ui::HeaderEntry;
use fuyu_api::{Point, PointEntry};
use gpui::{AnyElement, App, IntoElement, ParentElement, SharedString, div};

use super::{
    bridge::{At, Bridge},
    convert,
    home::ADJUST,
};

mod targets;

pub(super) const ROW: u32 = 34;

fn of_header(key: &str) -> Option<At> {
    At::of(Point::Header, key).filter(|_| key != ADJUST)
}

fn points(plugin: &Plugin, kind: Point) -> impl Iterator<Item = &PointEntry> {
    plugin.manifest.iter().flat_map(|manifest| &manifest.points).filter(move |point| point.kind == kind)
}

pub(super) fn entries(plugins: &[Plugin]) -> Vec<HeaderEntry> {
    let up = plugins.iter().filter(|plugin| !matches!(plugin.status, Status::Off { .. } | Status::Broken { .. }));
    up.flat_map(|plugin| {
        points(plugin, Point::Header).filter_map(|point| {
            Some(HeaderEntry {
                key: convert::key(&plugin.id, &point.id),
                plugin: plugin.id.to_string().into(),
                pages: targets::only_on(point, plugins)?,
            })
        })
    })
    .collect()
}

impl Bridge {
    pub(super) fn header_view(&self, entry: &HeaderEntry) -> AnyElement {
        let inside = of_header(&entry.key).and_then(|at| self.element(&at));
        div().children(inside).into_any_element()
    }

    pub(super) fn headers_now(&self, keys: &[SharedString], cx: &mut App) {
        let now: HashSet<At> = keys.iter().filter_map(|key| of_header(key)).collect();
        let before: HashSet<At> = self.shown.borrow().iter().filter(|at| at.surface.point == Point::Header).cloned().collect();
        for gone in before.difference(&now) {
            self.surface_seen(gone, false, cx);
        }
        for come in now.difference(&before) {
            self.surface_seen(come, true, cx);
        }
    }
}
