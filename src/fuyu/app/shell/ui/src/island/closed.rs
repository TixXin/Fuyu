use std::collections::VecDeque;

use app_kit::{Theme, Tone, icon::IconSource, lively, unit};
use app_shell_core::{
    arbiter::{
        banner::{Banner, Closed as Why},
        lane::Lane,
        notices::Mode,
    },
    bar::closed::{Content, Mark},
    motion::curve::EASE,
    open::session::OpenedBy,
    place::Notch,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::{Face, Island, now};
use crate::{
    bar::{ITEM_HEIGHT, Turn},
    host::{HoverEntry, LineEntry, Notice, TrailEntry},
    words::named,
};

pub(super) const MISSED: &str = "fuyu#missed";
const BORROWED: &str = "notice borrowed ";
const MOST_MISSED: usize = 20;
const LOOKED_MS: f64 = 800.0;
const LEAST_TURNING: f64 = 30.0;
const DOT: f32 = 7.0;

struct Borrowed {
    entry: TrailEntry,
    until: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct Missed {
    plugin: String,
    title: String,
    body: String,
    icon: Option<IconSource>,
    page: Option<SharedString>,
}

#[derive(Clone, Debug)]
struct Turning {
    item: SharedString,
    plugin: String,
    id: String,
    text: SharedString,
    icon: Option<IconSource>,
    tone: Tone,
    since: f64,
    back: Option<f64>,
}

#[derive(Default)]
pub(super) struct Closed {
    pub(super) offered: Vec<TrailEntry>,
    lines: Vec<LineEntry>,
    borrowed: Option<Borrowed>,
    pub(super) widths: Vec<f64>,
    pub(super) over: bool,
    turning: Option<Turning>,
    missed: VecDeque<Missed>,
    missed_since: Option<f64>,
    touched: bool,
}

impl Closed {
    pub(super) fn due_at(&self) -> Option<f64> {
        self.borrowed.as_ref().map(|held| held.until)
    }

    pub(super) fn stopped(&mut self, plugin: &str) {
        self.offered.retain(|entry| entry.plugin != plugin);
        self.lines.retain(|entry| entry.plugin != plugin);
        self.borrowed.take_if(|held| held.entry.plugin == plugin);
        self.missed.retain(|one| one.plugin != plugin);
    }
}

fn wants_the_user(entry: &TrailEntry, lane: Lane) -> bool {
    lane == Lane::NeedsYou && !(entry.text.is_empty() && entry.icon.is_none())
}

impl Island {
    pub(super) fn offer_trail(&mut self, offered: Vec<TrailEntry>, at: f64) -> bool {
        let borrowed = self.closed.borrowed.as_ref().map(|held| (held.entry.key.clone(), held.until));
        let borrows = self.settings.closed.acts_as() == Content::Borrow;
        let fresh = borrows.then(|| {
            offered.iter().find(|entry| {
                wants_the_user(entry, self.desk.lane(&entry.plugin, entry.lane))
                    && !self.settings.closed.shows(&entry.key)
                    && !self.closed.offered.iter().any(|old| {
                        old.key == entry.key && old.text == entry.text && old.lane == entry.lane
                    })
            }).cloned()
        }).flatten();
        self.closed.offered = offered;
        self.pick_trail();
        match fresh {
            Some(entry) if !self.desk.is_quiet() => {
                let until = at + self.settings.closed.borrow_ms();
                self.closed.borrowed = Some(Borrowed { entry, until });
            }
            _ => {
                let (offered, desk) = (&self.closed.offered, &self.desk);
                self.closed.borrowed.take_if(|held| !offered.iter().any(|entry| {
                    entry.key == held.entry.key && wants_the_user(entry, desk.lane(&entry.plugin, entry.lane))
                }));
            }
        }
        borrowed != self.closed.borrowed.as_ref().map(|held| (held.entry.key.clone(), held.until))
    }

    pub(super) fn pick_trail(&mut self) {
        let closed = &self.settings.closed;
        self.trail = self.closed.offered.iter().filter(|entry| closed.shows(&entry.key)).cloned().collect();
        if closed.acts_as() != Content::Borrow {
            self.closed.borrowed = None;
        }
    }

    pub(super) fn refit_bar(&mut self, cx: &mut Context<Self>) {
        self.pick_trail();
        self.quiet_button(cx);
        self.recheck_trail();
        let lines = self.all_lines();
        self.set_lines(lines, cx);
    }

    pub(super) fn sift_lines(&mut self, lines: Vec<LineEntry>) -> Vec<LineEntry> {
        let (kept, shown) = if self.settings.closed.is_fixed() { (lines, Vec::new()) } else { (Vec::new(), lines) };
        self.closed.lines = kept;
        shown
    }

    pub(super) fn all_lines(&self) -> Vec<LineEntry> {
        if self.closed.lines.is_empty() { self.lines_shown() } else { self.closed.lines.clone() }
    }

    pub(super) fn covers_bar(&self) -> bool {
        self.lines.notch().is_none() && self.wanted_face() == Face::Bar && !self.flashing()
            && !self.shows_column() && self.cover().is_some()
    }

    pub(super) fn cover(&self) -> Option<LineEntry> {
        if self.settings.closed.acts_as() != Content::Borrow {
            return None;
        }
        self.notice_preview().or_else(|| {
            let entry = &self.closed.borrowed.as_ref()?.entry;
            Some(LineEntry {
                key: format!("{BORROWED}{}", entry.key).into(),
                plugin: entry.plugin.clone(),
                name: entry.name.clone(),
                spans: vec![app_kit::text::Span::new(if entry.text.is_empty() { entry.name.clone() } else { entry.text.clone() })],
                lane: Lane::NeedsYou,
                icon: entry.icon.clone(),
                page: entry.page.clone(),
                ..LineEntry::default()
            })
        })
    }

    pub(super) fn end_borrowing(&mut self, at: f64) {
        self.closed.borrowed.take_if(|held| at >= held.until);
    }

    pub(super) fn press_cover(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if !key.starts_with(BORROWED) {
            return self.press_preview(key, window, cx);
        }
        let Some(held) = self.closed.borrowed.take() else { return };
        match held.entry.page {
            Some(page) => self.open_at(Some(&page), OpenedBy::Click, window, cx),
            None => self.open_page_of(&held.entry.plugin, window, cx),
        }
    }

    pub(super) fn draw_cover(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let entry = self.cover().filter(|_| self.covers_bar())?;
        self.aiming.buttons.borrow_mut().clear();
        self.peek.item_spots.borrow_mut().clear();
        let words: SharedString = entry.spans.iter().map(|span| span.text.as_ref()).collect::<String>().into();
        let (focus, key) = (theme.colors.focus, entry.key.clone());
        Some(super::lines::row(theme)
            .id("bar-cover")
            .role(Role::Button)
            .aria_label(named(&entry.name, &words, theme.lang))
            .w(px((self.plan.width / self.settings.collapsed_scale) as f32))
            .h(px((self.bar_height() / self.settings.collapsed_scale) as f32))
            .px(unit(crate::bar::PADDING as f32))
            .justify_center()
            .text_color(if entry.lane == Lane::NeedsYou { theme.tone(Tone::Warn) } else { theme.colors.text })
            .tab_index(0).tab_stop(lively(cx)).cursor_pointer()
            .focus_visible(move |style| style.bg(focus.opacity(0.25)))
            .children(super::lines::icon(&entry))
            .child(div().min_w_0().truncate().child(words))
            .on_click(cx.listener(move |island, click, window, cx| {
                cx.stop_propagation();
                if !island.was_dragged(click) {
                    island.press_cover(&key, window, cx);
                }
            }))
            .into_any_element())
    }

    fn pending(&self) -> Option<Tone> {
        if !self.settings.closed.is_fixed() || self.closed.borrowed.is_some() {
            return None;
        }
        let away = self.closed.offered.iter().filter(|entry| {
            !self.settings.closed.shows(&entry.key)
                && wants_the_user(entry, self.desk.lane(&entry.plugin, entry.lane))
        }).map(|entry| entry.tone);
        let lines = self.closed.lines.iter()
            .filter(|line| self.desk.lane(&line.plugin, line.lane) == Lane::NeedsYou)
            .map(|_| Tone::Warn);
        let mut tones = away.chain(lines).map(|tone| if tone == Tone::Danger { tone } else { Tone::Warn });
        let first = tones.next();
        if first == Some(Tone::Danger) || tones.any(|tone| tone == Tone::Danger) {
            return Some(Tone::Danger);
        }
        first.or_else(|| (!self.closed.missed.is_empty()).then_some(Tone::Info))
    }

    fn mark_shown(&self, mark: Mark) -> Option<Tone> {
        let shown = self.settings.closed.mark == mark && matches!(self.wanted_face(), Face::Bar) && !self.flashing();
        shown.then(|| self.pending()).flatten()
    }

    pub(super) fn glowing_mark(&self) -> Option<Tone> {
        self.mark_shown(Mark::Glow)
    }

    pub(super) fn with_mark(&self, bar: AnyElement, theme: &Theme) -> AnyElement {
        let Some(tone) = self.mark_shown(Mark::Dot) else { return bar };
        let dot = div().absolute().size(unit(DOT)).rounded_full().bg(theme.tone(tone));
        let height = (self.bar_height() / self.settings.collapsed_scale) as f32;
        let placed = if self.shows_column() {
            div().absolute().bottom(unit(5.0)).left_0().w_full().flex().justify_center().child(dot.relative())
        } else {
            div().absolute().top_0().right(unit(4.0)).h(px(height)).flex().items_center().child(dot.relative())
        };
        div().relative().child(bar).child(placed).into_any_element()
    }

    pub(super) fn turns_an_item(&self) -> bool {
        !self.shows_column() && self.widest_item().is_some()
    }

    fn widest_item(&self) -> Option<SharedString> {
        let drawn = self.plan.left.iter().chain(&self.plan.center).chain(&self.plan.right);
        let known = drawn.filter_map(|&at| Some((*self.closed.widths.get(at)?, self.trail.get(at)?)));
        known.filter(|(width, entry)| *width >= LEAST_TURNING && entry.key != super::notices::QUIET)
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, entry)| entry.key.clone())
    }

    pub(super) fn flips(&self, banner: &Banner) -> bool {
        !self.is_open() && !self.is_tucked() && !self.flashing()
            && self.mode_of(banner) == Mode::Flip && !self.reminders.is_revealed(banner)
    }

    pub(super) fn sync_turning(&mut self, at: f64) {
        let shown = self.desk.banners().shown().filter(|banner| self.flips(banner));
        let same = |turn: &Turning| shown.is_some_and(|banner| banner.is(&turn.plugin, &turn.id));
        if self.closed.turning.as_ref().is_some_and(same) {
            return;
        }
        if let Some(banner) = shown
            && let Some(item) = self.widest_item()
            && let Some(notice) = self.notices.iter().find(|one| one.banner.is(&banner.plugin, &banner.id))
        {
            self.closed.turning = Some(Turning {
                item,
                plugin: banner.plugin.clone(),
                id: banner.id.clone(),
                text: banner.title.clone().into(),
                icon: notice.icon.clone(),
                tone: if notice.tone == Tone::Plain { Tone::Accent } else { notice.tone },
                since: at,
                back: None,
            });
        } else if let Some(turn) = &mut self.closed.turning {
            turn.back.get_or_insert(at);
        }
    }

    fn turning_share(&self, at: f64, length: f64) -> f64 {
        let Some(turn) = &self.closed.turning else { return 0.0 };
        let part = |since: f64| if length > 0.0 { EASE.at(((at - since) / length).clamp(0.0, 1.0)) } else { 1.0 };
        turn.back.map_or_else(|| part(turn.since), |back| 1.0 - part(back))
    }

    fn turning_length(&self, cx: &Context<Self>) -> f64 {
        if self.stands_still(cx) { 0.0 } else { Self::theme(cx).motion.slide.as_secs_f64() * 1_000.0 }
    }

    pub(super) fn step_turning(&mut self, cx: &Context<Self>) {
        let (at, length) = (now(cx), self.turning_length(cx));
        self.closed.turning.take_if(|turn| turn.back.is_some_and(|back| at - back >= length));
    }

    pub(super) fn is_turning(&self, at: f64, slide_ms: f64) -> bool {
        self.closed.turning.as_ref().is_some_and(|turn| at - turn.back.unwrap_or(turn.since) < slide_ms)
    }

    pub(super) fn turned_item(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<Turn> {
        let turn = self.closed.turning.as_ref()?;
        let share = self.turning_share(now(cx), self.turning_length(cx));
        let (plugin, id) = (turn.plugin.clone(), turn.id.clone());
        let focus = theme.colors.focus;
        let front = turn.back.is_none();
        let face = super::lines::row(theme)
            .id("turned-item")
            .size_full()
            .gap(unit(5.0))
            .justify_center()
            .text_color(theme.tone(turn.tone))
            .children(turn.icon.clone().map(|icon| app_kit::icon::Icon::new(icon).size(app_kit::Size::S).paint(turn.tone)))
            .child(div().min_w_0().truncate().child(turn.text.clone()))
            .when(front, |made| {
                made.role(Role::Button).aria_label(turn.text.clone())
                    .tab_index(0).tab_stop(lively(cx)).cursor_pointer()
                    .focus_visible(move |style| style.bg(focus.opacity(0.25)))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |island, _, window, cx| {
                        cx.stop_propagation();
                        island.press_turned(&plugin, &id, window, cx);
                    }))
            });
        Some(Turn {
            item: turn.item.clone(),
            lift: ITEM_HEIGHT * share as f32,
            face: face.into_any_element(),
        })
    }

    fn press_turned(&mut self, plugin: &str, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.banners().shown().is_some_and(|banner| banner.is(plugin, id) && self.flips(banner)) {
            self.reveal_or_open(plugin.to_owned(), id.to_owned(), window, cx);
        }
    }

    pub(super) fn touch_card(&mut self, inside: bool) {
        self.closed.touched |= inside && self.desk.banners().shown().is_some();
    }

    pub(super) fn card_changed(&mut self) {
        self.closed.touched = false;
    }

    pub(super) fn note_missed(&mut self, notice: &Notice, why: Why) {
        let banner = &notice.banner;
        let seen = self.closed.touched || self.is_open();
        if !self.reminders.settings.missed || why != Why::Expired || seen || banner.stays()
            || self.picture.is_some() || banner.title.is_empty() && banner.body.is_empty()
        {
            return;
        }
        let page = notice.page.clone().filter(|key| self.entry(key).is_some()).or_else(|| self.page_of(&banner.plugin));
        if self.closed.missed.len() >= MOST_MISSED {
            self.closed.missed.pop_back();
        }
        self.closed.missed.push_front(Missed {
            plugin: banner.plugin.clone(),
            title: banner.title.clone(),
            body: banner.body.clone(),
            icon: notice.icon.clone(),
            page,
        });
        self.closed.missed_since = None;
    }

    pub(super) fn missed_card(&self) -> Option<HoverEntry> {
        let first = self.closed.missed.front()?;
        let others = self.closed.missed.len() - 1;
        Some(HoverEntry {
            key: MISSED.into(),
            plugin: MISSED.into(),
            title: if first.title.is_empty() { first.body.clone().into() } else { first.title.clone().into() },
            body: if first.title.is_empty() { SharedString::default() } else { first.body.clone().into() },
            badge: if others > 0 { format!("+{others}").into() } else { SharedString::default() },
            icon: first.icon.clone().or_else(|| Some(IconSource::Name("bell".into()))),
            tone: Tone::Info,
            page: first.page.clone(),
            ..HoverEntry::default()
        })
    }

    pub(super) fn follow_missed(&mut self, cx: &mut Context<Self>) {
        let (at, before) = (now(cx), self.closed.missed.len());
        if self.peek.seen.iter().any(|key| key == MISSED) {
            self.closed.missed_since.get_or_insert(at);
        } else if let Some(since) = self.closed.missed_since.take()
            && at - since >= LOOKED_MS
        {
            self.closed.missed.clear();
        }
        if before != self.closed.missed.len() {
            self.sync_hover_entries(cx);
        }
    }

    pub(super) fn open_missed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.closed.missed.front().and_then(|one| one.page.clone());
        self.closed.missed.clear();
        self.sync_hover_entries(cx);
        self.open_at(page.as_deref(), OpenedBy::Click, window, cx);
    }
}

impl Island {
    pub(super) fn settle_card_place(&mut self, notice: Option<&Notice>) {
        if let Some(notice) = notice {
            let banner = &notice.banner;
            self.closed.over = !banner.plugin.is_empty() && self.mode_of(banner) == Mode::Peek;
        }
    }

    pub(super) fn card_notch(&self, inside_panel: bool) -> Option<Notch> {
        if inside_panel {
            return None;
        }
        let under_bar = || Notch::real(0.0, self.bar_height());
        self.lines.notch().or_else(|| self.closed.over.then(under_bar))
    }

    pub(super) fn keeps_bar_over_card(&self) -> bool {
        self.closed.over && self.wanted_face() == Face::Card && self.said.is_none() && !self.lists_more()
    }
}
