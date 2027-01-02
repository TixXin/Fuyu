use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    rc::{Rc, Weak},
    time::Duration,
};

use app_kernel::{Kernel, Placed, Plugin, Status};
use app_kit::icon::IconSource;
use app_shell_core::{
    pages::layout::{PageLayout, Sides, arrange},
    place::Edge,
    wing::{WingEdge, WingSettings},
};
use app_shell_ui::{
    Host, PageEntry, RetryOffer,
    wing::{SideWing, WingButton, WingDeed, WingHost},
};
use fuyu_api::{Point, WingAction};
use gpui::{AnyElement, AnyWindowHandle, App, AppContext, Entity, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString, Size, StatefulInteractiveElement, Styled, Window, div};
use serde_json::{Value, json};

use super::{
    bridge::{At, Bridge},
    convert,
    home::HOME,
    pages::pictured,
};

const BUTTONS: usize = 6;
const BUTTONS_EACH: usize = 4;

type Keep = Rc<dyn Fn(WingSettings, &mut App)>;
type AskSettings = Box<dyn Fn(&mut App)>;
type Run = Rc<dyn Fn(String, String, Option<Value>, &mut App)>;

struct Press {
    plugin: String,
    command: String,
    id: String,
    tells: bool,
}

impl Press {
    fn input(&self, edge: WingEdge) -> Option<Value> {
        self.tells.then(|| json!({ "edge": edge, "id": self.id }))
    }
}

#[derive(Debug, PartialEq)]
struct Quick {
    id: String,
    action: WingAction,
    tells: bool,
}

fn overlay(base: &mut WingAction, over: WingAction) {
    for (kept, new) in [(&mut base.name, over.name), (&mut base.icon, over.icon), (&mut base.command, over.command)] {
        if !new.is_empty() {
            *kept = new;
        }
    }
    (base.tone, base.active) = (over.tone, over.active);
}

fn quick(mut declared: Vec<Quick>, mut placed: Vec<(String, WingAction)>) -> Vec<Quick> {
    placed.sort_by(|one, other| one.0.cmp(&other.0));
    for (id, action) in placed {
        match declared.iter().position(|known| known.id == id) {
            Some(at) if action.hidden => {
                declared.remove(at);
            }
            Some(at) => {
                declared[at].tells = true;
                overlay(&mut declared[at].action, action);
            }
            None if !action.hidden => declared.push(Quick { id, action, tells: true }),
            None => {}
        }
    }
    declared
}

fn keyed(plugin: &str, quick: &Quick) -> SharedString {
    let mut hasher = DefaultHasher::new();
    (&quick.action.name, &quick.action.icon, &quick.action.command).hash(&mut hasher);
    format!("{plugin}#{}#{:x}", quick.id, hasher.finish()).into()
}

struct Shown {
    window: AnyWindowHandle,
    room: (u32, u32),
}

#[derive(Default)]
pub(super) struct Wings {
    settings: RefCell<WingSettings>,
    pub(in crate::plugins) sides: RefCell<HashMap<WingEdge, Entity<SideWing>>>,
    selections: RefCell<HashMap<WingEdge, pending::Selection>>,
    shown: RefCell<HashMap<At, Shown>>,
    island_on: Cell<Option<WingEdge>>,
    keep: RefCell<Option<Keep>>,
    choose: RefCell<Option<AskSettings>>,
    run: RefCell<Option<Run>>,
    pressable: RefCell<HashMap<SharedString, Press>>,
}

struct Beside(Weak<Bridge>);

fn whole(size: Size<Pixels>) -> (u32, u32) {
    (f32::from(size.width).max(0.0) as u32, f32::from(size.height).max(0.0) as u32)
}

