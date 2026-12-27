use std::sync::Arc;

use app_kernel::{Kernel, Listed};
use app_kit::Assets;
use app_shell_native::Icon;
use fuyu_api::Manifest;
use gpui::AssetSource;
use resvg::{tiny_skia::{Pixmap, Transform}, usvg};

use super::{released, sync, wanted};
use crate::{engine::Engine, tray::Menu};

fn template(name: &str) -> Option<Icon> {
    let svg = Assets.load(&format!("icons/{name}.svg")).ok()??;
    let text = std::str::from_utf8(&svg).ok()?;
    let tree = usvg::Tree::from_str(text, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let mut image = Pixmap::new(32, 32)?;
    let scale = 32.0 / tree.size().width();
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut image.as_mut());
    Some(Icon { rgba: image.take(), width: 32, height: 32 })
}

impl Menu {
    pub(in crate::tray) fn sync_items(&mut self, kernel: Option<&Kernel>, commands: &[Listed]) {
        let next = wanted(commands, || kernel.map(Kernel::plugins).unwrap_or_default(), self.lang);
        sync(
            &mut self.items,
            next,
            |item| {
                let icon = item.icon.as_deref().and_then(template);
                self.tray.status_item(&item.owner.id, &item.command, &item.title, &item.tooltip, icon)
            },
            |handle, item| handle.rename(&item.title, &item.tooltip),
        );
    }

    pub(crate) fn press_item(&self, id: &str, primary: bool, engine: &Engine) -> Option<(Arc<Manifest>, String)> {
        let live = self.items.values().find(|live| live.handle.id() == id)?;
        if !primary {
            live.handle.unhighlight();
            return None;
        }
        let kernel = engine.kernel();
        let window = live.item.menu_window(|plugin, command| kernel.window_for(plugin, command));
        let current = || wanted(&kernel.commands(), || kernel.plugins(), self.lang);
        let item = released(&self.items, |handle| handle.id() == id, current)?;
        if let Some(window) = window {
            return Some((Arc::clone(&item.owner), window));
        }
        engine.press(&item.owner.id, &item.command);
        None
    }
}

#[cfg(test)]
mod tests {
    use fuyu_api::{Command, Point, PointEntry, Words};
    use serde_json::json;

    use super::*;
    use super::super::Item;

    #[test]
    fn only_an_unpositioned_popup_of_the_same_plugin_can_opt_in() {
        let mut command = Command::new("open".into(), Words::default());
        command.extra.insert("mac_menu_anchor".into(), json!("note"));
        let mut point = PointEntry::new(Point::Window, "note".into(), Words::default());
        point.extra.insert("window".into(), json!("popup"));
        let mut owner = Manifest::new("@a/one".into(), "1.0.0".into(), "MIT".into(), Words::default(), Words::default(), String::new())
            .with_commands(vec![command.clone()]);
        assert_eq!(Item::anchor(&owner, &command), None);
        owner.points.push(point.clone());
        assert_eq!(Item::anchor(&owner, &command).as_deref(), Some("note"));
        for (key, value) in [
            ("at", json!("pointer")), ("at", json!("center")), ("at_setting", json!("position")),
            ("x", json!(40)), ("y", json!(80)), ("edge", json!({"side":"top"})),
            ("window", json!("normal")), ("window", json!("small")), ("window", json!("taskbar")),
        ] {
            owner.points[0] = point.clone();
            owner.points[0].extra.insert(key.into(), value);
            assert_eq!(Item::anchor(&owner, &command), None);
        }
        owner.points = vec![point.clone(), point];
        assert_eq!(Item::anchor(&owner, &command), None);
    }

    #[test]
    fn only_built_in_shapes_supply_a_template() {
        let icon = template("hash").unwrap();
        assert_eq!((icon.width, icon.height, icon.rgba.len()), (32, 32, 32 * 32 * 4));
        let (pixels, _) = icon.rgba.as_chunks::<4>();
        assert!(pixels.iter().any(|p| p[3] == 255));
        assert!(pixels.iter().any(|p| p[3] == 0));
        assert!(template("assets/icon.svg").is_none());
    }
}
