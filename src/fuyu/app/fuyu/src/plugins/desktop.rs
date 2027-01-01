mod drag;
#[cfg(any(target_os = "macos", test))]
mod mac;
mod menu;
mod save;
#[cfg(test)]
mod widgets;

use std::{
    cell::RefCell,
    collections::BTreeSet,
    path::PathBuf,
    rc::{Rc, Weak},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use app_kernel::Plugin;
use app_shell_core::desktop::{cards::Card, settings::Saved};
use app_shell_native::keeps_out_of_pictures;
use app_shell_settings::{Source, widget_target::Place as WidgetPlace};
use app_shell_ui::{
    board::{Piece, WidgetKind},
    desktop::{Desktop, DesktopDeed, DesktopHost, Eyes},
};
use fuyu_api::{BoxFuture, Caller, Failure, Point};
use fuyu_contracts_island::{AddWidget, DesktopWidget, RemoveWidget, WidgetHost};
use futures::future::{Either, select};
use gpui::{AnyElement, AnyWindowHandle, App, AppContext, Entity, IntoElement, ParentElement, Styled, Window, div};
use serde_json::Value;

use super::{
    bridge::{At, Bridge},
    faces::{Place, on_desktop},
    popups::{Answer, Orders},
};
use crate::dialog;

const FIRST: [&str; 2] = ["todos", "today"];

type Confirm = Arc<dyn Fn(&str, bool, &AtomicBool) -> bool + Send + Sync>;

pub(super) struct Desk {
    desktop: Entity<Desktop>,
    write: save::Write,
    state: save::State,
    screens: Vec<(gpui::DisplayId, gpui::Bounds<gpui::Pixels>)>,
    confirm: Confirm,
    asking: bool,
    hidden: Hidden,
    #[cfg(target_os = "macos")]
    work: Option<mac::WorkAreas>,
}

type Hidden = Rc<RefCell<BTreeSet<(String, String)>>>;

fn screens(cx: &App) -> Vec<(gpui::DisplayId, gpui::Bounds<gpui::Pixels>)> {
    cx.displays().iter().map(|display| (display.id(), display.bounds())).collect()
}

struct Host(Weak<Bridge>, Hidden);

impl DesktopHost for Host {
    fn widget(&self, piece: &Piece, _: &mut Window, _: &mut App) -> AnyElement {
        let inside = self.0.upgrade().and_then(|bridge| bridge.face_of(&on_desktop(&piece.id)));
        div().size_full().overflow_hidden().children(inside).into_any_element()
    }

    fn menu_guard(&self, desktop: gpui::EntityId, plugin: &str, widget: &str, listed: bool) -> Option<app_shell_ui::desktop::MenuGuard> {
        menu::guard(&self.0, desktop, plugin, widget, listed)
    }

    fn drag_guard(&self, desktop: gpui::EntityId, plugin: &str, widget: &str, standing: Option<app_shell_ui::Standing>) -> Option<drag::Guard> {
        drag::guard(&self.0, desktop, plugin, widget, standing)
    }

    fn hides_from_capture(&self, plugin: &str, widget: &str) -> bool {
        self.1.borrow().contains(&(plugin.to_owned(), widget.to_owned()))
    }

    fn told(&self, deed: DesktopDeed, cx: &mut App) {
        if let Some(bridge) = self.0.upgrade() {
            bridge.desktop_told(deed, cx);
        }
    }

    fn takes_files(&self, piece: &Piece, _: &App) -> bool {
        self.0.upgrade().is_some_and(|bridge| bridge.card_takes(&on_desktop(&piece.id)))
    }

    fn files_dropped(&self, piece: &Piece, paths: Vec<PathBuf>, _: &mut App) {
        if let Some(bridge) = self.0.upgrade() {
            bridge.card_dropped(&on_desktop(&piece.id), paths);
        }
    }
}

impl Bridge {
    #[allow(dead_code)]
    pub fn keeps_desktop(&self, eyes: Eyes, save: impl Fn(Saved) + 'static, cx: &mut App) {
        self.attach_desktop(eyes, save::Write::Callback(Rc::new(save)), cx);
    }

    pub fn keeps_desktop_from(&self, eyes: Eyes, source: Arc<dyn Source>, cx: &mut App) {
        self.attach_desktop(eyes, save::Write::Source(source), cx);
    }

    fn attach_desktop(&self, eyes: Eyes, write: save::Write, cx: &mut App) {
        let hidden = Hidden::default();
        let host = Rc::new(Host(self.me.clone(), hidden.clone()));
        #[cfg(target_os = "macos")]
        let (eyes, work) = {
            let me = self.me.clone();
            let look = move |cx: &mut App| {
                if let Some(desktop) = me.upgrade().and_then(|bridge| bridge.desktop()) {
                    desktop.update(cx, Desktop::look);
                }
            };
            mac::attach(eyes, app_shell_native::screens, look, cx)
        };
        let desktop = cx.new(|cx| Desktop::new(host, eyes, cx));
        *self.desktop.borrow_mut() = Some(Desk {
            desktop, write, state: save::State::default(), screens: screens(cx),
            confirm: Arc::new(dialog::confirm_removal), asking: false, hidden,
            #[cfg(target_os = "macos")]
            work,
        });
    }

    pub(super) fn desktop(&self) -> Option<Entity<Desktop>> {
        self.desktop.borrow().as_ref().map(|desk| desk.desktop.clone())
    }

    pub fn set_desktop(&self, saved: Saved, cx: &mut App) {
        let desktop = {
            let mut desk = self.desktop.borrow_mut();
            let Some(desk) = desk.as_mut() else { return };
            if let save::Write::Source(store) = &desk.write
                && desk.state.wait_for_a_real_read(&saved, store.as_ref())
            {
                return;
            }
            if !desk.state.receive(&saved) {
                return;
            }
            desk.desktop.clone()
        };
        self.show_desktop(&desktop, saved, cx);
        self.first_cards(cx);
    }

    fn show_desktop(&self, desktop: &Entity<Desktop>, saved: Saved, cx: &mut App) {
        let before = desktop.read(cx);
        if before.settings() == saved.settings && before.cards() == &saved.cards {
            return;
        }
        let mut redraw = Vec::new();
        for card in &saved.cards.items {
            let Some(old) = before.cards().get(&card.id) else { continue };
            if old.plugin == card.plugin && old.widget == card.widget
                && (old.revision != card.revision || old.settings != card.settings)
            {
                let mut at = At::new(&card.plugin, fuyu_api::Point::Widget, &card.widget);
                at.surface.instance = Some(on_desktop(&card.id).to_string());
                redraw.push(at);
            }
        }
        desktop.update(cx, |desktop, cx| desktop.set(saved.settings, saved.cards, cx));
        self.check_card_pages(cx);
        for at in redraw {
            self.redraw_widgets(&at, cx);
        }
    }

    fn first_cards(&self, cx: &mut App) {
        let Some(desktop) = self.desktop() else { return };
        desktop.update(cx, |desktop, cx| {
            if !desktop.settings().on || desktop.cards().made > 0 {
                return;
            }
            for (plugin, widget) in FIRST.iter().filter_map(|old| app_migrate::widgets::owner(old)) {
                if desktop.kinds().iter().any(|kind| kind.plugin == plugin && kind.widget == widget) {
                    desktop.add(plugin, widget, None, cx);
                }
            }
        });
    }

    pub(super) fn note_hidden_widgets(&self, plugins: &[Plugin]) {
        let Some(hidden) = self.desktop.borrow().as_ref().map(|desk| desk.hidden.clone()) else { return };
        let declared = plugins.iter().filter_map(|plugin| Some((plugin, plugin.manifest.as_ref()?))).flat_map(|(plugin, manifest)| {
            manifest.points.iter()
                .filter(|point| point.kind == Point::Widget && point.extra.get("hide_from_capture").and_then(Value::as_bool) == Some(true))
                .map(move |point| (plugin.id.to_string(), point.id.clone()))
        });
        hidden.replace(declared.collect());
    }

    pub(super) fn furnish_desktop(&self, kinds: &[WidgetKind], cx: &mut App) {
        if let Some(desktop) = self.desktop() {
            desktop.update(cx, |desktop, cx| desktop.set_kinds(kinds.to_vec(), cx));
            self.first_cards(cx);
        }
    }

    pub(super) fn desktop_window(&self, card: &str, cx: &App) -> Option<AnyWindowHandle> {
        self.desktop()?.read(cx).window_of(card)
    }

    pub fn desktop_looks(&self, cx: &mut App) {
        let (desktop, changed) = {
            let mut desk = self.desktop.borrow_mut();
            let Some(desk) = desk.as_mut() else { return };
            #[cfg(target_os = "macos")]
            if let Some(work) = &desk.work {
                work.refresh();
            }
            let now = screens(cx);
            let changed = desk.screens != now;
            desk.screens = now;
            (desk.desktop.clone(), changed)
        };
        if changed {
            self.screens_changed(cx);
        }
        desktop.update(cx, Desktop::look);
    }

    pub fn desktop_picked(&self, row: &str, cx: &mut App) -> bool {
        menu::picked(self, row, cx)
    }

    fn desktop_told(&self, deed: DesktopDeed, cx: &mut App) {
        let Some(desktop) = self.desktop() else { return };
        match deed {
            DesktopDeed::Changed(cards) => {
                self.keep_faces(Place::Desktop, |card| cards.get(card).is_some());
                self.save_desktop(&desktop, cx);
                self.check_card_pages(cx);
            }
            DesktopDeed::Set(_) => {
                self.save_desktop(&desktop, cx);
                self.check_card_pages(cx);
            }
            DesktopDeed::Showing(pieces) => {
                let ours = pieces.into_iter().map(|piece| Piece { id: on_desktop(&piece.id), ..piece });
                self.showing(Place::Desktop, ours.collect(), cx);
            }
            DesktopDeed::Retry { plugin } => self.retry(plugin.to_string(), cx),
            DesktopDeed::Settings { id } => self.widget_settings(WidgetPlace::Desktop, &id, cx),
        }
    }
}

fn missing() -> Failure {
    Failure::new(Failure::NOT_FOUND, "widget not found")
}

fn unpressed<'a, T: Send + 'a>() -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async { Err(Failure::new(Failure::UNSUPPORTED, "a user action is required")) })
}