fn docked(entries: &[PageEntry], layout: &PageLayout, sides: Sides, edge: WingEdge) -> Vec<PageEntry> {
    let keys: Vec<&str> = entries.iter().map(|entry| entry.key.as_ref()).collect();
    let here = |key: &String| !layout.is_hidden(key) && layout.dock(key, sides) == edge.dock();
    let order = arrange(&keys, &layout.order).into_iter().filter(here);
    order
        .filter_map(|key| {
            let mut entry = entries.iter().find(|entry| entry.key.as_ref() == key.as_str())?.clone();
            if let Some(name) = layout.name(&key) {
                entry.title = name.to_owned().into();
            }
            if let Some(icon) = layout.icon(&key).filter(|icon| app_kit::has_icon(icon)) {
                entry.icon = IconSource::Name(icon.to_owned().into());
            }
            Some(entry)
        })
        .collect()
}

impl WingHost for Beside {
    fn page(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        let Some(bridge) = self.0.upgrade() else { return div().into_any_element() };
        bridge.beside_page(page, size, window, cx)
    }

    fn page_retry(&self, page: &PageEntry, _: &App) -> RetryOffer {
        self.0.upgrade().map_or(RetryOffer::Unavailable, |bridge| bridge.retry_offer(&page.plugin))
    }

    fn seen(&self, page: &SharedString, size: Option<Size<Pixels>>, window: &mut Window, cx: &mut App) {
        let Some(bridge) = self.0.upgrade() else { return };
        let window = window.window_handle();
        if let Some(size) = size {
            let Some(at) = At::of(Point::IslandPage, page) else { return };
            bridge.bind_window(&at, window, cx);
            bridge.wings.shown.borrow_mut().insert(at, Shown { window, room: whole(size) });
            bridge.seen(page, true, cx);
        } else {
            bridge.hide_wing_page(page, window, false, cx);
        }
    }

    fn window_lost(&self, page: &SharedString, window: AnyWindowHandle, cx: &mut App) {
        if let Some(bridge) = self.0.upgrade() {
            bridge.hide_wing_page(page, window, true, cx);
        }
    }

    fn told(&self, edge: WingEdge, deed: WingDeed, cx: &mut App) {
        let Some(bridge) = self.0.upgrade() else { return };
        match deed {
            WingDeed::Changed(settings) => {
                let mut current = bridge.wings.settings.borrow_mut();
                *current.side_mut(edge) = settings.side(edge).clone();
                let saved = current.clone();
                drop(current);
                let keep = bridge.wings.keep.borrow().clone();
                if let Some(keep) = keep {
                    keep(saved, cx);
                }
            }
            WingDeed::Retry(plugin) => bridge.retry(plugin.to_string(), cx),
            WingDeed::Pressed(key) => {
                let press = bridge.wings.pressable.borrow().get(&key).map(|press| (press.plugin.clone(), press.command.clone(), press.input(edge)));
                let run = bridge.wings.run.borrow().clone();
                if let Some((plugin, command, input)) = press
                    && let Some(run) = run
                {
                    run(plugin, command, input, cx);
                }
            }
            WingDeed::SettingsWanted => {
                if let Some(open) = bridge.wings.choose.borrow().as_ref() {
                    open(cx);
                }
            }
        }
    }

    fn escape(&self, page: &SharedString, cx: &mut App) -> bool {
        self.0.upgrade().is_some_and(|bridge| bridge.escape(page, cx))
    }

    fn takes_files(&self, page: &SharedString, cx: &App) -> bool {
        self.0.upgrade().is_some_and(|bridge| bridge.takes_files(page, cx))
    }

    fn files_dropped(&self, page: &SharedString, paths: Vec<PathBuf>, cx: &mut App) {
        if let Some(bridge) = self.0.upgrade() {
            bridge.files_dropped(page, paths, cx);
        }
    }
}

fn read_action(placed: &Placed) -> Option<(String, WingAction)> {
    match serde_json::from_str(placed.content.get()) {
        Ok(action) => Some((placed.surface.id.clone(), action)),
        Err(error) => {
            log::warn!("{}: the wing action {} cannot be read: {error}", placed.plugin, placed.surface.id);
            None
        }
    }
}

impl Wings {
    fn sides_on(&self) -> Sides {
        self.settings.borrow().sides(self.island_on.get())
    }

