use std::{collections::HashSet, time::Duration};

use app_kit::{
    Motion, Size, Theme, Tone,
    icon::Icon,
    text::{Span, Text},
    lively, unit,
};
use app_shell_core::{
    arbiter::lane::Lane,
    bar::line::{Line, Lines as Book, pieces},
    motion::{
        curve::EASE,
        preset::{Timing, Track},
    },
    open::session::OpenedBy,
    place::{NOTCH_DROP_HEIGHT, Notch},
};
use gpui::{
    AnyElement, App, AvailableSpace, Context, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder,
    px, size,
};

use super::{Face, Island, live::Source, now};
use crate::{host::LineEntry, letters::lettered, words::named};

#[derive(Clone, Copy, Debug)]
struct Fade {
    leaves: bool,
    from: f64,
    since: f64,
    lasts: f64,
}

#[derive(Default)]
pub(super) struct Lines {
    entries: Vec<LineEntry>,
    preview: Option<LineEntry>,
    book: Book,
    drawn: Option<LineEntry>,
    retired: bool,
    fade: Option<Fade>,
    opacity: f64,
    natural: f64,
    seen: Option<SharedString>,
    notch: Option<Notch>,
    has_row: bool,
    wake: Option<Task<()>>,
}

impl Fade {
    fn at(&self, now: f64) -> f64 {
        let to = if self.leaves { 0.0 } else { 1.0 };
        let share = if self.lasts > 0.0 {
            EASE.at((now - self.since) / self.lasts)
        } else {
            1.0
        };
        self.from + (to - self.from) * share
    }

    fn is_done(&self, now: f64) -> bool {
        now - self.since >= self.lasts
    }
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

fn written(entry: &LineEntry) -> String {
    entry.spans.iter().map(|span| span.text.as_ref()).collect()
}

fn cleaned(entry: LineEntry) -> LineEntry {
    let texts = pieces(entry.spans.iter().map(|span| span.text.as_ref()));
    let spans = entry.spans.into_iter().zip(texts);
    let spans = spans
        .filter(|(_, text)| !text.is_empty())
        .map(|(span, text)| Span {
            text: text.into(),
            link: SharedString::default(),
            ..span
        })
        .collect();
    LineEntry { spans, ..entry }
}

fn icon(entry: &LineEntry) -> Option<Icon> {
    let tone = if entry.lane == Lane::NeedsYou {
        Tone::Warn
    } else {
        Tone::Dim
    };
    let icon = entry.icon.clone()?;
    Some(Icon::new(icon).size(Size::S).paint(tone))
}

fn row(theme: &Theme) -> gpui::Div {
    lettered(theme)
        .flex()
        .items_center()
        .gap(unit(6.0))
        .text_size(theme.text_size(Size::S))
        .line_height(theme.line_height(Size::S))
}

impl Lines {
    pub(super) fn notch(&self) -> Option<Notch> {
        self.notch
    }

    pub(super) fn is_fading(&self) -> bool {
        self.fade.is_some()
    }

    pub(super) fn needs_you(&self) -> bool {
        self.front().is_some_and(|line| line.lane == Lane::NeedsYou)
    }

    pub(super) fn looked(&mut self, now: f64) {
        self.book.looked(now);
    }

    pub(super) fn grew(&mut self, has_row: bool) -> bool {
        let had_row = std::mem::replace(&mut self.has_row, has_row);
        has_row && !had_row
    }

    fn front(&self) -> Option<&LineEntry> {
        let key = self.book.front()?;
        self.entries.iter().find(|entry| entry.key == key)
    }

    fn step(&mut self, still: bool, motion: &Motion, now: f64) {
        let next = self.preview.as_ref().or_else(|| self.front()).cloned();
        if still || self.preview.is_some() || self.drawn.as_ref().is_some_and(|item| item.key.starts_with("notice ")) {
            (self.drawn, self.fade, self.opacity) = (next, None, 1.0);
            self.retired = false;
            return;
        }
        let begin = |leaves: bool, from: f64| {
            let lasts = ms(if leaves { motion.fast } else { motion.base });
            Fade {
                leaves,
                from,
                since: now,
                lasts,
            }
        };
        let opacity = self.fade.map_or(1.0, |fade| fade.at(now));
        let leaving = self.fade.filter(|fade| fade.leaves);
        let key = |line: &Option<LineEntry>| line.as_ref().map(|line| line.key.clone());
        if key(&self.drawn) == key(&next) {
            self.drawn = next;
            self.retired = false;
            if leaving.is_some() {
                self.fade = Some(begin(false, opacity));
            }
        } else if self.drawn.is_none() || leaving.is_some_and(|fade| fade.is_done(now)) {
            self.fade = next.is_some().then(|| begin(false, 0.0));
            self.drawn = next;
            self.retired = false;
        } else if leaving.is_none() {
            self.fade = Some(begin(true, opacity));
        }
        self.fade = self.fade.filter(|fade| fade.leaves || !fade.is_done(now));
        self.opacity = self.fade.map_or(1.0, |fade| fade.at(now));
    }

