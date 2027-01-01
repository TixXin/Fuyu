use app_kit::{Tone, icon::IconSource};
use app_shell_core::bar::peek::{self, Peek, WhenEmpty, day_clock};

use super::Island;
use crate::{
    host::HoverEntry,
    peek::Dot,
    words::{Word, date_text},
};

pub(super) struct Chosen<'a> {
    pub(super) more: usize,
    pub(super) ordered: Vec<Peek>,
    pub(super) dots: Vec<Dot>,
    pub(super) entries: Vec<&'a HoverEntry>,
    pub(super) matched: bool,
}

impl Island {
    pub(super) fn choose_peeks(&self, at: f64, lang: app_kit::Lang) -> Chosen<'_> {
        let candidates = self.peek_candidates(at);
        let ordered: Vec<Peek> = peek::ordered(&candidates, &self.settings.peek)
            .into_iter()
            .cloned()
            .collect();
        let together = self.cards_together();
        let turns = ordered.len().div_ceil(together).max(1);
        let matched = self
            .peek
            .hovered_item
            .as_deref()
            .and_then(|item| peek::for_item(&candidates, item, &self.settings.peek))
            .cloned();

        let has_match = matched.is_some();
        let (shown, active_turn) = if let Some(first) = matched {
            let index = ordered
                .iter()
                .position(|card| card.plugin == first.plugin)
                .unwrap_or(0);
            let mut picked = vec![first];
            if together > 1
                && let Some(second) = ordered
                    .iter()
                    .find(|card| card.plugin != picked[0].plugin)
                    .cloned()
            {
                picked.push(second);
            }
            (picked, index / together)
        } else if let Some(turn) = self.peek.manual_turn.filter(|_| !ordered.is_empty()).or(self.peek.pages.is_paged().then_some(0)) {
            let turn = turn % turns;
            let picked = ordered
                .iter()
                .skip(turn * together)
                .take(together)
                .cloned()
                .collect();
            (picked, turn)
        } else {
            let refs: Vec<&Peek> = ordered.iter().collect();
            let picked: Vec<Peek> = peek::shown(&refs, &self.settings.peek, together, self.since_peek_ms(at))
                .into_iter()
                .cloned()
                .collect();
            let turn = picked
                .first()
                .and_then(|first| ordered.iter().position(|card| card.plugin == first.plugin))
                .map_or(0, |index| index / together);
            (picked, turn)
        };

        let find_entry = |plugin: &str| {
            self.peek
                .entries
                .iter()
                .find(|entry| entry.plugin.as_ref() == plugin)
        };
        let entries: Vec<&HoverEntry> = shown
            .iter()
            .filter_map(|card| find_entry(&card.plugin))
            .collect();
        let dots = if self.peek.pages.is_paged() {
            self.page_dots(lang)
        } else if turns > 1 {
            (0..turns)
                .map(|turn| {
                    let lead = &ordered[turn * together];
                    let title = find_entry(&lead.plugin)
                        .filter(|entry| !entry.title.is_empty())
                        .map(|entry| entry.title.clone())
                        .unwrap_or_else(|| {
                            if lead.plugin.is_empty() {
                                Word::HoverPreview.shared(lang)
                            } else {
                                lead.plugin.clone().into()
                            }
                        });
                    Dot {
                        turn,
                        title,
                        active: turn == active_turn,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let more = if self.peek.pages.is_paged() { ordered.len().saturating_sub(entries.len()) } else { 0 };
        Chosen {
            more,
            ordered,
            dots,
            entries,
            matched: has_match,
        }
    }

    pub(super) fn empty_card(&self, at: f64, lang: app_kit::Lang) -> Option<HoverEntry> {
        if self.peek.pages.is_paged() {
            return Some(HoverEntry {
                title: Word::NothingNow.shared(lang),
                icon: Some(IconSource::Name("sparkles".into())),
                ..HoverEntry::default()
            });
        }
        let clock = day_clock(at, self.host.utc_offset_minutes() * 60);
        let date = date_text(clock.month, clock.day, clock.weekday, lang);
        match self.settings.peek.empty {
            WhenEmpty::Hide => None,
            WhenEmpty::Summary => Some(HoverEntry {
                title: date,
                body: Word::TodaySummary.shared(lang),
                icon: Some(IconSource::Name("sparkles".into())),
                tone: Tone::Accent,
                ..HoverEntry::default()
            }),
            WhenEmpty::Clock => Some(HoverEntry {
                title: format!("{:02}:{:02}", clock.hour, clock.minute).into(),
                body: date,
                icon: Some(IconSource::Name("clock".into())),
                tone: Tone::Plain,
                ..HoverEntry::default()
            }),
        }
    }
}