    pub(super) fn all(&self) -> Vec<Entity<SideWing>> {
        self.sides.borrow().values().cloned().collect()
    }

    pub(super) fn shows_drawer_in(&self, window: AnyWindowHandle, cx: &App) -> bool {
        self.sides
            .borrow()
            .values()
            .any(|wing| wing.read(cx).shows_drawer_in(window))
    }

    pub(super) fn window_of(&self, at: &At) -> Option<AnyWindowHandle> {
        self.shown.borrow().get(at).map(|shown| shown.window)
    }

    pub(super) fn room_of(&self, at: &At) -> Option<(u32, u32)> {
        self.shown.borrow().get(at).map(|shown| shown.room)
    }
}

impl Bridge {
    pub fn keeps_wings(
        &self,
        keep: impl Fn(WingSettings, &mut App) + 'static,
        choose: impl Fn(&mut App) + 'static,
        run: impl Fn(String, String, Option<Value>, &mut App) + 'static,
    ) {
        *self.wings.run.borrow_mut() = Some(Rc::new(run));
        *self.wings.keep.borrow_mut() = Some(Rc::new(keep));
        *self.wings.choose.borrow_mut() = Some(Box::new(choose));
    }

    pub fn set_wings(&self, settings: WingSettings, cx: &mut App) {
        self.wings.settings.replace(settings.cleaned());
        self.sync_wings(cx);
    }

    pub fn wing_sides(&self) -> Sides {
        self.wings.sides_on()
    }

    pub fn wing_screens_changed(&self, cx: &mut App) {
        let sides: Vec<_> = self.wings.sides.borrow().values().cloned().collect();
        for wing in sides {
            wing.update(cx, SideWing::screens_changed);
        }
    }

    pub fn look_at_wings(&self, island: Option<Edge>, never: &[String], at: Duration, cx: &mut App) -> bool {
        let edge = match island {
            Some(Edge::Left) => Some(WingEdge::Left),
            Some(Edge::Right) => Some(WingEdge::Right),
            _ => None,
        };
        let moved = self.wings.island_on.replace(edge) != edge;
        if moved {
            self.sync_wings(cx);
        }
        let sides: Vec<_> = self.wings.sides.borrow().values().cloned().collect();
        for wing in sides {
            wing.update(cx, |wing, cx| wing.look_above(never, at, cx));
        }
        moved
    }

    pub(super) fn opens_in_a_wing(&self, page: &str, by_user: bool, cx: &mut App) -> bool {
        let target = self.wings.sides.borrow().iter()
            .find(|(_, wing)| wing.read(cx).has(page))
            .map(|(&edge, wing)| (edge, wing.clone()));
        let Some((edge, wing)) = target else { return false };
        if let Some(request) = self.wings.request(edge, &wing, page, by_user, cx) {
            wing.update(cx, |wing, cx| wing.open_page(&request.page, request.keyboard, cx));
        }
        true
    }

    pub(super) fn sync_wings(&self, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        let (settings, sides) = (self.wings.settings.borrow().clone(), self.wings.sides_on());
        let paired = kernel.plugins_with_switches();
        self.retries.borrow_mut().sync(&paired, self.locale());
        let plugins: Vec<_> = paired.iter().map(|(plugin, _)| plugin.clone()).collect();
        let mut entries: Vec<PageEntry> = paired
            .iter()
            .flat_map(|(plugin, target)| self.entries_for(plugin, target))
            .collect();
        if self.board().is_some() {
            entries.insert(0, self.home_entry());
        }
        let buttons = self.wing_buttons(&kernel, &plugins);
        for edge in WingEdge::BOTH {
            let on = match edge {
                WingEdge::Left => sides.left,
                WingEdge::Right => sides.right,
            };
            let there = self.wings.sides.borrow().get(&edge).cloned();
            if !on {
                self.wings.selections.borrow_mut().remove(&edge);
                if let Some(wing) = there {
                    wing.update(cx, |wing, cx| wing.set_settings(settings.clone(), false, cx));
                    self.wings.sides.borrow_mut().remove(&edge);
                }
                continue;
            }
            let wing = there.unwrap_or_else(|| {
                let wing = cx.new(|cx| SideWing::new(edge, self.wing_host(edge, cx), cx));
                self.wings.sides.borrow_mut().insert(edge, wing.clone());
                wing
            });
            let pages = docked(&entries, &self.tray_layout.borrow(), sides, edge);
            let buttons = buttons.clone();
            wing.update(cx, |wing, cx| {
                self.wings.recheck(edge, cx.entity_id(), wing);
                wing.set_pages(pages, buttons, cx);
                wing.set_settings(settings.clone(), true, cx);
                self.wings.recheck(edge, cx.entity_id(), wing);
            });
        }
    }

