mod eyes;
mod hand;
mod host;
mod keys;
mod menu;
mod sheet;
mod window;
mod words;

use std::{collections::BTreeMap, rc::Rc, sync::Arc, time::Duration};

use app_shell_core::{
    board::size::WidgetSize,
    desktop::{
        cards::{Card, Cards},
        fit::fit,
        frame::Frame,
        ground::{Ground, first, own, under},
        plan::{Spot, fresh, on, plan},
        settings::DesktopSettings,
    },
};
use app_shell_native::{Desk, Moment, Panel, Pixels, Seen};
use gpui::{AnyWindowHandle, App, AppContext, Context, Task, WindowHandle, size};

pub use eyes::{Desks, Eyes, Menu};
pub use host::{DesktopDeed, DesktopHost};
pub use words::Word;

use crate::board::{Piece, WidgetKind};
use eyes::{ground, pixels};
use hand::Hold;
use keys::close;
use sheet::{Sheet, Shown};
use window::Made;

const LOOK_AGAIN: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Seat {
    window: Option<WindowHandle<Sheet>>,
    panel: Option<Panel>,
    making: Option<Task<()>>,
    at: Option<Pixels>,
    put: Option<Pixels>,
    drawn: Option<Shown>,
}

pub struct Desktop {
    host: Rc<dyn DesktopHost>,
    eyes: Eyes,
    settings: DesktopSettings,
    cards: Cards,
    kinds: Vec<WidgetKind>,
    is_ready: bool,
    desks: Vec<Desk>,
    grounds: Vec<Ground>,
    spots: Vec<Spot>,
    seats: BTreeMap<String, Seat>,
    hold: Option<Hold>,
    showing: Vec<Piece>,
    looking: Option<Task<()>>,
    writing: Option<String>,
}

impl Desktop {
    pub fn new(host: Rc<dyn DesktopHost>, eyes: Eyes, cx: &mut Context<Self>) -> Self {
        cx.on_release(|desktop, cx| desktop.close_all(cx)).detach();
        Self {
            host,
            eyes,
            settings: DesktopSettings::default(),
            cards: Cards::default(),
            kinds: Vec::new(),
            is_ready: false,
            desks: Vec::new(),
            grounds: Vec::new(),
            spots: Vec::new(),
            seats: BTreeMap::new(),
            hold: None,
            showing: Vec::new(),
            looking: None,
            writing: None,
        }
    }

    pub const fn cards(&self) -> &Cards {
        &self.cards
    }

    pub const fn settings(&self) -> DesktopSettings {
        self.settings
    }

    pub fn kinds(&self) -> &[WidgetKind] {
        &self.kinds
    }

    pub fn set(&mut self, settings: DesktopSettings, cards: Cards, cx: &mut Context<Self>) {
        if self.settings == settings && self.cards == cards {
            return;
        }
        (self.settings, self.cards, self.hold) = (settings, cards, None);
        self.wake(cx);
    }

    pub fn set_kinds(&mut self, kinds: Vec<WidgetKind>, cx: &mut Context<Self>) {
        if self.is_ready && self.kinds == kinds {
            return;
        }
        (self.kinds, self.is_ready) = (kinds, true);
        self.sync(cx);
    }

    pub fn add(
        &mut self,
        plugin: &str,
        widget: &str,
        ground: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let home = ground.map(|at| self.grounds[at].home()).unwrap_or_default();
        let added = self.cards.add(plugin, widget, home, Frame::default());
        if added.is_some() {
            self.wake(cx);
        }
    }

    fn place_new(&mut self, cx: &mut Context<Self>) {
        let waits = |card: &&Card| {
            !card.frame.is_good() && self.kind(&card.plugin, &card.widget).is_some()
        };
        let new: Vec<Card> = self.cards.items.iter().filter(waits).cloned().collect();
        if new.is_empty() || !self.is_ready || self.grounds.is_empty() {
            return;
        }
        for card in new {
            let here = || {
                let at = (self.eyes.cursor)()?;
                under(&self.grounds, at.x, at.y)
            };
            let known = own(&card.home, &self.grounds).or_else(here);
            let Some(ground) = known.or_else(|| first(&self.grounds)) else {
                return;
            };
            let kind = self.kind(&card.plugin, &card.widget);
            let size = kind.and_then(|kind| WidgetSize::usual(kind.offered()));
            let taken = on(&plan(&self.cards, &self.grounds), ground, None);
            let place = &self.grounds[ground];
            let frame = fresh(size.unwrap_or_default(), &taken, place.canvas());
            self.cards.put(&card.id, place.home(), frame);
        }
        self.tell(DesktopDeed::Changed(self.cards.clone()), cx);
    }

