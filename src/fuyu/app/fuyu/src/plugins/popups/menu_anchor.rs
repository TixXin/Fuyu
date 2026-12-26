use std::sync::Arc;

use app_kernel::{Plugin, Status};
use app_shell_core::{place::Rect, popup::{Anchor, below_menu_item}};
use app_shell_native::{Pixels, screens};
use app_shell_ui::Popup;
use fuyu_api::{Failure, Manifest};
use fuyu_contracts_island::{WindowInfo, WindowKind};
use gpui::Context;

use super::{At, Bridge, missing};

pub(super) struct Click<'a> {
    owner: &'a Arc<Manifest>,
    rect: Option<Pixels>,
}

#[cfg(target_os = "macos")]
impl Bridge {
    pub(crate) fn press_menu_popup(
        &self, owner: &Arc<Manifest>, window: &str, rect: Option<Pixels>, cx: &mut gpui::App,
    ) {
        let click = Click { owner, rect };
        let request = super::OpenInstance { window: window.to_owned(), instance: None, at: None };
        if let Err(error) = self.show_window_from(&owner.id, request, true, Some(click), cx)
            && !error.is(Failure::NOT_FOUND)
        {
            self.refused(&At::new(&owner.id, fuyu_api::Point::Window, window), error);
        }
    }
}

fn rect(area: Pixels) -> Rect {
    Rect::new(area.left, area.top, area.width(), area.height())
}

impl Click<'_> {
    pub(super) fn check(&self, plugin: &Plugin) -> Result<(), Failure> {
        if plugin.id.as_ref() != self.owner.id || !matches!(plugin.status, Status::Idle | Status::Running)
            || !plugin.manifest.as_ref().is_some_and(|current| Arc::ptr_eq(current, self.owner))
        {
            return Err(missing());
        }
        Ok(())
    }

    pub(super) fn position(self, bridge: &Bridge, at: &At, info: &mut WindowInfo) -> Option<Anchor> {
        let item = rect(self.rect?);
        if info.kind != WindowKind::Popup || bridge.places.put.borrow().contains_key(&at.name()) {
            return None;
        }
        let size = (info.bounds.width, info.bounds.height);
        let frame = screens().into_iter().find_map(|screen| {
            below_menu_item(item, rect(screen.area), rect(screen.work), screen.notch.map(rect), size)
        })?;
        info.bounds.width = frame.width as u32;
        info.bounds.height = frame.height as u32;
        Some(Anchor::At((frame.left, frame.top)))
    }
}

pub(super) fn press(popup: &mut Popup, once: Option<Anchor>, usual: Anchor, cx: &mut Context<Popup>) {
    let Some(anchor) = once else { return popup.press(cx) };
    popup.aim_from(anchor);
    popup.press(cx);
    popup.aim_from(usual);
}

#[cfg(test)]
mod tests {
    use app_kernel::Source;
    use fuyu_api::{PluginRuntime, Point, PointEntry, Words};
    use serde_json::json;

    use super::*;

    fn owner() -> Arc<Manifest> {
        let mut popup = PointEntry::new(Point::Window, "note".into(), Words::default());
        popup.extra.insert("window".into(), json!("popup"));
        let manifest = Manifest::new("@a/one".into(), "1.0.0".into(), "MIT".into(), Words::default(), Words::default(), String::new());
        Arc::new(manifest.with_points(vec![popup]))
    }

    #[test]
    fn only_the_same_active_package_can_receive_the_click_at_window_creation() {
        let original = owner();
        let click = Click { owner: &original, rect: None };
        let mut plugin = Plugin {
            id: original.id.as_str().into(), runtime: PluginRuntime::Rust, version: original.version.clone(),
            official: false, source: Source::File, since: 1, manifest: Some(original.clone()),
            folder: Default::default(), status: Status::Idle, slowed: false,
        };
        assert!(click.check(&plugin).is_ok());
        plugin.status = Status::Updating;
        assert!(click.check(&plugin).is_err());
        plugin.status = Status::Off { why: None };
        assert!(click.check(&plugin).is_err());
        plugin.status = Status::Running;
        plugin.manifest = Some(owner());
        assert!(click.check(&plugin).is_err());
        plugin.manifest = Some(original.clone());
        plugin.id = "@b/two".into();
        assert!(click.check(&plugin).is_err());
    }

    #[test]
    fn a_saved_pin_and_a_missing_item_leave_the_declared_size_and_placement_alone() {
        let owner = owner();
        let at = At::new(&owner.id, Point::Window, "note");
        let (bridge, _teller) = Bridge::new(true);
        let mut info = WindowInfo::declared(&owner.points[0], "note".into(), "en", 300, 240).unwrap();
        let before = info.clone();
        let click = Click { owner: &owner, rect: None };
        assert_eq!(click.position(&bridge, &at, &mut info), None);
        bridge.keeps_windows([(at.name(), (90, 130))].into(), |_, _| {});
        let click = Click { owner: &owner, rect: Some(Pixels::new(330, 0, 48, 24)) };
        assert_eq!(click.position(&bridge, &at, &mut info), None);
        assert_eq!(info, before);
    }

    #[cfg(target_os = "macos")]
    #[gpui::test]
    fn a_release_after_the_kernel_is_gone_cannot_create_a_popup(cx: &mut gpui::TestAppContext) {
        let (bridge, _teller) = Bridge::new(true);
        let before = cx.windows().len();
        cx.update(|cx| bridge.press_menu_popup(&owner(), "note", Some(Pixels::new(40, 0, 48, 24)), cx));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), before);
    }
}
