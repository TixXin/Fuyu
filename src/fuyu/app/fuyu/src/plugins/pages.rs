use std::sync::Arc;

use app_kernel::{Kernel, News, Plugin, Status, SwitchReason, SwitchSnapshot};
use app_kit::{Look, Theme, icon::IconSource};
use app_render::Event;
use app_shell_ui::{Island, PageEntry, Standing};
use fuyu_api::{Frame, Point};
use fuyu_view::{Node, Tone};
use gpui::{App, AppContext, Context, EntityId, SharedString, Window};

use super::pictures;
use super::{
    centers, convert, headers,
    bridge::{At, Bridge, Msg, page_act},
    home::HOME,
    onboarding,
    refresh::{Range, Request},
};

pub(super) fn standing(status: &Status) -> Option<Standing> {
    match status {
        Status::Off { .. } | Status::NotNeeded => None,
        Status::Idle | Status::Running => Some(Standing::Ready),
        Status::Starting | Status::Updating | Status::Waiting { .. } => Some(Standing::Starting),
        Status::Broken { .. } => Some(Standing::Stuck),
    }
}

pub(super) fn standing_for(status: &Status, target: &SwitchSnapshot) -> Option<Standing> {
    if matches!(status, Status::Broken { .. })
        && matches!(
            target.off(),
            Some(SwitchReason::User | SwitchReason::Paused | SwitchReason::Revoked)
        )
    {
        return None;
    }
    standing(status)
}

pub(super) fn first_page(kernel: &Kernel, plugin: &str) -> Option<SharedString> {
    let plugins = kernel.plugins();
    let manifest = plugins.iter().find(|one| *one.id == *plugin)?.manifest.as_ref()?;
    manifest.points.iter().find(|point| point.kind == Point::IslandPage).map(|point| convert::key(plugin, &point.id))
}

pub(super) fn pictured(assets: &dyn Fn(&str) -> Option<IconSource>, name: &str) -> IconSource {
    let drawn = name.ends_with(".svg").then(|| assets(name)).flatten();
    drawn.unwrap_or_else(|| IconSource::Name(SharedString::from(name.to_owned())))
}

pub(super) fn is_dark(cx: &App) -> bool {
    Theme::of(cx).look == Look::Dark
}

