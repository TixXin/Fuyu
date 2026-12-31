use app_kit::{Lang, Theme};
use app_shell_core::open::session::OpenedBy;
use gpui::{AnyElement, App, Context, Window};

use super::{Face, Island, now};
use crate::{
    host::{Deed, HoverEntry},
    island::live::{Card, Drawer, Painted, Source},
    peek::{CardIds, Dot, PeekDrawer, button_count},
};

#[derive(Default)]
pub(super) struct Targets {
    next: u64,
    shown: Vec<Presented>,
}

struct Presented {
    entry: HoverEntry,
    ids: CardIds,
}

impl Targets {
    pub(super) fn clear(&mut self) {
        self.shown.clear();
    }

    fn sync(&mut self, cards: &[HoverEntry], dual: bool) {
        if self.shown.len() == cards.len()
            && self
                .shown
                .iter()
                .zip(cards)
                .all(|(shown, card)| shown.entry == *card)
        {
            return;
        }
        let mut before = std::mem::take(&mut self.shown);
        for entry in cards {
            let mut issue = || {
                self.next += 1;
                self.next
            };
            let mut shown = match before.iter().position(|old| old.entry == *entry) {
                Some(index) => before.swap_remove(index),
                None => Presented {
                    entry: entry.clone(),
                    ids: CardIds {
                        body: issue(),
                        buttons: Vec::new(),
                    },
                },
            };
            let count = button_count(entry, dual);
            shown.ids.buttons.resize_with(count, issue);
            self.shown.push(shown);
        }
    }
}

impl Island {
    fn is_dual(&self, cards: usize) -> bool {
        self.settings.peek.columns() > 1 && cards > 1
    }

    fn peek_cards(&self, at: f64, lang: Lang) -> (Vec<HoverEntry>, Vec<Dot>, usize) {
        let chosen = self.choose_peeks(at, lang);
        if self.own_page().is_some() {
            return (Vec::new(), chosen.dots, 0);
        }
        let cards = if chosen.entries.is_empty() {
            self.empty_card(at, lang).into_iter().collect()
        } else {
            chosen.entries.into_iter().cloned().collect()
        };
        (cards, chosen.dots, chosen.more)
    }

    pub(in crate::island) fn draw_peek(
        &mut self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, Drawer) {
        let (width, height) = self.peek_size();
        let top = (height - self.peek_drawer_height()).max(0.0);
        let at = now(cx);
        let (cards, dots, more) = self.peek_cards(at, theme.lang);
        let dual = self.is_dual(cards.len());
        let live =
            self.picture.is_none() && self.face == Face::Peek && self.wanted_face() == Face::Peek;
        if live {
            self.peek.targets.sync(&cards, dual);
        } else {
            self.peek.targets.clear();
        }
        let targets = self
            .peek
            .targets
            .shown
            .iter()
            .map(|card| card.ids.clone())
            .collect();
        let sources = cards.iter().map(|entry| {
            if entry.key.is_empty() {
                return None;
            }
            Some(Card {
                source: Source {
                    key: entry.key.clone(),
                    plugin: entry.plugin.clone(),
                    page: entry.page.clone().filter(|page| !page.is_empty())?,
                },
                revision: entry.revision,
                urgent_until: self.is_entry_urgent(entry, at).1,
            })
        }).collect();
        let drawer = Drawer {
            width: width as f32,
            height: height as f32,
            top: top as f32,
            dual,
            lines: self.card_lines(),
            cards: sources,
        };
        let own = self.own_page().map(|page| self.host.glance_page(page, self.glance_room(), window, cx));
        let inside = PeekDrawer {
            own,
            dual,
            more,
            paged: self.is_glance_paged(),
            lines: self.card_lines(),
            width: drawer.width,
            height: drawer.height,
            top: drawer.top,
            cards,
            targets,
            dots,
        }
        .draw(theme, cx);
        (inside, drawer)
    }

    fn current_card(&self, card: &Card, at: f64) -> bool {
        let source = &card.source;
        card.urgent_until.is_none_or(|until| at < until)
            && !self.settings.peek.hidden.iter().any(|id| id == source.plugin.as_ref())
            && self.peek.entries.iter().any(|entry| {
                entry.key == source.key
                    && entry.plugin == source.plugin
                    && entry.page.as_ref() == Some(&source.page)
                    && entry.revision == card.revision
            })
    }