    pub(super) fn measured(
        &mut self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<(SharedString, f64)> {
        let entry = self.drawn.as_ref()?;
        let measure = if entry.measure.is_empty() {
            written(entry).into()
        } else {
            entry.measure.clone()
        };
        let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let drawn = row(theme)
            .whitespace_nowrap()
            .children(icon(entry))
            .child(measure.clone())
            .into_any_element()
            .layout_as_root(room, window, cx);
        self.natural = f64::from(f32::from(drawn.width)).ceil();
        Some((measure, self.natural))
    }
}

impl Island {
    pub fn set_lines(&mut self, lines: Vec<LineEntry>, cx: &mut Context<Self>) {
        let mut known = HashSet::new();
        let entries: Vec<_> = lines
            .into_iter()
            .map(cleaned)
            .filter(|entry| !entry.spans.is_empty() && known.insert(entry.key.clone()))
            .collect();
        let asked = entries.iter().map(|entry| Line {
            key: entry.key.to_string(),
            plugin: entry.plugin.to_string(),
            lane: entry.lane,
            lasts_ms: entry.lasts_ms,
            revision: entry.revision,
        });
        self.lines.book.put(asked, now(cx));
        self.lines.entries = entries;
        self.turn_lines(cx);
    }

    pub fn set_notch(&mut self, notch: Option<Notch>, cx: &mut Context<Self>) {
        self.lines.notch = notch;
        cx.notify();
    }

    pub(super) fn drop_lines(&mut self, plugin: &str, cx: &mut Context<Self>) {
        let kept = self.lines.entries.iter();
        let kept = kept.filter(|entry| entry.plugin != plugin).cloned();
        self.set_lines(kept.collect(), cx);
    }

    pub(super) fn turn_lines(&mut self, cx: &mut Context<Self>) {
        let at = now(cx);
        self.lines.preview = self.notice_preview();
        let visible = !self.is_hidden() && self.wanted_face() == Face::Bar && !self.flashing() && self.lines.preview.is_none();
        let desk = &self.desk;
        let lane_of = |plugin: &str, lane| desk.lane(plugin, lane);
        let ended = self.lines.book.turn(visible, desk.order(), lane_of, at);
        let valid = |key: &SharedString, plugin: &SharedString, page: Option<&SharedString>| {
            let matches = |line: &LineEntry| line.key == *key && line.plugin == *plugin && line.page.as_ref() == page;
            if key.starts_with("notice ") {
                self.lines.preview.as_ref().is_some_and(matches)
            } else {
                !ended.iter().any(|over| over.key == key.as_ref())
                    && self.lines.entries.iter().any(matches)
            }
        };
        if let Some(line) = &self.lines.drawn {
            self.lines.retired |= !valid(&line.key, &line.plugin, line.page.as_ref());
        }
        self.live.borrow_mut().line.take_if(|line| {
            !valid(&line.key, &line.plugin, Some(&line.page))
        });
        self.lines.wake = self.lines.book.due_at(at).map(|due| {
            let wait = Duration::from_secs_f64((due - at).max(0.0) / 1000.0);
            cx.spawn(async move |island, cx| {
                cx.background_executor().timer(wait).await;
                drop(island.update(cx, Self::turn_lines));
            })
        });
        let seen = self.lines.front().filter(|_| visible);
        let seen = seen.map(|entry| entry.key.clone());
        if seen != self.lines.seen {
            self.host.line_seen(seen.as_ref(), cx);
            self.lines.seen = seen;
        }
        for over in ended {
            self.host.line_over(&over.key.into(), over.revision, cx);
        }
        cx.notify();
    }

    pub(super) fn line_acts_without_page(&self) -> bool {
        self.lines.preview.as_ref().or_else(|| self.lines.front()).is_some_and(|line| line.page.is_none())
    }

