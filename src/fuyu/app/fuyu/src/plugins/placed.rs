use std::{collections::HashMap, sync::Arc};

use app_kernel::{Kernel, Placed, Plugin};
use app_shell_core::bar::{line::pieces, text::text_units};
use app_shell_ui::{Island, LineEntry};
use fuyu_api::{Closed, DeliveryState, Point, Surface};
use fuyu_view::{BYTE_LIMIT, Banner, Broken, Line, Node, Trail};
use gpui::{App, Context, SharedString, Window};
use serde::de::DeserializeOwned;

use super::{
    assets,
    failed::Fallback,
    convert::{self, Assets},
    inspect::DrawnBanner,
    pages::first_page,
    bridge::{At, Bridge},
    takes::Takes,
};

mod presses;
mod refresh;
mod root;
pub(super) use presses::{LinePress, Presses};

const _: () = assert!(app_kernel::most(Point::Banner) == app_shell_core::arbiter::banner::PER_PLUGIN);

pub(super) trait Reply: DeserializeOwned {
    fn checked(parsed: serde_json::Result<Self>) -> Result<Self, String> {
        let value = parsed.map_err(|error| error.to_string())?;
        value.validate()?;
        Ok(value)
    }

    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
}

fn invalid(error: Broken) -> String {
    error.to_string()
}

impl Reply for fuyu_view::Rows {
    fn validate(&self) -> Result<(), String> {
        fuyu_view::check_rows(&self.rows).map_err(invalid)
    }
}

impl Reply for Trail {
    fn validate(&self) -> Result<(), String> {
        if let Some(sung) = &self.sung {
            sung.line.check_time().map_err(invalid)?;
            sung.playhead.check_time().map_err(invalid)?;
        }
        Ok(())
    }
}

impl Reply for Banner {
    fn validate(&self) -> Result<(), String> {
        if let Some(content) = &self.content {
            content.validate()?;
        }
        for button in &self.buttons {
            Node::from(button.clone()).validate()?;
            if convert::banner_label::text(button).is_empty() {
                return Err(invalid(Broken::Unnamed("按钮")));
            }
        }
        if !convert::banner_base(self, None).is_request() {
            return Ok(());
        }
        for (index, button) in self.buttons.iter().enumerate() {
            if button.disabled || button.busy {
                continue;
            }
            if button.on.is_empty() {
                return Err(format!("审批横幅的第 {} 个按钮没有动作", index + 1));
            }
            if button.on.read::<serde::de::IgnoredAny>().is_none() {
                return Err(format!("审批横幅的第 {} 个按钮的动作不是完整的 JSON 值", index + 1));
            }
        }
        Ok(())
    }
}

impl Reply for Line {}
impl Reply for fuyu_view::Hover {}

pub(super) fn decode<T: Reply>(bytes: &[u8]) -> Result<T, String> {
    if bytes.len() > BYTE_LIMIT {
        return Err(format!("view exceeds {BYTE_LIMIT} bytes"));
    }
    T::checked(serde_json::from_slice(bytes))
}