    pub(super) fn sync_wing_buttons(&self, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        let buttons = self.wing_buttons(&kernel, &kernel.plugins());
        let sides: Vec<_> = self.wings.sides.borrow().values().cloned().collect();
        for wing in sides {
            wing.update(cx, |wing, cx| wing.set_buttons(buttons.clone(), cx));
        }
    }

    fn wing_buttons(&self, kernel: &Kernel, plugins: &[Plugin]) -> Vec<WingButton> {
        let placed = kernel.placed(Point::SideDock);
        let up = plugins.iter().filter(|plugin| !matches!(plugin.status, Status::Off { .. } | Status::Broken { .. }));
        let mut pressable = HashMap::new();
        let mut buttons = Vec::new();
        for plugin in up {
            let Some(manifest) = &plugin.manifest else { continue };
            let assets = self.svgs.of(plugin);
            let known = |command: &str| manifest.commands.iter().any(|known| known.id == command);
            let declared = manifest.points.iter().filter(|point| point.kind == Point::SideDock).filter_map(|point| {
                let command = point.extra.get("command").and_then(Value::as_str).filter(|command| known(command))?;
                let icon = point.icon.as_deref().unwrap_or(&manifest.icon);
                let action = WingAction::new(point.title.get(self.locale()), icon, command);
                let tells = point.extra.get("edge").and_then(Value::as_bool).unwrap_or(false);
                Some(Quick { id: point.id.clone(), action, tells })
            });
            let mine = placed.iter().filter(|one| *one.plugin == *plugin.id).filter_map(read_action);
            let shown = quick(declared.collect(), mine.collect()).into_iter().filter_map(|mut quick| {
                if !known(&quick.action.command) || quick.action.name.is_empty() {
                    log::warn!("{}: the wing action {} needs a name and a declared command", plugin.id, quick.id);
                    return None;
                }
                if quick.action.icon.is_empty() {
                    quick.action.icon = manifest.icon.clone();
                }
                Some(quick)
            });
            for quick in shown.take(BUTTONS_EACH) {
                if buttons.len() == BUTTONS {
                    break;
                }
                let key = keyed(&plugin.id, &quick);
                buttons.push(WingButton {
                    key: key.clone(),
                    name: quick.action.name.into(),
                    icon: pictured(&assets, &quick.action.icon),
                    tone: convert::marked(quick.action.tone),
                    active: quick.action.active,
                });
                pressable.insert(key, Press { plugin: plugin.id.to_string(), command: quick.action.command, id: quick.id, tells: quick.tells });
            }
        }
        self.wings.pressable.replace(pressable);
        buttons
    }

    fn beside_page(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        if page.key == HOME {
            return self.home_page(size, cx);
        }
        let Some(at) = At::of(Point::IslandPage, &page.key) else { return div().into_any_element() };
        let handle = window.window_handle();
        if self.wings.window_of(&at) != Some(handle) || self.owners.borrow().get(&at) != Some(&handle) {
            return div().into_any_element();
        }
        self.lower_foot(&at, cx);
        let made = self.page(page, size, window, cx);
        let room = whole(size);
        let other = self.wings.shown.borrow_mut().get_mut(&at).is_some_and(|shown| std::mem::replace(&mut shown.room, room) != room);
        if other {
            self.render(at, cx);
        }
        div().id(SharedString::from(format!("wing-page {}", page.key))).size_full().overflow_y_scroll().child(made).into_any_element()
    }