pub(super) fn opens(url: &str) -> bool {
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
                if self.kernel().is_some_and(|old| !Arc::ptr_eq(&old, &kernel)) {
                    self.reset_tray(cx);
                    self.forget_banner_rows();
                    self.escapes.take();
                }
                self.readings_ready(&kernel, cx);
                *self.kernel.borrow_mut() = Some(kernel);
                self.book(island, cx);
                self.read_all(Point::Collapsed, Self::trails, cx);
                self.read_all(Point::Line, Self::lines, cx);
                self.read_all(Point::Hover, Self::hovers, cx);
                self.banners(island, window, cx);
            }
            Msg::News(news) => self.news(news, island, window, cx),
            Msg::Told { ref at, ref event, .. } if page_act::handles(at, event) => {}
            Msg::Told { at, source, version, event } => self.heard(at, source, version, event, cx),
            Msg::Slider(input) => self.receive_slider(input, cx),
            Msg::PageAct(input) => self.receive_page(input, cx),
            Msg::Pressed { at, source, origin, event } => self.page_pressed(at, source, origin, event),
            Msg::BannerBody(input) => { self.receive_body(input, island, window, cx); }
            Msg::BannerRows { at, list, through } => self.change_banner_rows(&at, &list, through, cx),
            Msg::Seen { key, seen } => {
                if At::of(Point::IslandPage, &key).is_none_or(|at| self.wings.window_of(&at).is_none()) {
                    self.seen(&key, seen, cx);
                }
            }
            Msg::Headers { keys } => self.headers_now(&keys, cx),
            Msg::Center { key } => self.center_now(key.as_ref(), cx),
            Msg::TrayCards => {
                self.sync_tray(cx);
                self.attach_tray_cards(window, cx);
            }
            Msg::Kept(kept) => self.kept(*kept, island, window, cx),
            Msg::GlancePages(own) => island.set_own_pages(own, window, cx),
            Msg::GlanceEdited(editing) => self.glance_edited(editing, island, window, cx),
            Msg::ArrangeGlance => self.begin_arranging(island, window, cx),
            Msg::HomeSaveResult(report) => self.home_save_result(report, island, window, cx),
            Msg::Level(level) => self.level(level, cx),
            Msg::Editing(editing) => {
                if self.sync_home_hold(island, cx) != editing {
                    log::debug!("plugins: home editing notice ({editing}) differs from the current island hold");
                }
            }
            Msg::ToastOpened { plugin } => self.toast_opened(&plugin, island, window, cx),
            Msg::RetryFailed(notice) => self.show_retry_notice(notice, island, window, cx),
            Msg::RetryView(at) => {
                if at.surface.point != Point::Banner {
                    self.retry_view(at, island, window, cx);
                }
            }
            Msg::Recovery(reply) => {
                self.recovered(reply, Some(window), cx);
                cx.notify();
            }
            Msg::Drawn { at, serial, request, tree } => {
                let tree = match tree {
                    Ok(tree) if self.first_install(&at).is_some() => {
                        return self.queue_install(at, serial, request.escaped, tree, cx);
                    }
                    result => result,
                };
                let retry = tree.as_ref().is_err_and(|issue| issue.automatic());
                let Some((request, owner)) = self.completed(&at, serial, *request, retry, cx) else { return };
                if at.surface.point == Point::Tray {
                    self.tray_drawn(at, owner, tree, window, cx);
                } else if let Some((piece, _)) = request.widget {
                    if super::faces::surface_of(&piece) != at { return; }
                    self.install_widget(&piece, tree.map(|tree| *tree), Some(owner), window, cx);
                } else {
                    let failed = tree.is_err();
                    let tree = if at.surface.point == Point::Window {
                        tree.unwrap_or_else(|issue| Box::new(self.failure_node(&at, issue)))
                    } else {
                        self.failed.borrow_mut().remove(&at);
                        tree.unwrap_or_else(|issue| Box::new(self.failed_tree(&at, issue)))
                    };
                    self.in_window(&at, window, cx, |window, cx| {
                        let escape = self.prepare_escape(&at, &tree, window, request.escaped, &owner);
                        self.prepare_window_page(&at, &owner, cx);
                        self.install(&at, *tree, window, cx, |source| {
                            if at.surface.point == Point::Window {
                                self.record_page(&at, source, Some(owner), failed, None);
                            } else {
                                self.refresh.borrow_mut().installed_rows(&at, source, (!failed).then_some(owner));
                            }
                            self.install_escape(&at, source, escape);
                        });
                    });
                }
                cx.notify();
            }
            Msg::Built { plugin, failure } => {
                self.built(plugin, failure, window, cx);
                cx.notify();
            }
            Msg::Rows { load, rows } => self.receive_rows(load, rows, window, cx),
        }
    }

    fn news(&self, news: News, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        match news {
            News::Placed { plugin, surface } => self.placed(&At { plugin, surface }, island, window, cx),
            News::Changed { plugin, surface, list } => {
                let at = At { plugin, surface };
                if let Some(list) = list {
                    if at.surface.point != Point::Banner
                        && let Some((target, view, _)) = self.target(&at)
                        && self.active(&target)
                        && (view.read(cx).list(&list).is_some() || view.read(cx).grid(&list).is_some())
                    {
                        self.invalidate_rows(&target, &view, &list, cx);
                    }
                } else if at.surface.point == Point::Widget {
                    self.redraw_widgets(&at, cx);
                } else if at.surface.point == Point::Tray {
                    self.tray_changed(at, cx);
                } else if self.shown.borrow().contains(&at) {
                    self.render(at, cx);
                }
            }
            News::Edit { plugin, origin, surface, key, edit } => {
                if let Some((at, view, own)) = self.target(&At { plugin, surface }) {
                    self.in_face(&at, own, window, cx, |window, cx| {
                        if self.kernel().is_some_and(|kernel| origin.is_current(&kernel, &at.plugin)) {
                            view.update(cx, |page, cx| page.edit(&key, edit, window, cx));
                        }
                    });
                }
            }
            News::Live { plugin, origin, name, seq, value } => self.live_reading(plugin, origin, name, seq, value, cx),
            News::WidgetUpdate { plugin, instance, expected_revision, patch } => self.receive_widget_update(&plugin, &instance, expected_revision, patch, cx),
            News::Hold { plugin, page, held } => self.hold(At::new(&plugin, Point::IslandPage, &page), held, island, cx),
            News::Stay { plugin, on } => island.set_busy(&plugin, on, window, cx),
            News::Plugins => {
                self.prune_banner_rows();
                self.book(island, cx);
            }
            News::Status { plugin, status } => {
                if matches!(status, Status::Starting | Status::Idle) {
                    self.reset_sources(&plugin, cx);
                } else if matches!(status, Status::Running | Status::Updating | Status::Waiting { .. }) {
                    self.expire_readings(&plugin, cx);
                }
                if matches!(status, Status::Updating) {
                    self.svgs.forget(&plugin);
                }
                if matches!(status, Status::Off { .. } | Status::Broken { .. } | Status::NotNeeded) {
                    self.forget_tray_plugin(&plugin, cx);
                    self.refresh.borrow_mut().stop(&plugin);
                    self.escapes.borrow_mut().stop(&plugin);
                    self.recovery.forget(&plugin);
                    self.failed.borrow_mut().retain(|at| at.plugin != plugin);
                    self.failures.borrow_mut().remove(&plugin);
                    self.pictures.stop(&plugin, cx);
                    self.svgs.forget(&plugin);
                    self.stop_live(&plugin, cx);
                    self.rooms.borrow_mut().retain(|at, _| at.plugin != plugin);
                    self.owners.borrow_mut().retain(|at, _| at.plugin != plugin);
                    self.trees.borrow_mut().retain(|at| at.plugin != plugin);
                    self.views.borrow_mut().retain(|at, _| at.plugin != plugin);
                    self.drawn.borrow_mut().retain(|at, _| at.plugin != plugin);
                    self.bodies.borrow_mut().retain(|at, _| at.plugin != plugin);
                    self.pending_banners.borrow_mut().retain(|at, _| at.plugin != plugin);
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
            News::FoldRequested { plugin, by_user } => self.fold_requested(plugin.as_deref(), || by_user, island, window, cx),
            News::FoldByUser { plugin, action } => self.fold_requested(plugin.as_deref(), || action.is_recent(), island, window, cx),
            News::OpenWindow { plugin, window: id, at } => {
                if !id.action_expired() {
                    self.open_popup(&plugin, id, at, cx);
                }
            }
            News::CloseWindow { plugin, window: id } => self.close_popup(&plugin, &id, cx),
            News::Settings { .. } => {}
            News::Commands => self.sync_tray(cx),
            News::Log { plugin, line } => log::debug!("plugins: {plugin}: {line}"),
            News::Trouble { .. } => {}
        }
    }

    pub(super) fn invalidate_rows(&self, at: &At, view: &gpui::Entity<app_render::Page>, list: &str, cx: &mut App) {
        self.refresh.borrow_mut().change(at, Some(list));
        self.pictures.invalidate(at, cx);
        cx.update_entity(view, |page, cx| page.rows_changed(list, cx));
    }

    pub(super) fn heard(&self, at: At, source: EntityId, version: u64, event: Event, cx: &mut App) {
        if super::live::drive::handles(&at, &event) { return; }
        if at.surface.point == Point::Banner && matches!(event, Event::Act(_) | Event::Press { .. }) {
            return;
        }
        let Some((view, _)) = self.face(&at).filter(|(view, _)| view.entity_id() == source) else { return };
        if self.failed.borrow().contains(&at) {
            if let Event::Press { act, .. } | Event::Act(act) = event {
                self.retry_failed(&at, &act.action);
            }
            return;
        }
        let Some(kernel) = self.kernel() else { return };
        match event {
            Event::Act(act) => kernel.act(&at.plugin, at.surface, act),
            Event::Press { act, seal } => kernel.press(&at.plugin, at.surface, act, seal),
            Event::Rows { list, from, to } => {
                self.request_rows(&kernel, at, &view, Range { source, version, list, from, to }, cx);
            }
            Event::Drive { channel: writer, value, final_value } => self.drive(&at, writer, value, final_value, cx),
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
        self.redraw_card_pages(cx);
    }

    pub(super) fn render(&self, at: At, cx: &mut App) {
        self.render_page(at, false, cx);
    }

    pub(super) fn render_page(&self, at: At, manual: bool, cx: &mut App) {
        let Some(request) = self.page_request(&at, cx) else { return };
        self.request_from(at, request, manual, cx);
    }

    pub(super) fn page_request(&self, at: &At, cx: &mut App) -> Option<Request> {
        if self.is_web_window(at) { return None; }
        let measured = self.rooms.borrow().get(at).copied();
        let (width, height) = match at.surface.point {
            Point::Header => (measured.map_or(640, |room| room.0), headers::ROW),
            Point::Center => centers::FRAME,
            Point::Onboarding => (self.board().map_or(560, |board| board.read(cx).step_width() as u32), onboarding::HEIGHT),
            Point::Tray => app_shell_ui::tray::CARD_ROOM,
            _ => self.wings.room_of(at).or(measured)?,
        };
        let dark = match at.surface.point {
            Point::Window if self.active(at) => self.taskbar_dark(at, cx),
            _ => None,
        };
        let frame = Frame::new(width, height, dark.unwrap_or_else(|| is_dark(cx)));
        let escaped = self.escaped(at);
        Some(Request { frame, escaped, widget: None, retry: false })
    }

    fn built(&self, plugin: Arc<str>, failure: Option<String>, window: &mut Window, cx: &mut Context<Island>) {
        let Some(said) = failure else {
            self.failures.borrow_mut().remove(&plugin);
            return;
        };
        log::warn!("plugins: the last build of {plugin} failed");
        let title = if self.chinese.get() { "这次没编过，下面还是上一份" } else { "The last build failed; what is below is the previous one" };
        let said = fuyu_view::text(said).with_selectable(true);
        let tree = fuyu_view::column([Node::from(fuyu_view::text(title).tone(Tone::Danger).bold()), said.into()]);
        let view = self.failures.borrow_mut().entry(plugin).or_insert_with(|| cx.new(|_| app_render::Page::new(|_| {}))).clone();
        cx.update_entity(&view, |page, cx| page.set(tree.into(), window, cx));
    }

    pub(super) fn page_seen(&self, key: SharedString, seen: bool) {
        if !seen && let Some(at) = At::of(Point::IslandPage, &key) && self.wings.window_of(&at).is_none() {
            self.refresh.borrow_mut().cancel(&at);
            self.dropped.borrow_mut().remove(&at);
            self.escape_forgotten(&at);
        }
        drop(self.inbox.unbounded_send(Msg::Seen { key, seen }));
    }

    pub(super) fn seen(&self, key: &str, seen: bool, cx: &mut App) {
        if key == HOME {
            return self.home_seen(seen, cx);
        }
        if key == super::home::glance::GLANCE {
            return self.arranging_seen(seen, cx);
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
            if at.surface.point == Point::Tray && self.tray_saved(at) {
                return;
            }
            if let Some(page) = self.element(at) {
                self.bind(at, &page, cx);
            }
            self.render(at.clone(), cx);
        } else {
            self.forget_surface(at, cx);
        }
    }

    pub(super) fn forget_surface(&self, at: &At, cx: &mut App) {
        self.shown.borrow_mut().remove(at);
        self.dropped.borrow_mut().remove(at);
        self.refresh.borrow_mut().cancel(at);
        self.pictures.forget(at, cx);
        self.unbind(at, cx);
        self.escape_forgotten(at);
    }

    #[cfg(test)]
    pub(super) fn entries(&self, _kernel: &Kernel, plugin: &Plugin) -> Vec<PageEntry> {
        self.entries_with_standing(plugin, standing(&plugin.status))
    }

    pub(super) fn entries_for(&self, plugin: &Plugin, target: &SwitchSnapshot) -> Vec<PageEntry> {
        self.entries_with_standing(plugin, standing_for(&plugin.status, target))
    }

    fn entries_with_standing(&self, plugin: &Plugin, standing: Option<Standing>) -> Vec<PageEntry> {
        let (Some(standing), Some(manifest)) = (standing, &plugin.manifest) else { return Vec::new() };
        let locale = self.locale();
        let assets = self.svgs.of(plugin);
        let replaced = matches!(plugin.status, Status::Updating | Status::Starting);
        let drawn = |id: &str| self.views.borrow().contains_key(&At::new(&plugin.id, Point::IslandPage, id));
        if replaced {
            self.replacing.borrow_mut().insert(plugin.id.to_string());
        } else {
            self.replacing.borrow_mut().remove(&*plugin.id.to_string());
        }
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
        let paired = kernel.plugins_with_switches();
        self.retries.borrow_mut().sync(&paired, self.locale());
        let plugins: Vec<_> = paired.iter().map(|(plugin, _)| plugin.clone()).collect();
        let mut pages = paired
            .iter()
            .flat_map(|(plugin, target)| self.entries_for(plugin, target))
            .collect();
        let mut headers = headers::entries(&plugins);
        self.furnish_with(&kernel, &paired, &plugins, &mut pages, &mut headers, cx);
        island.set_pages(pages, cx);
        island.set_headers(headers, cx);
        island.set_center(centers::entry(&plugins), cx);
        self.sync_windows(cx);
        self.sync_wings(cx);
        island.set_sides(self.wing_sides(), cx);
        self.sync_tray(cx);
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::atomic::Ordering, time::Duration};

    use app_kernel::{Limits, News, Patience, Why};
    use fuyu_api::{Caller, Failure, Inbound, Outbound, Surface, UserAct};
    use fuyu_contracts_plugins::commands::{CommandsV1, Run};
    use serde_json::json;

    use crate::offer::fake::{World, lock, plain, quick};

    const SOURCE: &str = "@a/source";
    const TARGET: &str = "@b/target";
    const NODE: &str = r#"
runtime = "node"
points = [
  { kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } },
  { kind = "plugin-window/v1", id = "pop", title = { zh = "窗", en = "Window" }, window = "popup" }
]
commands = [
  { id = "open", title = { zh = "开", en = "Open" }, opens_island = true },
  { id = "popup", title = { zh = "窗", en = "Window" }, view = "pop", opens_island = true },
  { id = "work", title = { zh = "做", en = "Work" } },
  { id = "fail", title = { zh = "错", en = "Fail" } }
]
"#;

    #[tokio::test]
    async fn a_command_keeps_its_origin_through_the_next_plugins_calls() {
        let world = World::with(Limits { depth: 3, ..quick() });
        app_system_all::plugins(&world.kernel).unwrap();
        world.fakes.node.store(true, Ordering::SeqCst);
        world.fakes.script("source", || plain(&[], |message, out| {
            match message {
                Inbound::Act { seq, .. } => {
                    out.call("commands/v1", "run", json!({"plugin": TARGET, "id": "open"}), Some(*seq));
                }
                Inbound::Visible { visible: true, .. } => {
                    out.call("commands/v1", "run", json!({"plugin": TARGET, "id": "open"}), None);
                }
                Inbound::Command { id, .. } => out.done(*id, json!(null)),
                _ => {}
            }
            Ok(())
        }));
        let (send, mut replies) = tokio::sync::mpsc::unbounded_channel();
        world.fakes.script("target", move || {
            let send = send.clone();
            plain(&[], move |message, out| {
                match message {
                    Inbound::Command { id, command, input } => {
                        assert!(input.is_none());
                        if command == "fail" {
                            out.said.push(Outbound::Failed { id: *id, failure: Failure::new("failed", "declined") });
                            return Ok(());
                        }
                        if command == "open" {
                            out.call("island/v1", "close", json!(null), Some(*id));
                            out.call("island/v1", "open_window", json!({"window": "pop"}), Some(*id));
                            out.call("commands/v1", "run", json!({"plugin": SOURCE, "id": "back"}), Some(*id));
                        }
                        out.done(*id, json!(null));
                    }
                    Inbound::Failed { failure, .. } => send.send(Some(failure.code.clone())).unwrap(),
                    Inbound::Done { .. } => send.send(None).unwrap(),
                    _ => {}
                }
                Ok(())
            })
        });
        world.install(SOURCE, "source", r#"commands = [{ id = "back", title = { zh = "回", en = "Back" } }]"#).await;
        let folder = world.package(TARGET, "1.0.0", "target", NODE);
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        world.kernel.install(folder, false, Patience::User).await.unwrap();
        let commands = world.kernel.service::<CommandsV1>();
        let run = |id: &str| Run::new(TARGET.into(), id.into());
        let source = || Caller::of(&SOURCE.into());
        for by_user in [true, false] {
            lock(&world.news).clear();
            if by_user {
                world.kernel.press(SOURCE, Surface::page("p"), UserAct::default(), "seal".into());
            } else {
                world.kernel.visible(SOURCE, Surface::page("p"), true);
            }
            let mut errors = Vec::new();
            for _ in 0..3 {
                let reply = tokio::time::timeout(Duration::from_secs(5), replies.recv()).await.unwrap().unwrap();
                errors.extend(reply);
            }
            errors.sort();
            let mut expected = vec![Failure::BAD_PARAMS];
            if !by_user {
                expected.push(Failure::UNSUPPORTED);
            }
            assert_eq!(errors, expected);
            let news = lock(&world.news);
            assert!(news.iter().any(|n| matches!(n, News::Open { plugin, page, by_user: user }
                if &**plugin == TARGET && page == "main" && *user == by_user)));
            assert!(news.iter().any(|n| match n {
                News::FoldByUser { plugin: Some(plugin), .. } => &**plugin == TARGET && by_user,
                News::FoldRequested { plugin: Some(plugin), by_user: false } => &**plugin == TARGET && !by_user,
                _ => false,
            }));
            assert_eq!(news.iter().any(|n| matches!(n, News::OpenWindow { .. })), by_user);
        }
        let deep = source().with_path(vec![SOURCE.into(), "@c/one".into(), "@c/two".into()]);
        lock(&world.news).clear();
        for caller in [deep, Caller::of(&TARGET.into())] {
            assert!(commands.run(caller.with_by_user(true), run("popup")).await.unwrap_err().is(Failure::BAD_PARAMS));
        }
        commands.run(source(), run("work")).await.unwrap();
        commands.run(source(), run("popup")).await.unwrap();
        assert_eq!(world.heard(TARGET, r#""command":"work""#), 1);
        assert_eq!(world.heard(TARGET, r#""command":"popup""#), 1);
        assert_eq!(commands.run(source(), run("fail")).await.unwrap_err(), Failure::new("failed", "declined"));
        assert!(!lock(&world.news).iter().any(|n| matches!(n, News::Open { .. } | News::OpenWindow { .. })));
        commands.run(source().with_by_user(true), run("popup")).await.unwrap();
        assert!(lock(&world.news).iter().any(|n| matches!(n, News::OpenWindow { window, .. } if window == "pop")));
        world.kernel.turn_off(TARGET, Why::User).await.unwrap();
        assert!(commands.run(source(), run("work")).await.unwrap_err().is(Failure::NOT_FOUND));
        world.kernel.close().await;
    }
}