fn told(card: &Card, refused: bool) -> DesktopWidget {
    let configured = !card.settings.is_empty() || card.click_through;
    DesktopWidget::new(on_desktop(&card.id).to_string(), card.widget.clone())
        .with_configured(configured)
        .with_hide_from_capture_failed(refused)
}

fn question(chinese: bool, maker: &str, title: &str) -> String {
    if chinese {
        format!("「{maker}」要把桌面组件「{title}」移除。\n你为这张卡改过的设置会一起删掉，找不回来。\n\n要移除吗？")
    } else {
        format!("\"{maker}\" wants to remove the desktop widget \"{title}\".\nThe settings you changed for this card are deleted with it and cannot be restored.\n\nRemove it?")
    }
}

impl WidgetHost for Orders {
    fn list_widgets(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Vec<DesktopWidget>, Failure>> {
        self.ask(caller, |bridge, plugin, cx, send| _ = send.send(bridge.cards_of(plugin, cx)))
    }

    fn add_widget(&self, caller: Caller, request: AddWidget) -> BoxFuture<'_, Result<DesktopWidget, Failure>> {
        if !caller.by_user {
            return unpressed();
        }
        self.ask(caller, move |bridge, plugin, cx, send| _ = send.send(bridge.add_card(plugin, &request.widget, cx)))
    }

