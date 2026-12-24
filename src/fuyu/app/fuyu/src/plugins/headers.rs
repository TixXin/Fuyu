use std::collections::HashSet;

use app_kernel::{Plugin, Status};
use app_shell_ui::HeaderEntry;
use fuyu_api::{Point, PointEntry};
use gpui::{AnyElement, App, IntoElement, ParentElement, SharedString, div};
use serde_json::Value;

use super::{
    bridge::{At, Bridge},
    convert,
};

pub(super) const ROW: u32 = 34;

fn of_header(key: &str) -> Option<At> {
    let (plugin, id) = key.split_once('#')?;
    Some(At::new(plugin, Point::Header, id))
}

fn points(plugin: &Plugin, kind: Point) -> impl Iterator<Item = &PointEntry> {
    plugin.manifest.iter().flat_map(|manifest| &manifest.points).filter(move |point| point.kind == kind)
}

fn pages_of<'a>(plugins: &'a [Plugin], short: &'a str) -> impl Iterator<Item = SharedString> + 'a {
    let named = move |plugin: &&Plugin| !matches!(plugin.status, Status::Off { .. }) && plugin.id.rsplit('/').next() == Some(short);
    plugins.iter().filter(named).flat_map(|plugin| points(plugin, Point::IslandPage).map(|point| convert::key(&plugin.id, &point.id)))
}

fn only_on(point: &PointEntry, plugins: &[Plugin]) -> Option<Vec<SharedString>> {
    let Some(said) = point.extra.get("pages") else { return Some(Vec::new()) };
    let names = said.as_array()?;
    let found: Vec<_> = names.iter().filter_map(Value::as_str).flat_map(|name| pages_of(plugins, name)).collect();
    (names.is_empty() || !found.is_empty()).then_some(found)
}

pub(super) fn entries(plugins: &[Plugin]) -> Vec<HeaderEntry> {
    let up = plugins.iter().filter(|plugin| !matches!(plugin.status, Status::Off { .. } | Status::Broken { .. }));
    up.flat_map(|plugin| {
        points(plugin, Point::Header).filter_map(|point| {
            Some(HeaderEntry { key: convert::key(&plugin.id, &point.id), plugin: plugin.id.to_string().into(), pages: only_on(point, plugins)? })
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