    pub fn remove(&mut self, card: &str, cx: &mut Context<Self>) {
        if self.cards.remove(card).is_some() {
            self.hold = None;
            self.changed(cx);
        }
    }

    pub fn window_of(&self, card: &str) -> Option<AnyWindowHandle> {
        Some(self.seats.get(card)?.window?.into())
    }

    pub fn redraw(&self, card: &str, cx: &mut Context<Self>) {
        if let Some(window) = self.seats.get(card).and_then(|seat| seat.window) {
            cx.defer(move |cx| drop(window.update(cx, |_, _, cx| cx.notify())));
        }
    }

    pub fn redraw_all(&self, cx: &mut Context<Self>) {
        for card in self.seats.keys() {
            self.redraw(card, cx);
        }
    }

    pub fn look(&mut self, cx: &mut Context<Self>) {
        if self.looking.is_some() {
            self.looking = None;
            self.wake(cx);
        }
    }

    fn tell(&self, deed: DesktopDeed, cx: &mut Context<Self>) {
        let host = Rc::clone(&self.host);
        cx.defer(move |cx| host.told(deed, cx));
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.tell(DesktopDeed::Changed(self.cards.clone()), cx);
        self.sync(cx);
    }

    const fn is_awake(&self) -> bool {
        self.settings.on && !self.cards.items.is_empty()
    }

    fn wake(&mut self, cx: &mut Context<Self>) {
        if !self.is_awake() || self.looking.is_some() {
            self.sync(cx);
            return;
        }
        let eyes = Arc::clone(&self.eyes.desks);
        self.looking = Some(cx.spawn(async move |desktop, cx| {
            loop {
                let eyes = Arc::clone(&eyes);
                let desks = cx.background_spawn(async move { eyes() }).await;
                let there = desktop.update(cx, |desktop, cx| {
                    desktop.see(desks);
                    desktop.settle();
                    desktop.sync(cx);
                });
                if there.is_err() {
                    return;
                }
                cx.background_executor().timer(LOOK_AGAIN).await;
            }
        }));
    }

    fn see(&mut self, desks: Vec<Desk>) {
        if desks.is_empty() || self.desks == desks {
            return;
        }
        let points = self.eyes.points;
        let grounds: Vec<_> = desks.iter().map(|desk| ground(desk, points)).collect();
        if grounds != self.grounds {
            (self.grounds, self.hold) = (grounds, None);
        }
        self.desks = desks;
    }

    fn settle(&mut self) {
        for seat in self.seats.values_mut() {
            let Some(panel) = &seat.panel else { continue };
            if panel.alive() {
                panel.soon(|panel| _ = panel.settle());
            } else {
                *seat = Seat::default();
            }
        }
    }

    fn hear(&mut self, card: &str, moment: Moment, cx: &mut Context<Self>) {
        match moment {
            Moment::Rescaled(_) => {
                if let Some(seat) = self.seats.get_mut(card) {
                    seat.put = None;
                    Self::place(seat);
                }
            }
            Moment::ScreensChanged | Moment::Resumed => self.look(cx),
            Moment::Deactivated => self.left(card, cx),
            _ => {}
        }
    }

