use std::sync::Arc;

use app_kernel::{Kernel, News, Plugin, Status};
use app_kit::{Look, Theme, icon::IconSource};
use app_render::Event;
use app_shell_ui::{Island, PageEntry, Standing};
use fuyu_api::{Frame, Point};
use fuyu_view::{Node, Rows, Tone, check_rows};
use gpui::{App, AppContext, Context, SharedString, Window};

use super::pictures;
use super::{
    assets, convert, headers,
    bridge::{At, Bridge, Msg},
    home::HOME,
};

pub(super) fn standing(status: &Status) -> Option<Standing> {
    match status {
        Status::Off { .. } | Status::NotNeeded => None,
        Status::Idle | Status::Running => Some(Standing::Ready),
        Status::Starting | Status::Updating | Status::Waiting { .. } => Some(Standing::Starting),
        Status::Broken { .. } => Some(Standing::Stuck),
    }
}

pub(super) fn first_page(kernel: &Kernel, plugin: &str) -> Option<SharedString> {
    let plugins = kernel.plugins();
    let manifest = plugins.iter().find(|one| *one.id == *plugin)?.manifest.as_ref()?;
    manifest.points.iter().find(|point| point.kind == Point::IslandPage).map(|point| convert::key(plugin, &point.id))
}

pub(super) fn pictured(assets: &dyn Fn(&str) -> Option<Arc<[u8]>>, name: &str) -> IconSource {
    let drawn = name.ends_with(".svg").then(|| assets(name)).flatten();
    drawn.map_or_else(|| IconSource::Name(SharedString::from(name.to_owned())), IconSource::Svg)
}

pub(super) fn is_dark(cx: &App) -> bool {
    Theme::of(cx).look == Look::Dark
}

fn opens(url: &str) -> bool {
    ["https://", "http://", "mailto:"].iter().any(|start| url.starts_with(start))
}

impl Bridge {
    pub(super) fn take(&self, msg: Msg, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        match msg {
            Msg::Stores { blobs, data } => {
                pictures::lend(blobs);
                *self.data.borrow_mut() = Some(data);
            }
            Msg::Ready(kernel) => {
                *self.kernel.borrow_mut() = Some(kernel);
                self.book(island, cx);
                self.trails(island, cx);
                self.lines(island, cx);
                self.hovers(island, cx);
                self.banners(island, window, cx);
            }
            Msg::News(news) => self.news(news, island, window, cx),
            Msg::Told { at, event } => self.heard(at, event, cx),
            Msg::Seen { key, seen } => self.seen(&key, seen, cx),
            Msg::Headers { keys } => self.headers_now(&keys, cx),
            Msg::TrayCards { plugins } => self.tray_cards_now(&plugins, cx),
            Msg::Kept(kept) => self.kept(*kept, island, window, cx),
            Msg::Widget { piece, tree } => {
                self.drew_widget(&piece, *tree, window, cx);
                cx.notify();
            }
            Msg::Editing(editing) => island.hold_page(HOME, editing, cx),
            Msg::ToastOpened { plugin } => self.toast_opened(&plugin, island, window, cx),
            Msg::Drawn { at, tree, escaped } => {
                self.in_window(&at, window, cx, |window, cx| self.draw(&at, *tree, window, cx));
                if escaped != self.escaped(&at) {
                    self.escape_forgotten(&at);
                }
                cx.notify();
            }
            Msg::Built { plugin, failure } => {
                self.built(plugin, failure, window, cx);
                cx.notify();
            }
            Msg::Rows { at, list, from, rows } => {
                let rows = rows.filter(|rows| {
                    if let Err(broken) = check_rows(&rows.rows) {
                        log::warn!("plugins: {} sent wrong rows: {broken}", at.plugin);
                        return false;
                    }
                    true
                });
                for (view, own) in self.faces(&at) {
                    let Some(Rows { from: start, rows }) = &rows else {
                        view.update(cx, |page, cx| page.rows_failed(&list, from, cx));
                        continue;
                    };
                    self.in_face(&at, own, window, cx, |window, cx| {
                        view.update(cx, |page, cx| {
                            if !page.put_rows(&list, *start, rows.clone(), window, cx) {
                                page.rows_failed(&list, from, cx);
                            }
                        });
                    });
                }
            }
        }
    }

