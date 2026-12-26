use std::{collections::HashMap, sync::Arc};

use app_kernel::{Kernel, Placed, Plugin};
use app_shell_core::{
    bar::{line::pieces, text::text_units},
    open::session::OpenedBy,
};
use app_shell_ui::{Island, LineEntry};
use fuyu_api::{Point, Surface};
use fuyu_view::{Banner, Line, Node, Trail, check};
use gpui::{App, Context, SharedString, Window};

use super::{
    assets,
    convert::{self, Assets},
    pages::first_page,
    bridge::{At, Bridge},
    takes::Takes,
};

pub(super) fn read<T: serde::de::DeserializeOwned>(placed: &Placed) -> Option<T> {
    serde_json::from_str(placed.content.get())
        .inspect_err(|error| log::warn!("plugins: {} put something unreadable at {}: {error}", placed.plugin, placed.surface.id))
        .ok()
}

fn valid_banner(banner: &Banner) -> bool {
    banner.content.as_deref().is_none_or(|tree| check(tree).is_ok())
        && banner.buttons.iter().all(|button| check(&Node::from(button.clone())).is_ok())
}

fn named(plugins: &[Plugin], plugin: &str, surface: &Surface, locale: &str) -> SharedString {
    let manifest = plugins.iter().find(|one| *one.id == *plugin).and_then(|one| one.manifest.as_ref());
    let point = manifest.and_then(|manifest| manifest.points.iter().find(|point| point.kind == surface.point && point.id == surface.id));
    point.map(|point| point.title.get(locale).to_owned().into()).unwrap_or_default()
}

fn said(line: &Line) -> String {
    pieces(line.spans.iter().map(|span| span.text.as_str())).concat()
}

type Svgs = Box<dyn Fn(&str) -> Option<app_kit::icon::IconSource>>;
type Pictures = Box<dyn Fn(&str) -> Option<SharedString>>;

impl Bridge {
    pub(super) fn finders(&self, kernel: &Arc<Kernel>, placed: &Placed, cx: &mut App) -> (Svgs, Pictures) {
        let at = At { plugin: placed.plugin.clone(), surface: placed.surface.clone() };
        self.pictures.renew(&at, Some(placed.revision), cx);
        let find = assets::pictures(kernel, placed.plugin.clone(), self.data.borrow().clone());
        (Box::new(self.svgs.following(kernel, placed.plugin.clone())), Box::new(self.pictures.given(at, find)))
    }

    pub(super) fn placed(&self, at: &At, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        if at.surface.point != Point::Banner {
            self.pictures.forget(at, cx);
        }
        match at.surface.point {
            Point::Banner => self.banner_placed(at, island, window, cx),
            Point::Collapsed => self.trails(island, cx),
            Point::Line => self.lines(island, cx),
            Point::Hover => self.hovers(island, cx),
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
            if self.drawn.borrow().contains_key(at) {
                self.release_banner(at, cx);
                island.withdraw(&at.plugin, &at.surface.id, window, cx);
            }
            return;
        };
        if self.drawn.borrow().get(at) == Some(&there.revision) {
            return;
        }
        let Some(banner) = read::<Banner>(&there).filter(valid_banner) else { return };
        let page = first_page(&kernel, &at.plugin);
        let now = cx.background_executor().utc_now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let arrival = convert::Arrival { by_user: there.by_user, at: now.as_secs_f64() * 1000.0 };
        let (svg, picture) = self.finders(&kernel, &there, cx);
        let notice = convert::notice(&at.plugin, &at.surface.id, &banner, page, arrival, Assets { svg: &svg, picture: &picture });
        let reply = island.notify_user(notice, window, cx);
        if matches!(reply, app_shell_core::arbiter::desk::Reply::Shown | app_shell_core::arbiter::desk::Reply::Queued { .. }) {
            self.views.borrow_mut().remove(at);
            self.refresh.borrow_mut().cancel(at);
            self.unbind(at, cx);
            self.drawn.borrow_mut().insert(at.clone(), there.revision);
            if let Some(content) = banner.content {
                self.draw(at, *content, window, cx);
            }
        } else {
            self.release_banner(at, cx);
            island.withdraw(&at.plugin, &at.surface.id, window, cx);
        }
        log::debug!("plugins: banner {} of {}: {reply:?}", at.surface.id, at.plugin);
    }