    fn remove_widget(&self, caller: Caller, request: RemoveWidget) -> BoxFuture<'_, Result<(), Failure>> {
        if !caller.by_user {
            return unpressed();
        }
        self.ask(caller, move |bridge, plugin, cx, send| bridge.take_off(plugin, request.instance, cx, send))
    }
}

impl Bridge {
    fn widgets_desktop(&self) -> Result<Entity<Desktop>, Failure> {
        self.desktop().ok_or_else(|| Failure::new(Failure::UNSUPPORTED, "desktop widgets are unavailable"))
    }

    fn cards_of(&self, plugin: &str, cx: &App) -> Result<Vec<DesktopWidget>, Failure> {
        let desktop = self.widgets_desktop()?;
        let now = desktop.read(cx);
        Ok(now.cards().items.iter().filter(|card| card.plugin == plugin).map(|card| told(card, now.capture_refused(&card.id))).collect())
    }

    fn add_card(&self, plugin: &str, widget: &str, cx: &mut App) -> Result<DesktopWidget, Failure> {
        let desktop = self.widgets_desktop()?;
        let now = desktop.read(cx);
        if !now.kinds().iter().any(|kind| kind.plugin == plugin && kind.widget == widget) {
            return Err(missing());
        }
        let hides = self.desktop.borrow().as_ref().is_some_and(|desk| desk.hidden.borrow().contains(&(plugin.to_owned(), widget.to_owned())));
        if hides && !keeps_out_of_pictures() {
            return Err(Failure::new(Failure::UNSUPPORTED, "this system cannot hide the card from capture"));
        }
        if !now.settings().on {
            return Err(Failure::new(Failure::NOT_READY, "desktop widgets are turned off"));
        }
        if now.cards().is_full() {
            return Err(Failure::new(Failure::TOO_LARGE, "the desktop has no room for another widget"));
        }
        desktop.update(cx, |desktop, cx| desktop.add(plugin, widget, None, cx));
        desktop.read(cx).cards().items.last().map(|card| told(card, false)).ok_or_else(missing)
    }