    fn hide_wing_page(&self, page: &str, window: AnyWindowHandle, lost: bool, cx: &mut App) {
        let Some(at) = At::of(Point::IslandPage, page) else { return };
        if self.wings.window_of(&at) != Some(window) {
            return;
        }
        self.wings.shown.borrow_mut().remove(&at);
        self.wings.forget_report(page, window, lost);
        let owner = self.owners.borrow().get(&at).copied();
        match owner {
            Some(owner) if owner == window => {
                self.owners.borrow_mut().remove(&at);
                self.forget_window_controls(&at);
                self.seen(page, false, cx);
            }
            None => {
                self.shown.borrow_mut().remove(&at);
                self.escape_forgotten(&at);
            }
            Some(_) => {}
        }
    }

    fn forget_window_controls(&self, at: &At) {
        self.trees.borrow_mut().remove(at);
        self.views.borrow_mut().remove(at);
        self.rooms.borrow_mut().remove(at);
        self.takes.borrow_mut().remove(at);
        self.dropped.borrow_mut().remove(at);
    }

    pub(super) fn bind_window(&self, at: &At, window: AnyWindowHandle, cx: &mut App) {
        if let Some(wing) = self.wings.window_of(at).filter(|wing| *wing != window) {
            self.wings.shown.borrow_mut().remove(at);
            self.wings.forget_report(&at.name(), wing, false);
        }
        let before = self.owners.borrow_mut().insert(at.clone(), window);
        if before.is_some_and(|before| before != window) {
            self.forget_window_controls(at);
            self.refresh.borrow_mut().cancel(at);
            self.pictures.forget(at, cx);
            self.escape_forgotten(at);
            self.unbind(at, cx);
        }
    }
}

#[cfg(test)]
mod actions_tests;
#[cfg(test)]
mod layout_tests;
mod pending;
mod welcome;
#[cfg(test)]
mod window_loss;

#[cfg(test)]
mod tests {
    use app_shell_core::pages::layout::Dock;
    use app_shell_ui::Standing;

    use super::*;

    pub(super) fn page(key: &str) -> PageEntry {
        PageEntry {
            key: key.to_owned().into(),
            plugin: "@a/one".into(),
            title: key.to_owned().into(),
            icon: "house".into(),
            rank: None,
            height: None,
            takes_files: false,
            standing: Standing::Ready,
        }
    }

    #[test]
    fn a_side_holds_the_pages_put_there_in_the_order_of_the_user() {
        let mut layout = PageLayout { order: vec!["c".into(), "a".into(), "b".into(), "d".into()], hidden: vec!["b".into()], ..PageLayout::default() };
        layout.docks.extend([("a".to_owned(), Dock::Right), ("b".to_owned(), Dock::Right), ("c".to_owned(), Dock::Right), ("d".to_owned(), Dock::Left)]);
        layout.names.insert("a".into(), "Mine".into());
        let entries = ["a", "b", "c", "d", "e"].map(page);
        let titles = |sides, edge| -> Vec<String> { docked(&entries, &layout, sides, edge).into_iter().map(|page| page.title.to_string()).collect() };
        let both = Sides { left: true, right: true };
        assert_eq!(titles(both, WingEdge::Right), ["c", "Mine"]);
        assert_eq!(titles(both, WingEdge::Left), ["d"]);
        assert!(titles(Sides::default(), WingEdge::Right).is_empty());
    }

    #[test]
    fn docked_ignores_unknown_layout_icons_and_keeps_known_ones() {
        let mut layout = PageLayout::default();
        layout.docks.extend([("a".to_owned(), Dock::Right), ("b".to_owned(), Dock::Right)]);
        layout.icons.insert("a".into(), "star".into());
        layout.icons.insert("b".into(), "unknown-legacy-icon".into());
        let entries = ["a", "b"].map(page);
        let pages = docked(&entries, &layout, Sides { left: false, right: true }, WingEdge::Right);
        assert_eq!(pages[0].icon, IconSource::Name("star".into()));
        assert_eq!(pages[1].icon, IconSource::Name("house".into()));
    }