    fn line_showing(&self) -> Option<&LineEntry> {
        let front = self.lines.preview.as_ref().or_else(|| self.lines.front())?;
        (self.wanted_face() == Face::Bar && !self.flashing()).then_some(front)
    }

    pub(super) fn line_only_acts(&self) -> bool {
        self.line_showing().is_some_and(|line| line.page.is_none())
    }

    fn line_marker(&self, entry: &LineEntry) -> Option<AnyElement> {
        if self.picture.is_some() || self.lines.retired || self.lines.opacity as f32 <= 0.0
            || (self.lines.notch.is_none() && self.plan.line <= 0.0)
        {
            return None;
        }
        let source = Source {
            key: entry.key.clone(),
            plugin: entry.plugin.clone(),
            page: entry.page.clone().filter(|page| !page.is_empty())?,
        };
        let live = self.live.clone();
        Some(gpui::canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let mut frame = live.borrow_mut();
                if frame.bar && !bounds.intersect(&window.content_mask().bounds).is_empty() {
                    frame.line = Some(source);
                }
            },
        ).absolute().top_0().left_0().size_full().into_any_element())
    }

    pub(super) fn line_leads_to(&self) -> Option<String> {
        let front = self.lines.front()?;
        let page = front.page.as_ref()?;
        (front.lane == Lane::NeedsYou).then(|| page.to_string())
    }

    pub(super) fn step_line(&mut self, cx: &App) {
        let wanted = self.wanted_face();
        if wanted != Face::Bar && self.morph.is_some() {
            self.lines.fade = None;
            self.lines.opacity = 1.0;
            return;
        }
        let still = self.settings.motion.reduced
            || cx.reduce_motion()
            || self.morph.is_none()
            || self.face != Face::Bar;
        let lengths = Self::theme(cx).motion;
        self.lines.step(still, &lengths, now(cx));
    }

    pub(super) fn bar_height(&self) -> f64 {
        let notch = self.lines.notch;
        notch.map_or(self.settings.bar_height * self.settings.collapsed_scale, |notch| notch.height)
    }

    pub(super) fn shows_column(&self) -> bool {
        self.put.stage().side().is_some() && !self.flashing() && self.lines.preview.is_none()
    }

    pub(super) fn row_height(&self) -> f64 {
        #[cfg(target_os = "macos")]
        let has_space = self.has_mac_space_row();
        #[cfg(not(target_os = "macos"))]
        let has_space = false;
        if self.lines.notch.is_some() && (has_space || self.lines.drawn.is_some()) {
            NOTCH_DROP_HEIGHT
        } else {
            0.0
        }
    }

    pub(super) fn draw_line(
        &self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let entry = self.lines.drawn.as_ref()?;
        let key = entry.key.clone();
        let centered = self.lines.notch.is_some();
        let given = if key.starts_with("notice ") { None } else { self.host.line(&key, centered, window, cx) };
        let width = given.as_ref().map(|_| px((self.lines.natural * self.settings.collapsed_scale) as f32));
        let inside = given.unwrap_or_else(|| {
            let text = Text::new("line-text", entry.spans.iter().cloned());
            text.lines(1).size(Size::S).into_any_element()
        });
        let focus = theme.colors.focus;
        let accessible = key.clone();
        let island = cx.weak_entity();
        let made = row(theme)
            .id(SharedString::from(format!("line {key}")))
            .role(Role::Button)
            .aria_label(named(&entry.name, &written(entry), theme.lang))
            .tab_index(0).tab_stop(lively(cx))
            .focus_visible(move |style| style.bg(focus.opacity(0.25)))
            .on_a11y_action(gpui::accesskit::Action::Click, move |_, window, cx| {
                drop(island.update(cx, |island, cx| island.line_pressed(&accessible, window, cx)));
            })
            .min_w_0()
            .max_w_full()
            .overflow_hidden()
            .cursor_pointer()
            .opacity(self.lines.opacity as f32)
            .on_click(cx.listener(move |island, click, window, cx| {
                cx.stop_propagation();
                if !island.was_dragged(click) {
                    island.line_pressed(&key, window, cx);
                }
            }))
            .children(icon(entry))
            .children(self.line_marker(entry))
            .when_some(width, |made, width| made.w(width))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .when(width.is_some(), |made| made.flex_1())
                    .child(inside),
            );
        Some(made.into_any_element())
    }

    fn line_pressed(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if key.starts_with("notice ") {
            return self.press_preview(key, window, cx);
        }
        let entry = self.lines.entries.iter().find(|entry| entry.key == *key);
        let Some(page) = entry.map(|entry| entry.page.clone()) else {
            return;
        };
        self.host.line_pressed(key, cx);
        if let Some(page) = page {
            self.open_at(Some(&page), OpenedBy::Click, window, cx);
        }
    }
}

