use app_kernel::Placed;
use app_shell_ui::Island;
use fuyu_api::Point;
use fuyu_view::{Banner, Node, Trail, check};
use gpui::{AppContext, Context, Window};

use super::{
    assets, convert,
    pages::first_page,
    bridge::{At, Bridge},
};

fn read<T: serde::de::DeserializeOwned>(placed: &Placed) -> Option<T> {
    serde_json::from_str(placed.content.get())
        .inspect_err(|error| log::warn!("plugins: {} put something unreadable at {}: {error}", placed.plugin, placed.surface.id))
        .ok()
}

impl Bridge {
    pub(super) fn placed(&self, at: &At, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        match at.surface.point {
            Point::Banner => self.banner_placed(at, island, window, cx),
            Point::Collapsed => self.trails(island, cx),
            _ => {}
        }
    }

    pub(super) fn banners(&self, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        for placed in kernel.placed(Point::Banner) {
            let at = At { plugin: placed.plugin, surface: placed.surface };
            self.banner_placed(&at, island, window, cx);
        }
    }

    fn banner_placed(&self, at: &At, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let there = kernel.placed(Point::Banner).into_iter().find(|placed| placed.plugin == at.plugin && placed.surface == at.surface);
        let Some(there) = there else {
            if self.drawn.borrow_mut().remove(at).is_some() {
                island.withdraw(&at.plugin, &at.surface.id, window, cx);
            }
            return;
        };
        if self.drawn.borrow().get(at) == Some(&there.revision) {
            return;
        }
        self.drawn.borrow_mut().insert(at.clone(), there.revision);
        let Some(banner) = read::<Banner>(&there) else { return };
        if let Some(content) = &banner.content {
            self.draw(at, content.as_ref().clone(), window, cx);
        }
        let official = kernel.plugins().iter().any(|plugin| plugin.id == at.plugin && plugin.official);
        let now = cx.background_executor().utc_now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let arrival = convert::Arrival { official, at: now.as_secs_f64() * 1000.0 };
        let assets = assets::of(&kernel, &at.plugin);
        let notice = convert::notice(&at.plugin, &at.surface.id, &banner, arrival, &assets);
        let reply = island.notify_user(notice, window, cx);
        log::debug!("plugins: banner {} of {}: {reply:?}", at.surface.id, at.plugin);
    }

    pub(super) fn draw(&self, at: &At, tree: Node, window: &mut Window, cx: &mut Context<Island>) {
        if let Err(broken) = check(&tree) {
            log::warn!("plugins: {} drew {} wrongly: {broken}", at.plugin, at.surface.id);
            return;
        }
        let Some(kernel) = self.kernel() else { return };
        let view = self.view(&kernel, at, cx);
        cx.update_entity(&view, |page, cx| page.set(tree, window, cx));
    }

    pub(super) fn trails(&self, island: &mut Island, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let mut entries = Vec::new();
        let mut presses = std::collections::HashMap::new();
        for (rank, placed) in kernel.placed(Point::Collapsed).into_iter().enumerate() {
            let Some(trail) = read::<Trail>(&placed) else { continue };
            let at = At { plugin: placed.plugin.clone(), surface: placed.surface.clone() };
            let assets = assets::of(&kernel, &placed.plugin);
            let page = first_page(&kernel, &placed.plugin);
            let entry = convert::entry(&placed.plugin, &placed.surface.id, &trail, rank as u32, page, &assets);
            presses.insert(entry.key.clone(), (at, trail.on));
            entries.push(entry);
        }
        *self.presses.borrow_mut() = presses;
        island.set_trail(entries, cx);
    }
}
