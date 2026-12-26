use std::{collections::HashMap, sync::Arc};

use app_kernel::{Kernel, Placed, Plugin};
use app_shell_core::bar::{line::pieces, text::text_units};
use app_shell_ui::{Island, LineEntry};
use fuyu_api::{Closed, DeliveryState, Point, Surface};
use fuyu_view::{BYTE_LIMIT, Banner, Broken, Line, Node, Trail, check};
use gpui::{App, Context, SharedString, Window};
use serde::de::DeserializeOwned;

use super::{
    assets,
    convert::{self, Assets},
    pages::first_page,
    pictures,
    bridge::{At, Bridge},
    takes::Takes,
};

pub(super) trait Reply: DeserializeOwned {
    fn validate(&self) -> Result<(), Broken> {
        Ok(())
    }
}

impl Reply for Node {
    fn validate(&self) -> Result<(), Broken> {
        check(self)
    }
}

impl Reply for fuyu_view::Rows {
    fn validate(&self) -> Result<(), Broken> {
        fuyu_view::check_rows(&self.rows)
    }
}

impl Reply for Trail {
    fn validate(&self) -> Result<(), Broken> {
        if let Some(sung) = &self.sung {
            sung.line.check_time()?;
            sung.playhead.check_time()?;
        }
        Ok(())
    }
}

impl Reply for Banner {
    fn validate(&self) -> Result<(), Broken> {
        self.content.as_deref().map_or(Ok(()), check)
    }
}

impl Reply for Line {}
impl Reply for fuyu_view::Hover {}

pub(super) fn decode<T: Reply>(bytes: &[u8]) -> Result<T, String> {
    if bytes.len() > BYTE_LIMIT {
        return Err(format!("view exceeds {BYTE_LIMIT} bytes"));
    }
    let value: T = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    value.validate().map_err(|error| error.to_string())?;
    Ok(value)
}

