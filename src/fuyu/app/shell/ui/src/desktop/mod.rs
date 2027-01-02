mod eyes;
mod hand;
mod host;
mod keys;
mod menu;
mod placement;
pub(crate) mod recovery;
mod sheet;
mod through;
mod window;
mod words;

use std::{collections::BTreeMap, rc::Rc, sync::Arc, time::Duration};

use app_shell_core::{
    board::size::WidgetSize,
    desktop::{
        cards::Cards,
        fit::fit,
        frame::Frame,
        ground::Ground,
        plan::{Spot, plan},
        settings::DesktopSettings,
    },
};
use app_shell_native::{Desk, Moment, Panel, Pixels, Seen};
use gpui::{AnyWindowHandle, App, AppContext, Context, Task, WindowHandle, size};

pub use eyes::{Desks, Eyes, Menu};
pub use host::{DesktopDeed, DesktopHost, MenuAction, MenuGuard};
pub use words::Word;

use crate::board::{Piece, WidgetKind};
pub(crate) use eyes::pop_up;
use eyes::{ground, pixels};
use hand::Hold;
use keys::close;
use sheet::{Hiding, Sheet, Shown};
use window::Made;

const LOOK_AGAIN: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Seat {
    window: Option<WindowHandle<Sheet>>,
    panel: Option<Panel>,
    making: Option<Rc<()>>,
    placing: Option<Rc<()>>,
    settling: Rc<()>,
    failed: bool,
    confirmed: bool,
    at: Option<Pixels>,
    put: Option<Pixels>,
    drawn: Option<Shown>,
    through: bool,
    hiding: Hiding,
}

pub struct Desktop {
    host: Rc<dyn DesktopHost>,
    eyes: Eyes,
    needs_panel: bool,
    menu_round: u64,
    menu: Option<menu::Open>,
    size_for: Option<AnyWindowHandle>,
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
    reporting: bool,
    looking: Option<Task<()>>,
    awaiting_desks: bool,
    pending_adds: Vec<String>,
    writing: Option<String>,
    temporary: Option<String>,
}