    #[gpui::test]
    fn both_wings_get_the_first_available_screen_without_an_island(cx: &mut gpui::TestAppContext) {
        use app_shell_core::place::Rect;
        use app_shell_ui::wing::{Ground, Seen};

        let (bridge, _) = Bridge::new(false);
        let desktop = Rc::new(RefCell::new(Seen::default()));
        cx.update(|cx| {
            app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
            for edge in WingEdge::BOTH {
                let eyes = desktop.clone();
                let host = Rc::new(Beside(Rc::downgrade(&bridge)));
                let wing = cx.new(|cx| {
                    let mut wing = SideWing::seeing(Rc::new(move || eyes.borrow().clone()), edge, host, cx);
                    let mut settings = WingSettings::default();
                    settings.side_mut(edge).on = true;
                    settings.side_mut(edge).pinned = true;
                    wing.set_settings(settings, true, cx);
                    wing
                });
                bridge.wings.sides.borrow_mut().insert(edge, wing);
            }
        });
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
        let screen = Rect::new(0, 0, 1440, 900);
        desktop.borrow_mut().screens.push(Ground { frame: screen, work: screen, scale: 1.0 });
        cx.update(|cx| bridge.wing_screens_changed(cx));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 2);
    }

    #[gpui::test]
    fn changes_from_one_wing_keep_the_other_wings_latest_choice(cx: &mut gpui::TestAppContext) {
        let (bridge, _) = Bridge::new(false);
        let host = Beside(Rc::downgrade(&bridge));
        let mut left = WingSettings { drawer_width: 420.0, ..WingSettings::default() };
        let mut right = left.clone();
        cx.update(|cx| {
            bridge.set_wings(left.clone(), cx);
            left.left.pinned = true;
            right.right.last_page = Some("one#main".into());
            host.told(WingEdge::Right, WingDeed::Changed(Box::new(right)), cx);
            host.told(WingEdge::Left, WingDeed::Changed(Box::new(left)), cx);
        });
        let saved = bridge.wings.settings.borrow();
        assert!(saved.left.pinned);
        assert_eq!(saved.right.last_page.as_deref(), Some("one#main"));
        assert_eq!(saved.drawer_width, 420.0);
    }

    #[gpui::test]
    fn a_late_draw_or_hide_from_an_old_window_cannot_take_back_a_page(cx: &mut gpui::TestAppContext) {
        let (bridge, _) = Bridge::new(false);
        let host = Beside(Rc::downgrade(&bridge));
        let old = cx.add_window(|_, _| app_render::Page::new(|_| {}));
        let new = cx.add_window(|_, _| app_render::Page::new(|_| {}));
        let entry = page("one#main");
        let at = At::of(Point::IslandPage, &entry.key).unwrap();
        let room = |width| gpui::size(gpui::px(width), gpui::px(340.0));
        cx.update(|cx| {
            old.update(cx, |_, window, cx| host.seen(&entry.key, Some(room(300.0)), window, cx)).unwrap();
            new.update(cx, |_, window, cx| host.seen(&entry.key, Some(room(400.0)), window, cx)).unwrap();
            old.update(cx, |_, window, cx| {
                drop(host.page(&entry, room(300.0), window, cx));
                host.seen(&entry.key, None, window, cx);
            }).unwrap();
            host.window_lost(&entry.key, old.into(), cx);
            assert_eq!(bridge.wings.window_of(&at), Some(new.into()));
            assert_eq!(bridge.wings.room_of(&at), Some((400, 340)));
            assert_eq!(bridge.owners.borrow().get(&at).copied(), Some(new.into()));
            new.update(cx, |_, window, cx| host.seen(&entry.key, None, window, cx)).unwrap();
            assert!(bridge.wings.window_of(&at).is_none());
        });
    }
}