    fn own_card(&self, plugin: &str, instance: &str, cx: &App) -> Result<(Entity<Desktop>, Card), Failure> {
        let desktop = self.widgets_desktop()?;
        let id = instance.strip_prefix("desktop/").ok_or_else(missing)?;
        let card = desktop.read(cx).cards().get(id).filter(|card| card.plugin == plugin).cloned();
        Ok((desktop, card.ok_or_else(missing)?))
    }

    fn take_off(&self, plugin: &str, instance: String, cx: &mut App, send: Answer<()>) {
        let (desktop, card) = match self.own_card(plugin, &instance, cx) {
            Ok(found) => found,
            Err(error) => {
                _ = send.send(Err(error));
                return;
            }
        };
        if !told(&card, false).configured {
            desktop.update(cx, |desktop, cx| desktop.remove(&card.id, cx));
            _ = send.send(Ok(()));
            return;
        }
        let confirm = {
            let mut desk = self.desktop.borrow_mut();
            desk.as_mut().filter(|desk| !desk.asking).map(|desk| {
                desk.asking = true;
                Arc::clone(&desk.confirm)
            })
        };
        let Some(confirm) = confirm else {
            _ = send.send(Err(Failure::new("busy", "the user is already being asked about a widget")));
            return;
        };
        let chinese = self.chinese.get();
        let text = {
            let kinds = desktop.read(cx).kinds();
            let kind = kinds.iter().find(|kind| kind.plugin == plugin && kind.widget == card.widget);
            kind.map_or_else(
                || question(chinese, plugin, &card.widget),
                |kind| question(chinese, &kind.maker, &kind.title),
            )
        };
        let (me, plugin) = (self.me.clone(), plugin.to_owned());
        cx.spawn(async move |cx| {
            let gone = Arc::new(AtomicBool::new(false));
            let seen = gone.clone();
            let asked = cx.background_executor().spawn(async move { confirm(&text, chinese, &seen) });
            let mut send = send;
            let yes = match select(asked, send.cancellation()).await {
                Either::Left((yes, _)) => yes,
                Either::Right((_, asked)) => {
                    gone.store(true, Ordering::SeqCst);
                    asked.await;
                    false
                }
            };
            let Some(bridge) = me.upgrade() else { return };
            let answer = cx.update(|cx| bridge.answered(&plugin, &instance, yes && !send.is_canceled(), cx));
            _ = send.send(answer);
        })
        .detach();
    }

    fn answered(&self, plugin: &str, instance: &str, yes: bool, cx: &mut App) -> Result<(), Failure> {
        if let Some(desk) = self.desktop.borrow_mut().as_mut() {
            desk.asking = false;
        }
        if !yes {
            return Err(Failure::new(Failure::CANCELLED, "the user kept the widget"));
        }
        let (desktop, card) = self.own_card(plugin, instance, cx)?;
        desktop.update(cx, |desktop, cx| desktop.remove(&card.id, cx));
        Ok(())
    }
}