fn read<T: Reply>(placed: &Placed) -> Option<T> {
    decode(placed.content.get().as_bytes())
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
type PlacedItems<T> = Vec<(Placed, T)>;

impl Bridge {
    pub(super) fn finders(&self, kernel: &Arc<Kernel>, plugin: &Arc<str>) -> (Svgs, Pictures) {
        let find = assets::pictures(kernel, Arc::clone(plugin), self.data.borrow().clone());
        (Box::new(assets::of(kernel, plugin)), Box::new(pictures::given(find)))
    }

    pub(super) fn placed(&self, at: &At, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        match at.surface.point {
            Point::Banner => self.banner_placed(at, island, window, cx),
            Point::Collapsed => self.read_all(Point::Collapsed, Self::trails, cx),
            Point::Line => self.read_all(Point::Line, Self::lines, cx),
            Point::Hover => self.read_all(Point::Hover, Self::hovers, cx),
            _ => {}
        }
    }

    pub(super) fn read_all<T: Reply + Send + 'static>(
        &self,
        point: Point,
        show: fn(&Self, PlacedItems<T>, &mut Island, &mut Context<Island>),
        cx: &mut Context<Island>,
    ) {
        let Some(kernel) = self.kernel() else { return };
        let placed = kernel.placed(point);
        let revisions: Vec<_> = placed.iter().map(|one| one.revision).collect();
        let decoded = cx.background_executor().spawn(async move {
            placed.into_iter().filter_map(|one| {
                let value = read::<T>(&one)?;
                Some((one, value))
            }).collect::<Vec<_>>()
        });
        let me = self.me.clone();
        cx.spawn(async move |island, cx| {
            let items = decoded.await;
            let Some(bridge) = me.upgrade() else { return };
            if kernel.placed(point).iter().map(|one| one.revision).eq(revisions) {
                drop(island.update(cx, |island, cx| show(&bridge, items, island, cx)));
            }
        }).detach();
    }

    pub(super) fn banners(&self, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        for placed in kernel.placed(Point::Banner) {
            let at = At { plugin: placed.plugin, surface: placed.surface };
            self.banner_placed(&at, island, window, cx);
        }
    }

    pub fn banner_revision(&self, plugin: &str, id: &str) -> Option<u64> {
        let at = At::new(plugin, Point::Banner, id);
        let revision = self.drawn.borrow().get(&at).copied()?;
        (self.kernel()?.banner_revision(plugin, id) == Some(revision)).then_some(revision)
    }

    fn banner_placed(&self, at: &At, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let there = kernel.placed(Point::Banner).into_iter().find(|placed| placed.plugin == at.plugin && placed.surface == at.surface);
        let Some(there) = there else {
            let removed = self.drawn.borrow_mut().remove(at);
            if removed.is_some() {
                island.withdraw(&at.plugin, &at.surface.id, window, cx);
            }
            return;
        };
        if self.drawn.borrow().get(at) == Some(&there.revision) {
            return;
        }
        let (me, at) = (self.me.clone(), at.clone());
        let (revision, by_user) = (there.revision, there.by_user);
        let decoded = cx.background_executor().spawn(async move { read::<Banner>(&there) });
        cx.spawn_in(window, async move |island, cx| {
            let banner = decoded.await;
            let Some(bridge) = me.upgrade() else { return };
            if kernel.banner_revision(&at.plugin, &at.surface.id) != Some(revision)
                || bridge.drawn.borrow().get(&at) == Some(&revision)
            {
                return;
            }
            let report = |state| kernel.banner_delivery(&at.plugin, &at.surface.id, revision, state);
            let result = island.update_in(cx, |island, window, cx| {
                use app_shell_core::arbiter::desk::Reply;
                let Some(banner) = banner else {
                    report(DeliveryState::Unavailable);
                    island.withdraw(&at.plugin, &at.surface.id, window, cx);
                    return;
                };
                bridge.drawn.borrow_mut().insert(at.clone(), revision);
                let page = first_page(&kernel, &at.plugin);
                let now = cx.background_executor().utc_now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
                let arrival = convert::Arrival { by_user, at: now.as_secs_f64() * 1000.0 };
                let (svg, picture) = bridge.finders(&kernel, &at.plugin);
                let mut notice = convert::notice(&at.plugin, &at.surface.id, &banner, page, arrival, Assets { svg: &svg, picture: &picture });
                notice.banner.revision = revision;
                if let Some(content) = banner.content {
                    bridge.draw(&at, *content, window, cx);
                }
                let request = notice.banner.is_request();
                match island.notify_user(notice, window, cx) {
                    Reply::Shown => report(DeliveryState::Shown),
                    Reply::Queued { .. } => report(DeliveryState::Queued),
                    Reply::Nowhere | Reply::Refused(_) => {
                        bridge.drawn.borrow_mut().remove(&at);
                        if request {
                            kernel.finish_banner(&at.plugin, &at.surface.id, revision, Closed::HandedBack);
                        } else {
                            report(DeliveryState::Unavailable);
                        }
                        island.withdraw(&at.plugin, &at.surface.id, window, cx);
                    }
                }
            });
            if result.is_err() {
                report(DeliveryState::Unavailable);
            }
        }).detach();
    }

    pub(super) fn toast_opened(&self, plugin: &str, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        if first_page(&kernel, plugin).is_none() || island.open_beside(plugin, cx) {
            return;
        }
        if island.is_hidden()
            && let Some(show) = &*self.wanted.borrow()
        {
            show();
        }
        island.open_page_of(plugin, window, cx);
    }

    pub(super) fn draw(&self, at: &At, tree: Node, window: &mut Window, cx: &mut App) {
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

    pub(super) fn trails(&self, items: PlacedItems<Trail>, island: &mut Island, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let mut entries = Vec::new();
        let mut presses = Vec::new();
        for (rank, (placed, trail)) in items.into_iter().enumerate() {
            let (svg, picture) = self.finders(&kernel, &placed.plugin);
            let page = first_page(&kernel, &placed.plugin);
            let entry = convert::entry(&placed.plugin, &placed.surface.id, &trail, rank as u32, page, Assets { svg: &svg, picture: &picture });
            presses.push((entry.key.clone(), trail.on));
            entries.push(entry);
        }
        self.pressable(Point::Collapsed, presses);
        island.set_trail(entries, cx);
    }

    pub(super) fn lines(&self, items: PlacedItems<Line>, island: &mut Island, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let plugins = kernel.plugins();
        let before = self.widest.take();
        let mut widest = HashMap::new();
        let mut entries = Vec::new();
        let mut presses = Vec::new();
        for (placed, line) in items {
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

#[cfg(test)]
mod tests {
    use super::*;
    use fuyu_view::{BYTE_LIMIT, Rows, button, row_item, text};

    #[test]
    fn a_placed_view_is_limited_by_its_original_json_bytes() {
        let placed = |extra: usize| {
            let mut banner = Banner { title: "中".into(), ..Banner::default() };
            let used = serde_json::to_vec(&banner).unwrap().len();
            banner.title.push_str(&"x".repeat(BYTE_LIMIT - used + extra));
            Placed {
                plugin: "demo".into(),
                surface: Surface::new(Point::Banner, "notice"),
                content: serde_json::value::to_raw_value(&banner).unwrap().into(),
                revision: 1,
                by_user: false,
            }
        };
        assert!(read::<Banner>(&placed(0)).is_some());
        assert!(read::<Banner>(&placed(1)).is_none());
    }

    #[test]
    fn pages_and_rows_check_bytes_before_parsing_and_structure_before_delivery() {
        let mut tree = serde_json::to_vec(&Node::from(text("页"))).unwrap();
        let mut rows = serde_json::to_vec(&Rows { from: 0, rows: vec![row_item("a", "行")] }).unwrap();
        tree.resize(BYTE_LIMIT, b' ');
        rows.resize(BYTE_LIMIT, b' ');
        assert!(decode::<Node>(&tree).is_ok());
        assert!(decode::<Rows>(&rows).is_ok());
        tree.push(b' ');
        rows.push(b' ');
        assert!(decode::<Rows>(&rows).is_err());
        let oversized = decode::<Node>(&tree).unwrap_err();
        tree[0] = b'!';
        assert_eq!(decode::<Node>(&tree).unwrap_err(), oversized);
        let unnamed = Node::from(button(""));
        assert!(decode::<Node>(&serde_json::to_vec(&unnamed).unwrap()).is_err());
        let banner = Banner { content: Some(Box::new(unnamed)), ..Banner::default() };
        assert!(decode::<Banner>(&serde_json::to_vec(&banner).unwrap()).is_err());
        let twice = Rows { from: 0, rows: vec![row_item("a", "甲"), row_item("a", "乙")] };
        assert!(decode::<Rows>(&serde_json::to_vec(&twice).unwrap()).is_err());
    }
}