    pub(in crate::island) fn live_hover_pages<'a>(
        &'a self,
        frame: &'a Painted,
        at: f64,
    ) -> Vec<Option<&'a str>> {
        if frame.peeked || !frame.bar {
            return frame.cards.iter().flatten()
                .filter(|card| self.current_card(card, at))
                .map(|card| Some(card.source.page.as_ref()))
                .collect();
        }
        if !self.peek.since.values().any(|(urgent, _)| *urgent) {
            return self.peek_live_pages();
        }
        let candidates = self.peek_candidates(at);
        app_shell_core::bar::peek::ordered(&candidates, &self.settings.peek)
            .into_iter()
            .filter_map(|card| {
                self.peek.entries.iter().find(|entry| entry.plugin.as_ref() == card.plugin)
            })
            .map(|entry| entry.page.as_deref())
            .collect()
    }

    pub(in crate::island) fn report_hovers(&mut self, cx: &mut App) {
        let at = now(cx);
        if self.picture.is_none() {
            let mut frame = self.live.borrow_mut();
            frame.peeked |= self.peek.open;
            for card in &mut frame.cards {
                card.take_if(|card| !self.current_card(card, at));
            }
        }
        let cards = if self.picture.is_none() && self.wanted_face() == Face::Peek {
            self.peek_cards(at, Theme::of(cx).lang).0
        } else {
            Vec::new()
        };
        let dual = self.is_dual(cards.len());
        self.peek.targets.sync(&cards, dual);
        self.report_glance(cx);
        let showing: Vec<_> = cards
            .iter()
            .filter(|entry| !entry.key.is_empty())
            .map(|entry| entry.key.clone())
            .collect();
        if showing != self.peek.seen {
            self.peek.seen = showing.clone();
            self.tell(Deed::HoverSeen { keys: showing }, cx);
        }
    }

    fn current_hover(
        &self,
        id: u64,
        button: Option<usize>,
        window: &Window,
        cx: &App,
    ) -> Option<&HoverEntry> {
        if self.picture.is_some()
            || self.window.get() != Some(window.window_handle())
            || self.face != Face::Peek
            || self.wanted_face() != Face::Peek
        {
            return None;
        }
        let shown = self.peek.targets.shown.iter().find(|shown| match button {
            None => shown.ids.body == id,
            Some(index) => shown.ids.buttons.get(index) == Some(&id),
        })?;
        let at = now(cx);
        if self.own_page().is_some() {
            return None;
        }
        let current = self.choose_peeks(at, Lang::En);
        let entry = &shown.entry;
        if entry.key.is_empty() {
            return (button.is_none()
                && current.entries.is_empty()
                && self.empty_card(at, Theme::of(cx).lang).as_ref() == Some(entry))
            .then_some(entry);
        }
        if !self.peek.seen.contains(&entry.key)
            || !current.entries.contains(&entry)
            || button.is_some_and(|index| index >= button_count(entry, self.is_dual(current.entries.len())))
        {
            return None;
        }
        Some(entry)
    }

    pub(crate) fn hover_card_pressed(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.current_hover(id, None, window, cx).cloned() else {
            return;
        };
        self.close_peek(true);
        if super::super::missed::is_missed(&entry.key) {
            self.open_missed(&entry.key, window, cx);
        } else if super::super::tags::is_tag(&entry.key) {
            self.open_tag(&entry.key, window, cx);
        } else if entry.key.is_empty() {
            self.unfold(OpenedBy::Click, window, cx);
        } else if let Some(deed) = entry.body_press() {
            self.tell(deed, cx);
            self.changed(window, cx);
        } else if let Some(page) = entry.page {
            self.open_at(Some(&page), OpenedBy::Click, window, cx);
        } else {
            self.open_page_of(&entry.plugin, window, cx);
        }
    }

    pub(crate) fn hover_button_pressed(
        &mut self,
        id: u64,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.current_hover(id, Some(index), window, cx) else {
            return;
        };
        let button = &entry.buttons[index];
        if button.disabled || button.busy || button.action.is_empty() {
            return;
        }
        self.tell(
            Deed::HoverPressed {
                key: entry.key.clone(),
                action: Some(button.action.clone()),
            },
            cx,
        );
    }
}
