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
    pictures,
    bridge::{At, Bridge},
    takes::Takes,
};

pub(super) fn read<T: serde::de::DeserializeOwned>(placed: &Placed) -> Option<T> {
    serde_json::from_str(placed.content.get())
        .inspect_err(|error| log::warn!("plugins: {} put something unreadable at {}: {error}", placed.plugin, placed.surface.id))
        .ok()
}

fn named(plugins: &[Plugin], plugin: &str, surface: &Surface, locale: &str) -> SharedString {
    let manifest = plugins.iter().find(|one| *one.id == *plugin).and_then(|one| one.manifest.as_ref());
    let point = manifest.and_then(|manifest| manifest.points.iter().find(|point| point.kind == surface.point && point.id == surface.id));
    point.map(|point| point.title.get(locale).to_owned().into()).unwrap_or_default()
}

fn said(line: &Line) -> String {
    pieces(line.spans.iter().map(|span| span.text.as_str())).concat()
}

type Svgs = Box<dyn Fn(&str) -> Option<Arc<[u8]>>>;
type Pictures = Box<dyn Fn(&str) -> Option<SharedString>>;

impl Bridge {
    pub(super) fn finders(&self, kernel: &Arc<Kernel>, plugin: &Arc<str>) -> (Svgs, Pictures) {
        let find = assets::pictures(kernel, Arc::clone(plugin), self.data.borrow().clone());
        (Box::new(assets::of(kernel, plugin)), Box::new(pictures::given(find)))
    }

    pub(super) fn placed(&self, at: &At, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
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
        let page = first_page(&kernel, &at.plugin);
        let now = cx.background_executor().utc_now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let arrival = convert::Arrival { by_user: there.by_user, at: now.as_secs_f64() * 1000.0 };
        let (svg, picture) = self.finders(&kernel, &at.plugin);
        let notice = convert::notice(&at.plugin, &at.surface.id, &banner, page, arrival, Assets { svg: &svg, picture: &picture });
        let reply = island.notify_user(notice, window, cx);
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
        let view = self.view(&kernel, at, cx);
        let (takes, escape) = (Takes::of(&tree), tree.escape().cloned());
        view.update(cx, |page, cx| {
            page.set(tree, window, cx);
            if is_new_page {
                page.focus_box_once_drawn(cx);
            }
        });
        self.takes_now(at, takes);
        self.escape_now(at, escape);
    }

    pub(super) fn trails(&self, island: &mut Island, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let mut entries = Vec::new();
        let mut presses = Vec::new();
        for (rank, placed) in kernel.placed(Point::Collapsed).into_iter().enumerate() {
            let Some(trail) = read::<Trail>(&placed) else { continue };
            let (svg, picture) = self.finders(&kernel, &placed.plugin);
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
            let (svg, picture) = self.finders(&kernel, &placed.plugin);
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