impl Desktop {
    pub fn new(host: Rc<dyn DesktopHost>, eyes: Eyes, cx: &mut Context<Self>) -> Self {
        cx.on_release(|desktop, cx| {
            desktop.close_all(cx);
            if !desktop.showing.is_empty() {
                desktop.host.told(DesktopDeed::Showing(Vec::new()), cx);
            }
        })
        .detach();
        Self {
            host,
            eyes,
            needs_panel: !cx.is_test(),
            menu_round: 0,
            menu: None,
            size_for: None,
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
            reporting: false,
            looking: None,
            awaiting_desks: false,
            pending_adds: Vec::new(),
            writing: None,
            temporary: None,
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

    pub fn set(&mut self, settings: DesktopSettings, mut cards: Cards, cx: &mut Context<Self>) {
        if !self.pending_adds.is_empty() {
            let mut kept = Vec::new();
            for id in std::mem::take(&mut self.pending_adds) {
                let Some(card) = self.cards.get(&id).filter(|card| !card.frame.is_good()).cloned() else {
                    continue;
                };
                match cards.get(&id) {
                    None if !cards.is_full() => {
                        if let Ok(number) = card.id.parse::<u64>() {
                            cards.made = cards.made.max(number);
                        }
                        cards.items.push(card);
                        kept.push(id);
                    }
                    Some(same) if !same.frame.is_good() && same.plugin == card.plugin && same.widget == card.widget => {
                        kept.push(id);
                    }
                    Some(_) if !cards.is_full() => {
                        if let Some(new_id) = cards.add(&card.plugin, &card.widget, card.home, Frame::default()) {
                            kept.push(new_id);
                        }
                    }
                    _ => {}
                }
            }
            self.pending_adds = kept;
        }
        if self.settings == settings && self.cards == cards {
            return;
        }
        if settings.locked {
            self.hold = None;
            self.size_for = None;
        }
        (self.settings, self.cards) = (settings, cards);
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
        let home = ground
            .and_then(|at| self.grounds.get(at))
            .map(Ground::home)
            .unwrap_or_default();
        let added = self.cards.add(plugin, widget, home, Frame::default());
        if let Some(id) = added {
            self.pending_adds.push(id);
            self.wake(cx);
        }
    }

    pub fn remove(&mut self, card: &str, cx: &mut Context<Self>) {
        self.pending_adds.retain(|id| id != card);
        if self.cards.remove(card).is_some() {
            self.hold.take_if(|hold| hold.now.id == card);
            self.changed(cx);
        }
    }

    pub fn capture_refused(&self, card: &str) -> bool {
        self.seats.get(card).is_some_and(|seat| seat.hiding == Hiding::Refused)
    }

    pub fn window_of(&self, card: &str) -> Option<AnyWindowHandle> {
        let seat = self.seats.get(card)?;
        seat.window.filter(|_| seat.visible()).map(Into::into)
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
            self.retry_failed();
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
        self.awaiting_desks = true;
        self.looking = Some(cx.spawn(async move |desktop, cx| {
            let mut first = true;
            loop {
                let eyes = Arc::clone(&eyes);
                let desks = cx.background_spawn(async move { eyes() }).await;
                let there = desktop.update(cx, |desktop, cx| {
                    desktop.settle(first, cx);
                    desktop.check_shift();
                    desktop.see(desks);
                    desktop.awaiting_desks = false;
                    desktop.sync(cx);
                    if desktop.hold.as_ref().is_some_and(|hold| hold.released) {
                        desktop.drop_it(cx);
                    }
                });
                first = false;
                if there.is_err() {
                    return;
                }
                cx.background_executor().timer(LOOK_AGAIN).await;
            }
        }));
    }

    fn see(&mut self, desks: Vec<Desk>) {
        if self.desks == desks {
            return;
        }
        self.retry_failed();
        let points = self.eyes.points;
        let grounds: Vec<_> = desks.iter().map(|desk| ground(desk, points)).collect();
        if grounds != self.grounds {
            (self.grounds, self.hold, self.temporary) = (grounds, None, None);
        }
        self.desks = desks;
    }

    fn settle(&mut self, first: bool, cx: &mut Context<Self>) {
        let mut dead = Vec::new();
        for (id, seat) in &self.seats {
            let Some(panel) = &seat.panel else { continue };
            if panel.alive() {
                let through = seat.through;
                let current = Rc::downgrade(&seat.settling);
                panel.soon(move |panel| {
                    if current.upgrade().is_some() && (panel.settle() || first) && through {
                        panel.pass_through(true);
                    }
                });
            } else {
                dead.push(id.clone());
            }
        }
        for id in dead {
            self.failed(&id, cx);
        }
    }

    fn hear(&mut self, card: &str, moment: Moment, cx: &mut Context<Self>) {
        match moment {
            Moment::Rescaled(_) => {
                if let Some(seat) = self.seats.get_mut(card) {
                    seat.put = None;
                    Self::place(card, seat, seat.through, cx);
                }
            }
            Moment::ScreensChanged | Moment::Resumed => {
                self.hold = None;
                self.look(cx);
            }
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
            temporary: self.temporary.as_ref() == Some(&spot.id),
            hiding: if self.host.hides_from_capture(&card.plugin, &card.widget) { Hiding::Pending } else { Hiding::Unasked },
        })
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        if !self.is_awake() {
            (self.looking, self.hold) = (None, None);
            self.awaiting_desks = false;
            self.desks.clear();
            self.grounds.clear();
            self.spots.clear();
            self.close_all(cx);
            self.report(cx);
            return;
        }
        if self.hold.as_ref().is_some_and(|hold| hold.current_card(self).is_none()) {
            self.hold = None;
        }
        self.place_new(cx);
        let spots = plan(&self.cards, &self.grounds);
        self.hold.take_if(|hold| !spots.contains(&hold.start));
        let gone: Vec<String> = self
            .seats
            .keys()
            .filter(|id| !spots.iter().any(|spot| spot.id == **id) || self.replaced(id))
            .cloned()
            .collect();
        for id in gone {
            self.retire(&id, cx);
        }
        for original in &spots {
            let through = self.prepare_input(original, cx);
            let spot = self.now(original);
            let Some(shown) = self.shown(&spot) else {
                continue;
            };
            let how = self.desks[spot.ground].seen;
            let is_seen = how != Seen::Fullscreen;
            let at = pixels(self.grounds[spot.ground].pixels(&spot.frame));
            self.sit(&spot.id, shown, is_seen.then_some(at), through, cx);
        }
        self.spots = spots;
        self.expire_menu(cx);
        self.report(cx);
    }

    fn now(&self, spot: &Spot) -> Spot {
        let held = self.hold.as_ref().map(|hold| &hold.now);
        held.filter(|now| now.id == spot.id).unwrap_or(spot).clone()
    }

    fn sit(
        &mut self,
        id: &str,
        shown: Shown,
        at: Option<Pixels>,
        through: bool,
        cx: &mut Context<Self>,
    ) {
        let seat = self.seats.entry(id.to_owned()).or_default();
        if at.is_none() || !shown.is_drawn() {
            self.size_for.take_if(|window| seat.owns(*window));
        }
        if at.is_none() {
            seat.making = None;
        } else if seat.window.is_none() && seat.making.is_none() && !seat.failed {
            let opening = Rc::downgrade(seat.making.insert(Rc::new(())));
            Self::make(id, shown.clone(), self.host.clone(), self.needs_panel, opening, cx);
        }
        seat.at = at.filter(|_| seat.window.is_some());
        let hiding = seat.keep_hidden(shown.hiding != Hiding::Unasked);
        Self::draw(seat, Shown { hiding, ..shown }, cx);
        Self::place(id, seat, through, cx);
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

    fn close_all(&mut self, cx: &mut App) {
        self.menu = None;
        self.size_for = None;
        self.hold = None;
        self.writing = None;
        self.temporary = None;
        for (_, seat) in std::mem::take(&mut self.seats) {
            seat.close(cx);
        }
    }
}

#[cfg(test)]
mod tests;
