use app_kernel::{Plugin, Status};
use app_shell_ui::CenterEntry;
use fuyu_api::Point;
use gpui::{App, SharedString};

use super::{
    bridge::{At, Bridge},
    convert,
};

pub(super) const FRAME: (u32, u32) = (200, 26);

pub(super) fn entry(plugins: &[Plugin]) -> Option<CenterEntry> {
    let up = plugins.iter().filter(|plugin| !matches!(plugin.status, Status::Off { .. } | Status::Broken { .. }));
    up.flat_map(|plugin| {
        let points = plugin.manifest.iter().flat_map(|manifest| &manifest.points);
        points.filter(|point| point.kind == Point::Center).take(app_kernel::most(Point::Center)).map(|point| CenterEntry {
            key: convert::key(&plugin.id, &point.id),
            plugin: plugin.id.to_string().into(),
        })
    })
    .next()
}

impl Bridge {
    pub(super) fn center_now(&self, key: Option<&SharedString>, cx: &mut App) {
        let now = key.and_then(|key| At::of(Point::Center, key));
        let gone: Vec<At> = self.shown.borrow().iter()
            .filter(|at| at.surface.point == Point::Center && now.as_ref() != Some(at))
            .cloned()
            .collect();
        for at in &gone {
            self.surface_seen(at, false, cx);
        }
        if let Some(at) = now
            && !self.shown.borrow().contains(&at)
        {
            self.surface_seen(&at, true, cx);
        }
    }
}