pub(super) fn at_once() -> Timing {
    let track = Track {
        ms: 0.0,
        delay: 0.0,
        curve: EASE,
    };
    Timing {
        width: track,
        height: track,
        radius: track,
        enter_ms: 0.0,
        enter_delay: 0.0,
        leave_ms: 0.0,
        bloom_ms: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use app_kit::{Spec, Theme};

    use super::{Line, LineEntry, Lines, Motion, ms};

    fn put(lines: &mut Lines, keys: &[&'static str], revision: u64, now: f64) {
        let asked = keys.iter().map(|key| Line {
            key: (*key).to_owned(),
            plugin: (*key).to_owned(),
            revision,
            ..Line::default()
        });
        lines.book.put(asked, now);
        let entries = keys.iter().map(|key| LineEntry {
            key: (*key).into(),
            revision,
            ..LineEntry::default()
        });
        lines.entries = entries.collect();
        lines.book.turn(true, &[], |_, lane| lane, now);
    }

    fn at(lines: &mut Lines, motion: &Motion, now: f64) -> (Option<String>, f64) {
        lines.step(false, motion, now);
        let key = lines.drawn.as_ref().map(|line| line.key.to_string());
        (key, lines.opacity)
    }

    #[test]
    fn the_old_words_fade_out_before_the_new_ones_fade_in_and_an_edit_does_not_fade() {
        let motion = Theme::new(&Spec::default()).motion;
        let (fast, base) = (ms(motion.fast), ms(motion.base));
        let some = |key: &str| Some(key.to_owned());
        let mut lines = Lines::default();
        put(&mut lines, &["a"], 1, 0.0);
        assert_eq!(at(&mut lines, &motion, 0.0), (some("a"), 0.0));
        let (_, half) = at(&mut lines, &motion, base / 2.0);
        assert!(half > 0.0 && half < 1.0);
        assert_eq!(at(&mut lines, &motion, base), (some("a"), 1.0));
        assert!(!lines.is_fading());
        put(&mut lines, &["a"], 2, 1_000.0);
        assert_eq!(at(&mut lines, &motion, 1_000.0), (some("a"), 1.0));
        assert_eq!(lines.drawn.as_ref().map(|line| line.revision), Some(2));
        put(&mut lines, &["b"], 1, 9_000.0);
        assert_eq!(at(&mut lines, &motion, 9_000.0), (some("a"), 1.0));
        let (still_old, less) = at(&mut lines, &motion, 9_000.0 + fast / 2.0);
        assert!(still_old == some("a") && less < 1.0);
        assert_eq!(at(&mut lines, &motion, 9_000.0 + fast), (some("b"), 0.0));
        assert_eq!(
            at(&mut lines, &motion, 9_000.0 + fast + base),
            (some("b"), 1.0)
        );
        put(&mut lines, &[], 1, 20_000.0);
        assert_eq!(at(&mut lines, &motion, 20_000.0), (some("b"), 1.0));
        assert_eq!(at(&mut lines, &motion, 20_000.0 + fast), (None, 1.0));
        assert!(!lines.is_fading());
    }

    #[test]
    fn words_that_come_back_while_fading_out_go_on_from_where_they_were() {
        let motion = Theme::new(&Spec::default()).motion;
        let mut lines = Lines::default();
        put(&mut lines, &["a"], 1, 0.0);
        at(&mut lines, &motion, 0.0);
        at(&mut lines, &motion, 1_000.0);
        put(&mut lines, &[], 1, 2_000.0);
        at(&mut lines, &motion, 2_000.0);
        let middle = 2_000.0 + ms(motion.fast) / 2.0;
        let (_, left) = at(&mut lines, &motion, middle);
        put(&mut lines, &["a"], 2, middle);
        let (key, back) = at(&mut lines, &motion, middle);
        assert_eq!((key.as_deref(), back), (Some("a"), left));
    }
}