    pub(super) fn toast_opened(&self, plugin: &str, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let Some(key) = first_page(&kernel, plugin) else { return };
        if island.is_hidden()
            && let Some(show) = &*self.wanted.borrow()
        {
            show();
        }
        island.open_at(Some(&key), OpenedBy::Click, window, cx);
    }

    pub(super) fn draw(&self, at: &At, tree: Node, window: &mut Window, cx: &mut App) {
        if let Err(broken) = check(&tree) {
            log::warn!("plugins: {} drew {} wrongly: {broken}", at.plugin, at.surface.id);
            return;
        }
        let Some(kernel) = self.kernel() else { return };
        let is_new_page = at.surface.point == Point::IslandPage && self.element(at).is_none();
        if at.surface.point != Point::Banner {
            self.pictures.renew(at, None, cx);
        }
        let view = self.view(&kernel, at, cx);
        let (takes, escape) = (Takes::of(&tree), tree.escape().cloned());
        view.update(cx, |page, cx| {
            page.set(tree, window, cx);
            if is_new_page {
                page.focus_box_once_drawn(cx);
            }
        });
        self.bind(at, &view, cx);
        self.takes_now(at, takes);
        self.escape_now(at, escape);
    }

    pub(super) fn trails(&self, island: &mut Island, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let mut entries = Vec::new();
        let mut presses = Vec::new();
        for (rank, placed) in kernel.placed(Point::Collapsed).into_iter().enumerate() {
            let Some(trail) = read::<Trail>(&placed) else { continue };
            let (svg, picture) = self.finders(&kernel, &placed, cx);
            let page = first_page(&kernel, &placed.plugin);
            let entry = convert::entry(&placed.plugin, &placed.surface.id, &trail, rank as u32, page, Assets { svg: &svg, picture: &picture });
            presses.push((entry.key.clone(), trail.on));
            entries.push(entry);
        }
        self.pressable(Point::Collapsed, presses);
        island.set_trail(entries, cx);
    }

    pub(super) fn lines(&self, island: &mut Island, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let plugins = kernel.plugins();
        let before = self.widest.take();
        let mut widest = HashMap::new();
        let mut entries = Vec::new();
        let mut presses = Vec::new();
        for placed in kernel.placed(Point::Line) {
            let Some(line) = read::<Line>(&placed) else { continue };
            let (svg, picture) = self.finders(&kernel, &placed, cx);
            let page = first_page(&kernel, &placed.plugin);
            let entry = convert::line(&placed.plugin, &placed.surface.id, &line, page, Assets { svg: &svg, picture: &picture });
            let now = said(&line);
            let longest = before.get(&entry.key).filter(|kept| text_units(kept) >= text_units(&now)).cloned();
            widest.insert(entry.key.clone(), longest.unwrap_or(now));
            presses.push((entry.key.clone(), line.on));
            let name = named(&plugins, &placed.plugin, &placed.surface, self.locale());
            entries.push(LineEntry { name, revision: placed.revision, ..entry });
        }
        let longest = widest.values().max_by(|one, other| text_units(one).total_cmp(&text_units(other))).cloned();
        let measure = SharedString::from(longest.unwrap_or_default());
        entries.iter_mut().for_each(|entry| entry.measure = measure.clone());
        *self.widest.borrow_mut() = widest;
        self.pressable(Point::Line, presses);
        island.set_lines(entries, cx);
    }
}

#[cfg(test)]
mod tests {
    use app_shell_ui::{Deed, Host};
    use gpui::AppContext;
    use super::*;

    #[gpui::test]
    fn invalid_replacements_are_rejected_and_closed_banners_lose_their_page(cx: &mut gpui::TestAppContext) {
        let bad = Banner { title: "new".into(), content: Some(Box::new(fuyu_view::button("").into())), ..Banner::default() };
        assert!(!valid_banner(&bad));
        let (bridge, _) = Bridge::new(false);
        let at = At::new("one", Point::Banner, "question");
        cx.update(|cx| {
            bridge.views.borrow_mut().insert(at.clone(), cx.new(|_| app_render::Page::new(|_| {})));
            bridge.drawn.borrow_mut().insert(at.clone(), 1);
            bridge.told(Deed::BannerClosed {
                plugin: "one".into(), id: "question".into(),
                why: app_shell_core::arbiter::banner::Closed::Dismissed,
            }, cx);
            assert!(bridge.element(&at).is_none());
            assert!(!bridge.drawn.borrow().contains_key(&at));
        });
    }
}
