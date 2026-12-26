use app_kernel::{Kernel, Listed};
use app_kit::Assets;
use app_shell_native::Icon;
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

    pub(crate) fn press_item(&self, id: &str, primary: bool, engine: &Engine) {
        if !primary {
            if let Some(live) = self.items.values().find(|live| live.handle.id() == id) {
                live.handle.unhighlight();
            }
            return;
        }
        let current = || {
            let kernel = engine.kernel();
            wanted(&kernel.commands(), || kernel.plugins(), self.lang)
        };
        if let Some(item) = released(&self.items, |handle| handle.id() == id, current) {
            engine.press(&item.owner.id, &item.command);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