fn read<T: Reply>(placed: &Placed) -> Option<T> {
    decode(placed.content.get().as_bytes())
        .inspect_err(|error| {
            if !matches!(placed.surface.point, Point::Collapsed | Point::Line) {
                log::warn!("plugins: {} put something unreadable at {}: {error}", placed.plugin, placed.surface.id);
            }
        })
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

type Svgs = Box<dyn Fn(&str) -> Option<app_kit::icon::IconSource>>;
type Pictures = Box<dyn Fn(&str) -> Option<SharedString>>;
type PlacedItems<T> = Vec<(Placed, T)>;

impl Bridge {
    pub(super) fn finders(&self, kernel: &Arc<Kernel>, placed: &Placed, cx: &mut App) -> (Svgs, Pictures) {
        let at = At { plugin: placed.plugin.clone(), surface: placed.surface.clone() };
        self.pictures.renew(&at, Some(placed.revision), cx);
        let find = assets::pictures(kernel, placed.plugin.clone(), self.data.borrow().clone());
        (Box::new(self.svgs.following(kernel, placed.plugin.clone())), Box::new(self.pictures.given(at, find)))
    }

    pub(super) fn placed(&self, at: &At, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        if !matches!(at.surface.point, Point::Banner | Point::Collapsed) {
            self.pictures.forget(at, cx);
        }
        match at.surface.point {
            Point::Banner => self.banner_placed(at, None, island, window, cx),
            Point::Collapsed => self.read_trails(Self::trails, Some(at), cx),
            Point::Line => self.read_all(Point::Line, Self::lines, cx),
            Point::Hover => self.read_all(Point::Hover, Self::hovers, cx),
            Point::SideDock => self.sync_wing_buttons(cx),
            _ => {}
        }
    }

    pub(super) fn read_all<T: Reply + Fallback + Send + 'static>(
        &self,
        point: Point,
        show: fn(&Self, PlacedItems<T>, &mut Island, &mut Context<Island>),
        cx: &mut Context<Island>,
    ) {
        if point == Point::Collapsed {
            return self.read_trails(show, None, cx);
        }
        let Some(kernel) = self.kernel() else { return };
        let mut placed = kernel.placed(point);
        let revisions: Vec<_> = placed.iter().map(|one| one.revision).collect();
        let on_bar = point == Point::Line;
        if on_bar {
            self.presses.borrow_mut().prepare(point, &mut placed);
        }
        let decoded = cx.background_executor().spawn(async move {
            placed.into_iter().map(|one| {
                let value = read::<T>(&one);
                (one, value)
            }).collect::<Vec<_>>()
        });
        let me = self.me.clone();
        cx.spawn(async move |island, cx| {
            let items = decoded.await;
            let Some(bridge) = me.upgrade() else { return };
            if bridge.kernel().is_none_or(|current| !Arc::ptr_eq(&current, &kernel)) {
                return;
            }
            let current = kernel.placed(point);
            if !current.iter().map(|one| one.revision).eq(revisions) {
                if on_bar {
                    bridge.presses.borrow_mut().observe(point, &current);
                }
                return;
            }
            drop(island.update(cx, |island, cx| {
                let items = bridge.with_fallbacks(point, items);
                show(&bridge, items, island, cx);
            }));
        }).detach();
    }

    fn with_fallbacks<T: Fallback>(&self, point: Point, items: PlacedItems<Option<T>>) -> PlacedItems<T> {
        let mut failed = self.failed.borrow_mut();
        let mut missing = Vec::new();
        let items = items.into_iter().map(|(one, value)| {
            let drawn = value.unwrap_or_else(|| {
                missing.push(At { plugin: one.plugin.clone(), surface: one.surface.clone() });
                T::missing(self.chinese.get())
            });
            (one, drawn)
        }).collect();
        if matches!(point, Point::Collapsed | Point::Line) && missing.iter().any(|at| !failed.contains(at)) {
            log::warn!("plugins: invalid view at {}", point.name());
        }
        failed.retain(|at| at.surface.point != point);
        failed.extend(missing);
        items
    }

    pub(super) fn banners(&self, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        for placed in kernel.placed(Point::Banner) {
            let at = At { plugin: placed.plugin, surface: placed.surface };
            self.banner_placed(&at, None, island, window, cx);
        }
    }

    pub fn banner_revision(&self, plugin: &str, id: &str) -> Option<u64> {
        let at = At::new(plugin, Point::Banner, id);
        let revision = self.drawn_revision(&at)?;
        (self.kernel()?.banner_revision(plugin, id) == Some(revision)).then_some(revision)
    }

    fn banner_drawn(&self, at: &At, revision: u64) -> bool {
        self.drawn_revision(at) == Some(revision) && !self.failed.borrow().contains(at)
    }

    pub(super) fn banner_placed(&self, at: &At, retry: Option<u64>, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let there = kernel.placed(Point::Banner).into_iter().find(|placed| placed.plugin == at.plugin && placed.surface == at.surface);
        if retry.is_some_and(|revision| there.as_ref().is_none_or(|placed| placed.revision != revision)) {
            return;
        }
        let Some(there) = there else {
            self.pending_banners.borrow_mut().remove(at);
            if self.drawn.borrow().contains_key(at) {
                self.release_banner(at, cx);
                island.withdraw(&at.plugin, &at.surface.id, window, cx);
            }
            return;
        };
        let revision = there.revision;
        if self.banner_drawn(at, revision)
            || self.pending_banners.borrow_mut().insert(at.clone(), revision) == Some(revision)
        {
            return;
        }
        self.forget_inspection(at);
        let (me, at) = (self.me.clone(), at.clone());
        let publisher = kernel.clone();
        let decoded = cx.background_executor().spawn(async move {
            let banner = read::<Banner>(&there);
            let send = banner.as_ref().and_then(|card| card.content.as_ref())
                .and_then(|_| publisher.bind_banner_body(&there));
            (there, banner, send)
        });
        cx.spawn_in(window, async move |island, cx| {
            let (there, banner, send) = decoded.await;
            let Some(bridge) = me.upgrade() else { return };
            if bridge.pending_banners.borrow().get(&at) != Some(&revision) {
                return;
            }
            bridge.pending_banners.borrow_mut().remove(&at);
            if bridge.kernel().is_none_or(|current| !Arc::ptr_eq(&current, &kernel))
                || kernel.banner_revision(&at.plugin, &at.surface.id) != Some(revision)
                || bridge.banner_drawn(&at, revision)
            {
                return;
            }
            let failed = banner.is_none();
            if failed {
                kernel.banner_failed(&at.plugin, &at.surface.id, revision);
            }
            let report = |state| {
                if !failed {
                    kernel.banner_delivery(&at.plugin, &at.surface.id, revision, state);
                } else if state == DeliveryState::Unavailable {
                    kernel.retire_banner(&at.plugin, &at.surface.id, revision);
                }
            };
            let result = island.update_in(cx, |island, window, cx| {
                use app_shell_core::arbiter::desk::Reply;
                bridge.failed.borrow_mut().remove(&at);
                let page = banner.as_ref().and_then(|_| first_page(&kernel, &at.plugin));
                let banner = banner.unwrap_or_else(|| bridge.failed_banner(&at));
                let now = cx.background_executor().utc_now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
                let arrival = convert::Arrival { by_user: there.by_user, at: now.as_secs_f64() * 1000.0 };
                let (svg, picture) = bridge.finders(&kernel, &there, cx);
                let mut notice = convert::notice(&at.plugin, &at.surface.id, &banner, page, arrival, Assets { svg: &svg, picture: &picture });
                notice.banner.revision = revision;
                notice.head = kernel.deputies().head(&at.plugin).map(Into::into);
                let request = notice.banner.is_request();
                bridge.drawn.borrow_mut().insert(at.clone(), DrawnBanner::new(revision));
                let reply = island.notify_user(notice, window, cx);
                log::debug!("plugins: banner {} of {}: {reply:?}", at.surface.id, at.plugin);
                match reply {
                    Reply::Shown | Reply::Queued { .. } => {
                        if request {
                            bridge.offer_answers(&at, island, &kernel);
                        }
                        bridge.offer_inspection(&at, island, banner.on);
                        bridge.views.borrow_mut().remove(&at);
                        bridge.refresh.borrow_mut().cancel(&at);
                        bridge.unbind(&at, cx);
                        if let Some(content) = banner.content {
                            let retry = match &*content {
                                Node::Button(button) if failed => Some(button.on.clone()),
                                _ => None,
                            };
                            bridge.install(&at, *content, window, cx, |source| {
                                bridge.installed_body(&kernel, &at, source, revision, send, retry);
                                if !failed && bridge.banner_drawn(&at, revision) {
                                    bridge.refresh.borrow_mut().installed_banner_rows(&kernel, &at, source, revision);
                                }
                            });
                            bridge.track_banner_rows(&kernel, &at, revision, cx);
                        } else {
                            bridge.bodies.borrow_mut().remove(&at);
                        }
                        report(if reply == Reply::Shown { DeliveryState::Shown } else { DeliveryState::Queued });
                    }
                    Reply::Nowhere | Reply::Refused(_) => {
                        if request {
                            kernel.finish_banner(&at.plugin, &at.surface.id, revision, Closed::HandedBack);
                        } else {
                            report(DeliveryState::Unavailable);
                        }
                        bridge.release_banner(&at, cx);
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
        if first_page(&kernel, plugin).is_none() {
            return;
        }
        if island.is_hidden() {
            if island.open_beside(plugin, cx) {
                return;
            }
            if let Some(show) = &*self.wanted.borrow() {
                show();
            }
        }
        island.open_page_of(plugin, window, cx);
    }

    #[cfg(test)]
    pub(super) fn draw(&self, at: &At, tree: Node, window: &mut Window, cx: &mut App) {
        let escape = self.kernel().and_then(|kernel| {
            let app_kernel::PluginRecord::Installed(owner) = kernel.plugin_states().remove(&*at.plugin)? else { return None };
            self.prepare_escape(at, &tree, window, self.escaped(at), &Arc::new(owner))
        });
        self.install(at, tree, window, cx, |source| self.install_escape(at, source, escape));
    }

    pub(super) fn install(&self, at: &At, tree: Node, window: &mut Window, cx: &mut App, installed: impl FnOnce(gpui::EntityId)) {
        let Some(kernel) = self.kernel() else { return };
        let is_new_page = at.surface.point == Point::IslandPage && (self.element(at).is_none() || self.first_install(at).is_some());
        if at.surface.point == Point::Banner {
            self.bodies.borrow_mut().remove(at);
            if let Some(card) = self.drawn.borrow_mut().get_mut(at) {
                card.rows = None;
            }
        } else {
            self.pictures.renew(at, None, cx);
        }
        let view = self.view(&kernel, at, cx);
        let takes = Takes::of(&tree);
        view.update(cx, |page, cx| {
            page.set(tree, window, cx);
            installed(view.entity_id());
            if is_new_page {
                page.focus_box_once_drawn(cx);
            }
        });
        if at.surface.point == Point::IslandPage {
            self.trees.borrow_mut().insert(at.clone());
        }
        self.bind(at, &view, cx);
        self.takes_now(at, takes);
    }

    pub(super) fn trails(&self, updates: PlacedItems<Trail>, island: &mut Island, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let mut presses = self.presses.borrow_mut();
        for (placed, trail) in updates {
            let Some(owner) = presses.refresh.owner(&placed).cloned() else { continue };
            let (svg, picture) = self.finders(&kernel, &placed, cx);
            let page = if trail.on.is_empty() { first_page(&kernel, &placed.plugin) } else { None };
            let entry = convert::entry(&placed.plugin, &placed.surface.id, &trail, 0, page, Assets { svg: &svg, picture: &picture });
            let content = placed.content.clone();
            let target = self.bar_target(placed, trail.on, entry.page.clone());
            presses.bind_trail(entry, owner, content, target);
        }
        let entries = presses.trail_entries();
        drop(presses);
        island.set_bound_trail(entries, cx);
    }

    pub(super) fn lines(&self, items: PlacedItems<Line>, island: &mut Island, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let plugins = kernel.plugins();
        let before = self.widest.take();
        let mut widest = HashMap::new();
        let mut entries = Vec::new();
        let mut targets = HashMap::new();
        for (placed, mut line) in items {
            if self.is_plain(&placed.plugin) {
                line.spans.iter_mut().for_each(|span| span.color = None);
            }
            let now = said(&line);
            if now.is_empty() {
                continue;
            }
            let (svg, picture) = self.finders(&kernel, &placed, cx);
            let page = first_page(&kernel, &placed.plugin);
            let entry = convert::line(&placed.plugin, &placed.surface.id, &line, page, Assets { svg: &svg, picture: &picture });
            let longest = before.get(&entry.key).filter(|kept| text_units(kept) >= text_units(&now)).cloned();
            widest.insert(entry.key.clone(), longest.unwrap_or(now));
            let name = named(&plugins, &placed.plugin, &placed.surface, self.locale());
            let revision = placed.revision;
            targets.insert(entry.key.clone(), self.bar_target(placed, line.on, entry.page.clone()));
            entries.push(LineEntry { name, revision, ..entry });
        }
        let longest = widest.values().max_by(|one, other| text_units(one).total_cmp(&text_units(other))).cloned();
        let measure = SharedString::from(longest.unwrap_or_default());
        entries.iter_mut().for_each(|entry| entry.measure = measure.clone());
        *self.widest.borrow_mut() = widest;
        self.presses.borrow_mut().replace_lines(targets);
        island.set_lines(entries, cx);
        self.sync_line();
    }
}

#[cfg(test)]
mod answers;

#[cfg(test)]
mod tests {
    use app_shell_ui::{Deed, Host};
    use gpui::AppContext;
    use super::*;
    use fuyu_view::{BYTE_LIMIT, Button, Level, Rows, button, row_item, text};

    #[test]
    fn a_third_instance_cannot_restore_an_ambiguous_key_or_reorder_its_neighbours() {
        for point in [Point::Collapsed, Point::Line] {
            let placed = |id: &str, instance: &str, revision| Placed {
                plugin: "demo".into(),
                surface: Surface::new(point, id).with_instance(Some(instance.into())),
                content: serde_json::value::to_raw_value(&()).unwrap().into(),
                revision,
                by_user: false,
            };
            let mut entries = vec![
                placed("words", "a", 1),
                placed("other", "a", 2),
                placed("words", "b", 3),
                placed("end", "c", 4),
                placed("words", "c", 5),
            ];
            Presses::default().prepare(point, &mut entries);
            assert_eq!(entries.iter().map(|one| one.surface.id.as_str()).collect::<Vec<_>>(), ["other", "end"]);
        }
    }

    #[test]
    fn a_placed_view_is_limited_by_its_original_json_bytes() {
        let placed = |extra: usize| {
            let mut banner = Banner::new().with_title("中".into());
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
    fn a_missing_or_invalid_answer_rejects_the_whole_rust_or_node_request_before_packing() {
        let mut allow = Button::icon_only("check", "允许").seals("draft");
        let mut deny = button("拒绝").shortcut("Ctrl+N").confirm("确认拒绝？").with_delay_ms(600).after_reading();
        let card = Banner::new().with_title("Draft".into()).with_body("Private".into()).with_on(fuyu_view::Action::of(&"inspect"));
        for (yes, no, index) in [
            ("", "false", 1), ("true", "", 2),
            (" \r\n\t", "false", 1), ("true", r#"{"id":"unfinished"#, 2),
            ("true", "false\nnull", 2), ("not-json", "false", 1),
            ("true", r#""bad\q""#, 2), ("true", "[1,]", 2),
            ("01", "false", 1), ("true", "0\u{a0}", 2),
        ] {
            allow.on = fuyu_view::Action::new(yes.into());
            deny.on = fuyu_view::Action::new(no.into());
            let buttons = vec![allow.clone(), deny.clone()];
            let rust = fuyu_api::raw(&card.clone().with_buttons(buttons)).unwrap();
            let node = serde_json::json!({"title":"Draft","body":"Private","on":"\"inspect\"","buttons":[
                {"icon":{"name":"check"},"style":"ghost","name":"允许","seal":"draft","on":yes},
                {"label":"拒绝","shortcut":"Ctrl+N","confirm":"确认拒绝？","delay_ms":600,"after_reading":true,"on":no}
            ]}).to_string();
            for payload in [rust.get(), node.as_str()] {
                let error = decode::<Banner>(payload.as_bytes()).unwrap_err();
                let problem = if yes.is_empty() || no.is_empty() { "没有动作" } else { "的动作不是完整的 JSON 值" };
                assert_eq!(error, format!("审批横幅的第 {index} 个按钮{problem}"));
            }
        }
    }

    #[test]
    fn only_actionable_request_buttons_require_an_action() {
        let reminder = Banner::new().with_buttons(vec![button("知道了")]);
        let urgent = reminder.clone().with_level(Level::Urgent);
        let with_view = reminder.clone().with_content(Some(Box::new(text("Review").into())));
        let request = with_view.clone().with_level(Level::Urgent);
        let rust = fuyu_api::raw(&request).unwrap();
        let node = r#"{"title":"","level":"urgent","content":{"text":{"spans":[{"text":"Review"}]}},
            "buttons":[{"label":"知道了","on":""}]}"#;
        for payload in [rust.get(), node] {
            assert_eq!(decode::<Banner>(payload.as_bytes()).unwrap_err(), "审批横幅的第 1 个按钮没有动作");
        }
        let body = request.with_buttons(Vec::new());
        let placeholders = body.clone().with_buttons(vec![
            button("允许").disabled(true).seals("draft"), button("拒绝").busy(true), button("稍后").on(0),
        ]);
        for card in [reminder, urgent, with_view, body, placeholders] {
            let raw = fuyu_api::raw(&card).unwrap();
            assert_eq!(decode::<Banner>(raw.get().as_bytes()).unwrap(), card);
        }
    }

    #[test]
    fn pages_and_rows_check_bytes_before_parsing_and_structure_before_delivery() {
        let mut tree = serde_json::to_vec(&Node::from(text("页"))).unwrap();
        let mut rows = serde_json::to_vec(&Rows::new().with_from(0).with_rows(vec![row_item("a", "行")])).unwrap();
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
        let banner = Banner::new().with_content(Some(Box::new(unnamed)));
        assert!(decode::<Banner>(&serde_json::to_vec(&banner).unwrap()).is_err());
        let twice = Rows::new().with_from(0).with_rows(vec![row_item("a", "甲"), row_item("a", "乙")]);
        assert!(decode::<Rows>(&serde_json::to_vec(&twice).unwrap()).is_err());
    }

    #[gpui::test]
    fn invalid_replacements_are_rejected_and_closed_banners_lose_their_page(cx: &mut gpui::TestAppContext) {
        let bad = Banner::new().with_title("new".into()).with_content(Some(Box::new(button("").into())));
        assert!(bad.validate().is_err());
        let bad_button = Banner::new().with_buttons(vec![button("")]);
        assert!(bad_button.validate().is_err());
        let (bridge, _) = Bridge::new(false);
        let at = At::new("one", Point::Banner, "question");
        cx.update(|cx| {
            bridge.views.borrow_mut().insert(at.clone(), cx.new(|_| app_render::Page::new(|_| {})));
            bridge.drawn.borrow_mut().insert(at.clone(), DrawnBanner::new(1));
            bridge.failed_banner(&at);
            assert!(!bridge.banner_drawn(&at, 1));
            bridge.pending_banners.borrow_mut().insert(at.clone(), 2);
            bridge.told(Deed::BannerClosed {
                plugin: "one".into(), id: "question".into(),
                why: app_shell_core::arbiter::banner::Closed::Dismissed,
            }, cx);
            assert!(bridge.element(&at).is_none());
            assert!(!bridge.failed.borrow().contains(&at));
            assert!(!bridge.drawn.borrow().contains_key(&at));
            assert!(!bridge.pending_banners.borrow().contains_key(&at));
        });
    }
}