    fn news(&self, news: News, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        match news {
            News::Placed { plugin, surface } => self.placed(&At { plugin, surface }, island, window, cx),
            News::Changed { plugin, surface, list } => {
                let at = At { plugin, surface };
                let faces = self.faces(&at);
                match list {
                    Some(list) if !faces.is_empty() => {
                        for (view, _) in faces {
                            cx.update_entity(&view, |page, cx| page.rows_changed(&list, cx));
                        }
                    }
                    _ if at.surface.point == Point::Widget => self.redraw_widgets(&at, cx),
                    _ if self.shown.borrow().contains(&at) => self.render(at, cx),
                    _ => {}
                }
            }
            News::Edit { plugin, surface, key, edit } => {
                let at = At { plugin, surface };
                for (view, own) in self.faces(&at) {
                    let (key, edit) = (key.clone(), edit.clone());
                    self.in_face(&at, own, window, cx, |window, cx| _ = view.update(cx, |page, cx| page.edit(&key, edit, window, cx)));
                }
            }
            News::Hold { plugin, page, held } => self.hold(At::new(&plugin, Point::IslandPage, &page), held, island, cx),
            News::Stay { plugin, on } => island.set_busy(&plugin, on, window, cx),
            News::Plugins => self.book(island, cx),
            News::Status { plugin, status } => {
                if matches!(status, Status::Off { .. } | Status::Broken { .. }) {
                    self.views.borrow_mut().retain(|at, _| at.plugin != plugin);
                    self.drawn.borrow_mut().retain(|at, _| at.plugin != plugin);
                    self.faces_gone(&plugin);
                    self.popups_gone(&plugin, cx);
                    self.takes_gone(&plugin);
                    self.hovers_gone(&plugin);
                    island.plugin_stopped(&plugin, window, cx);
                }
                if !matches!(status, Status::Running) {
                    self.release(&plugin, island, cx);
                }
                self.book(island, cx);
            }
            News::Open { plugin, page, by_user } => self.open(&plugin, &page, by_user, island, window, cx),
            News::Fold => island.fold(window, cx),
            News::OpenWindow { plugin, window: id, at } => self.open_popup(&plugin, &id, at, cx),
            News::CloseWindow { plugin, window: id } => self.close_popup(&plugin, &id, cx),
            News::Settings { .. } => {}
            News::Commands => self.sync_tray(cx),
            News::Log { plugin, line } => log::debug!("plugins: {plugin}: {line}"),
            News::Trouble { .. } => {}
        }
    }

    fn heard(&self, at: At, event: Event, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        match event {
            Event::Act(act) => kernel.act(&at.plugin, at.surface, act),
            Event::Press { act, seal } => kernel.press(&at.plugin, at.surface, act, seal),
            Event::Rows { list, from, to } => {
                let inbox = self.inbox.clone();
                cx.spawn(async move |_| {
                    let answer = kernel.rows(&at.plugin, at.surface.clone(), list.clone(), from, to).await;
                    let rows = match answer.map(|bytes| serde_json::from_slice(&bytes)) {
                        Ok(Ok(rows)) => Some(rows),
                        other => {
                            log::warn!("plugins: {} gave no rows: {other:?}", at.plugin);
                            None
                        }
                    };
                    drop(inbox.unbounded_send(Msg::Rows { at, list, from, rows }));
                })
                .detach();
            }
            Event::Drive { channel, .. } => log::debug!("plugins: {} drives {channel}, which is not wired yet", at.plugin),
            Event::Link(url) if opens(&url) => cx.open_url(&url),
            Event::Link(_) => log::warn!("plugins: {} linked to an address that is not opened", at.plugin),
        }
    }

    pub fn look_changed(&self, cx: &mut App) {
        let shown: Vec<At> = self.shown.borrow().iter().cloned().collect();
        for at in shown {
            self.render(at, cx);
        }
        self.redraw_all_widgets(cx);
    }