    fn shown(&self, spot: &Spot) -> Option<Shown> {
        let card = self.cards.get(&spot.id)?;
        let kind = self.kind(&card.plugin, &card.widget).cloned();
        let offered = kind.as_ref().map_or(&[][..], WidgetKind::offered);
        let fit = fit(&spot.frame, offered);
        Some(Shown {
            piece: Piece {
                id: card.id.clone().into(),
                plugin: card.plugin.clone().into(),
                widget: card.widget.clone().into(),
                widget_size: fit.size,
                room: size(fit.room.0 as f32, fit.room.1 as f32),
                scale: fit.scale as f32,
            },
            frame: spot.frame,
            kind,
            is_ready: self.is_ready,
            is_carried: self.carried() == Some(&spot.id),
            is_locked: self.settings.locked,
        })
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        if !self.is_awake() {
            (self.looking, self.hold) = (None, None);
            self.spots.clear();
            self.close_all(cx);
            self.show(Vec::new(), cx);
            return;
        }
        self.place_new(cx);
        self.spots = plan(&self.cards, &self.grounds);
        let seen: Vec<Spot> = self.spots.iter().map(|spot| self.now(spot)).collect();
        let gone: Vec<String> = self
            .seats
            .keys()
            .filter(|id| !seen.iter().any(|spot| spot.id == **id))
            .cloned()
            .collect();
        for id in gone {
            if self.writing.as_ref() == Some(&id) {
                self.writing = None;
            }
            if let Some(seat) = self.seats.remove(&id) {
                close(seat, cx);
            }
        }
        let mut showing = Vec::new();
        for spot in seen {
            let Some(shown) = self.shown(&spot) else {
                continue;
            };
            let how = self.desks[spot.ground].seen;
            let is_open = self.window_of(&spot.id).is_some();
            if how == Seen::Open && is_open && shown.is_drawn() {
                showing.push(shown.piece.clone());
            }
            let is_seen = how != Seen::Fullscreen;
            if !is_seen {
                self.stop_writing(Some(&spot.id), cx);
            }
            let at = pixels(self.grounds[spot.ground].pixels(&spot.frame));
            self.sit(&spot.id, shown, is_seen.then_some(at), cx);
        }
        self.show(showing, cx);
    }

    fn now(&self, spot: &Spot) -> Spot {
        let held = self.hold.as_ref().map(|hold| &hold.now);
        held.filter(|now| now.id == spot.id).unwrap_or(spot).clone()
    }

    fn sit(&mut self, id: &str, shown: Shown, at: Option<Pixels>, cx: &mut Context<Self>) {
        let is_missing = !self
            .seats
            .get(id)
            .is_some_and(|seat| seat.window.is_some() || seat.making.is_some());
        let making = (is_missing && at.is_some()).then(|| self.make(id, shown.clone(), cx));
        let seat = self.seats.entry(id.to_owned()).or_default();
        if making.is_some() {
            seat.making = making;
        }
        seat.at = at;
        Self::draw(seat, shown, cx);
        Self::place(seat);
    }

    fn draw(seat: &mut Seat, shown: Shown, cx: &mut Context<Self>) {
        if seat.drawn.as_ref() == Some(&shown) {
            return;
        }
        seat.drawn = Some(shown.clone());
        if let Some(window) = seat.window {
            cx.defer(move |cx| drop(window.update(cx, |sheet, _, cx| sheet.set(shown, cx))));
        }
    }

    fn place(seat: &mut Seat) {
        let Some(panel) = &seat.panel else { return };
        if seat.at == seat.put && panel.visible() == seat.at.is_some() {
            return;
        }
        seat.put = seat.at;
        let at = seat.at;
        panel.soon(move |panel| {
            let Some(at) = at else {
                panel.show(false);
                return;
            };
            panel.fit(at);
            if !panel.visible() {
                panel.show(true);
                panel.settle();
            }
        });
    }

    fn ready(&mut self, id: &str, made: Made, cx: &mut Context<Self>) {
        let Some(seat) = self.seats.get_mut(id) else {
            let window = made.window;
            cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.remove_window())));
            return;
        };
        (seat.making, seat.window, seat.panel) = (None, Some(made.window), made.panel);
        seat.drawn = None;
        self.sync(cx);
    }

    fn show(&mut self, showing: Vec<Piece>, cx: &mut Context<Self>) {
        if self.showing != showing {
            self.showing.clone_from(&showing);
            self.tell(DesktopDeed::Showing(showing), cx);
        }
    }

    fn close_all(&mut self, cx: &mut App) {
        self.writing = None;
        for (_, seat) in std::mem::take(&mut self.seats) {
            close(seat, cx);
        }
    }
}

#[cfg(test)]
mod tests;