    pub(super) fn render(&self, at: At, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        let inbox = self.inbox.clone();
        let (mut width, mut height) = self.room.get();
        if at.surface.point == Point::Header {
            height = headers::ROW;
        } else if at.surface.point == Point::Tray {
            (width, height) = app_shell_ui::tray::CARD_ROOM;
        }
        if let Some(popup) = self.popup_room(&at).or_else(|| self.wings.room_of(&at)) {
            (width, height) = popup;
        }
        let frame = Frame { width, height, dark: is_dark(cx) };
        let escaped = self.escaped(&at);
        cx.spawn(async move |_| {
            let answer = kernel.render(&at.plugin, at.surface.clone(), frame).await;
            match answer.map(|bytes| serde_json::from_slice::<Node>(&bytes)) {
                Ok(Ok(tree)) => drop(inbox.unbounded_send(Msg::Drawn { at, tree: Box::new(tree), escaped })),
                other => log::warn!("plugins: {} drew nothing: {other:?}", at.plugin),
            }
        })
        .detach();
    }

    fn built(&self, plugin: Arc<str>, failure: Option<String>, window: &mut Window, cx: &mut Context<Island>) {
        let Some(said) = failure else {
            self.failures.borrow_mut().remove(&plugin);
            return;
        };
        log::warn!("plugins: the last build of {plugin} failed");
        let title = if self.chinese.get() { "这次没编过，下面还是上一份" } else { "The last build failed; what is below is the previous one" };
        let said = fuyu_view::Text { selectable: true, ..fuyu_view::text(said) };
        let tree = fuyu_view::column([Node::from(fuyu_view::text(title).tone(Tone::Danger).bold()), said.into()]);
        let view = self.failures.borrow_mut().entry(plugin).or_insert_with(|| cx.new(|_| app_render::Page::new(|_| {}))).clone();
        cx.update_entity(&view, |page, cx| page.set(tree.into(), window, cx));
    }

    pub(super) fn seen(&self, key: &str, seen: bool, cx: &mut App) {
        if key == HOME {
            return self.home_seen(seen, cx);
        }
        if let Some(at) = At::of(Point::IslandPage, key) {
            self.surface_seen(&at, seen, cx);
            if let Some(view) = self.element(&at).filter(|_| seen) {
                view.update(cx, |page, cx| page.focus_box_once_drawn(cx));
            }
        }
    }

    pub(super) fn surface_seen(&self, at: &At, seen: bool, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        kernel.visible(&at.plugin, at.surface.clone(), seen);
        if seen {
            self.shown.borrow_mut().insert(at.clone());
            self.render(at.clone(), cx);
        } else {
            self.shown.borrow_mut().remove(at);
            self.escape_forgotten(at);
        }
    }

    pub(super) fn entries(&self, kernel: &Kernel, plugin: &Plugin) -> Vec<PageEntry> {
        let (Some(standing), Some(manifest)) = (standing(&plugin.status), &plugin.manifest) else { return Vec::new() };
        let locale = self.locale();
        let assets = assets::of(kernel, &plugin.id);
        let replaced = matches!(plugin.status, Status::Updating | Status::Starting);
        let drawn = |id: &str| self.views.borrow().contains_key(&At::new(&plugin.id, Point::IslandPage, id));
        manifest
            .points
            .iter()
            .filter(|point| point.kind == Point::IslandPage)
            .map(|point| PageEntry {
                key: convert::key(&plugin.id, &point.id),
                plugin: plugin.id.to_string().into(),
                title: point.title.get(locale).to_owned().into(),
                icon: pictured(&assets, point.icon.as_deref().unwrap_or(&manifest.icon)),
                rank: None,
                height: point.extra.get("height").and_then(serde_json::Value::as_f64),
                takes_files: point.extra.get("takes_files").and_then(serde_json::Value::as_bool).unwrap_or(false),
                standing: if replaced && drawn(&point.id) { Standing::Ready } else { standing },
            })
            .collect()
    }

    pub(super) fn book(&self, island: &mut Island, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let plugins = kernel.plugins();
        let mut pages = plugins.iter().flat_map(|plugin| self.entries(&kernel, plugin)).collect();
        let mut headers = headers::entries(&plugins);
        self.furnish(&kernel, &plugins, &mut pages, &mut headers, cx);
        island.set_pages(pages, cx);
        island.set_headers(headers, cx);
        self.sync_wings(cx);
        island.set_sides(self.wing_sides(), cx);
        self.sync_tray(cx);
    }
}
