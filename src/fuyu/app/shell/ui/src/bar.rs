mod focus;
mod press;
mod spots;

pub(crate) use spots::ItemSpots;

use std::{cell::RefCell, rc::Rc};

use app_kit::{
    Amount, Lang, Radius, Reached, Size, Theme, Tone,
    icon::Icon,
    progress::{Progress, ProgressStyle},
    time_text::TimeText,
    timed_text::{Sung, SungText},
    lively, unit,
};
use app_shell_core::{
    bar::{
        items::{Offered, Placement, Zone},
        lanes::Side,
        line::{LineSize, plan_around, plan_beside},
        plan::{Measured, Plan, PlanRules, plan},
        room::{BarRoom, WidthMode},
    },
    open::linger::Bounds,
    place::{NOTCH_DROP_HEIGHT, Notch},
    settings::{BarTextAlign, IslandSettings},
};
use gpui::{
    AnyElement, App, AvailableSpace, Context, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Pixels, Role, SharedString, StatefulInteractiveElement, Styled,
    Window, canvas, div, prelude::FluentBuilder, px, size,
};

use crate::{
    host::TrailEntry,
    island::{Buttons, Island, trail::{Bindings, Slot}},
    letters::lettered,
    words::{Word, hidden_items, named},
};

pub const PADDING: f64 = 14.0;
pub const GAP: f64 = 10.0;
pub const CHIP: f64 = 30.0;
pub const ITEM_HEIGHT: f32 = 26.0;
const AFTER_THE_REST: u32 = 1 << 16;
const MIDDLE: &str = "fuyu#middle";

#[derive(Clone, Debug, PartialEq)]
pub struct BarLayout {
    pub saved: Vec<Placement>,
    pub drafting: bool,
    pub items: Vec<Placement>,
    pub offered: Vec<Offered>,
    pub measured: Option<BarFrame>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BarFrame {
    pub left: Vec<SharedString>,
    pub center: Vec<SharedString>,
    pub right: Vec<SharedString>,
    pub more: Vec<SharedString>,
    pub chip_on_left: bool,
    pub vertical: bool,
    pub width: f64,
    pub notch: Option<Notch>,
    pub notch_space: f64,
}

fn entry_text(entry: &TrailEntry) -> SharedString {
    if !entry.text.is_empty() {
        entry.text.clone()
    } else {
        entry.sung.as_ref().map(Sung::text).unwrap_or_default()
    }
}

fn item_contents(entry: &TrailEntry, theme: &Theme, live: bool, says: bool) -> gpui::Div {
    let id = |part: &'static str| SharedString::from(format!("{}-{part}", entry.key));
    let tone = entry.tone;
    let text = if says {
        entry_text(entry)
    } else {
        SharedString::default()
    };
    lettered(theme)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(unit(5.0))
        .h(unit(ITEM_HEIGHT))
        .whitespace_nowrap()
        .text_size(theme.text_size(Size::S))
        .line_height(theme.line_height(Size::S))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.tone(tone))
        .children(
            entry
                .icon
                .clone()
                .map(|icon| Icon::new(icon).size(Size::S).paint(tone)),
        )
        .children(entry.progress.clone().map(|amount| {
            let paint = if tone == Tone::Plain {
                Tone::Accent
            } else {
                tone
            };
            let amount = if live { amount } else { Amount::Value(0.0) };
            Progress::new(id("progress"), entry.name_or_text(&text, theme.lang), amount)
                .style(ProgressStyle::Ring)
                .size(Size::Xs)
                .paint(paint)
        }))
        .children(entry.time.clone().map(|clock| {
            TimeText::new(id("time"), clock)
                .size(Size::S)
                .paint(tone)
                .measured(!live)
        }))
        .when(!text.is_empty(), |made| match (&entry.sung, live) {
            (Some(sung), true) => {
                let mut sung = sung.clone();
                if sung.line.text.is_empty() && sung.line.words.is_empty() {
                    sung.line.text = text;
                }
                made.child(
                    SungText::new(id("sung"), sung)
                        .paint(tone)
                        .max_width(unit(200.0)),
                )
            }
            _ => made.child(div().max_w(unit(200.0)).truncate().child(text)),
        })
}

pub(crate) fn contents(entry: &TrailEntry, theme: &Theme) -> gpui::Div {
    item_contents(entry, theme, true, true)
}

fn name(theme: &Theme) -> gpui::Div {
    lettered(theme)
        .flex_none()
        .whitespace_nowrap()
        .text_size(theme.text_size(Size::S))
        .line_height(theme.line_height(Size::S))
        .font_weight(FontWeight::SEMIBOLD)
        .child(Word::Island.shared(theme.lang))
}

fn says(entry: &TrailEntry, shows_text: bool) -> bool {
    shows_text && !entry_text(entry).is_empty()
}

fn is_among_the_words(entry: &TrailEntry, placements: &[Placement], shows_text: bool) -> bool {
    !entry.center && says(entry, shows_text) && !placements.iter().any(|item| item.id == entry.key.as_ref())
}

pub(crate) fn original(entry: &TrailEntry) -> Offered {
    let zone = match entry.side {
        _ if entry.center => Zone::Center,
        Side::Left => Zone::Left,
        Side::Right => Zone::Right,
    };
    Offered::new(&entry.key, zone, entry.rank)
}

pub(crate) fn offer(entry: &TrailEntry, placements: &[Placement], group_words: bool) -> Offered {
    let mut item = original(entry);
    if is_among_the_words(entry, placements, group_words) {
        let after = match entry.side {
            Side::Left => AFTER_THE_REST,
            Side::Right => 2 * AFTER_THE_REST,
        };
        item.zone = Zone::Left;
        item.rank = item.rank.saturating_add(after);
    }
    item
}

fn shows_name(settings: &IslandSettings, notch: Option<Notch>) -> bool {
    settings.shows_name && settings.shows_text && notch.is_none()
}

impl TrailEntry {
    fn name_or_text(&self, text: &SharedString, lang: Lang) -> SharedString {
        if !self.name.trim().is_empty() {
            return self.name.clone();
        }
        if !text.trim().is_empty() {
            return text.clone();
        }
        let part = |s: &str| {
            s.starts_with(char::is_alphanumeric)
                && s.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        let source = self.plugin.trim();
        let scoped = source.strip_prefix('@').and_then(|s| s.split_once('/'));
        if part(source) || scoped.is_some_and(|(author, plugin)| part(author) && part(plugin)) {
            self.plugin.clone()
        } else {
            Word::Island.shared(lang)
        }
    }

    pub(crate) fn label(&self, lang: Lang) -> SharedString {
        let text = entry_text(self);
        let name = self.name_or_text(&text, lang);
        if text.trim().is_empty() || text.trim() == name.trim() {
            name
        } else {
            named(&name, &text, lang)
        }
    }
}

pub struct Plans {
    pub with_line: Plan,
    pub bare_width: f64,
    pub widths: Vec<f64>,
}

pub struct Turn {
    pub item: SharedString,
    pub lift: f32,
    pub face: AnyElement,
}

pub fn measured_plan(
    trail: &[TrailEntry],
    settings: &IslandSettings,
    (screen_width, notch): (f64, Option<Notch>),
    (line, middle): (Option<LineSize>, Option<f64>),
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Plans {
    let items: Vec<Measured> = trail
        .iter()
        .map(|entry| {
            let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
            let drawn = item_contents(entry, theme, false, settings.shows_text)
                .into_any_element()
                .layout_as_root(room, window, cx);
            Measured {
                offered: offer(entry, &settings.bar_items, settings.shows_text && notch.is_none()),
                width: f64::from(f32::from(drawn.width)),
            }
        })
        .collect();
    let room = BarRoom {
        width_extra: settings.bar_width_extra,
        screen_width,
        ..BarRoom::default()
    };
    let cap = room.cap(settings.bar_mode).min(screen_width.max(1.0));
    let fixed = match settings.bar_mode {
        WidthMode::Auto => None,
        WidthMode::Fixed => Some(settings.bar_fixed_width.min(cap)),
        WidthMode::Strip => Some((cap * settings.bar_strip_percent / 100.0).round()),
    };
    let lead = if shows_name(settings, notch) {
        let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let drawn = name(theme)
            .into_any_element()
            .layout_as_root(room, window, cx);
        f64::from(f32::from(drawn.width))
    } else {
        0.0
    };
    let rules = PlanRules {
        padding: PADDING,
        gap: GAP,
        chip: CHIP,
        cap,
        fixed,
        width_extra: settings.bar_width_extra,
        shows_more: settings.shows_more,
        lead,
    };
    let saved = &settings.bar_items;
    let planned = |items: &[Measured], line: Option<LineSize>| match (notch, line) {
        (Some(notch), line) => {
            let sides = (notch.width, room.max_wing_width(notch.width));
            plan_around(items, saved, rules, sides, line)
        }
        (None, Some(line)) => plan_beside(items, saved, rules, line),
        (None, None) => plan(items, saved, rules),
    };
    let with_middle = middle.map(|width| {
        let offered = Offered::new(MIDDLE, Zone::Center, u32::MAX);
        let mut all = items.clone();
        all.push(Measured { offered, width });
        all
    });
    let made = |line: Option<LineSize>| {
        let plain = planned(&items, line);
        let Some(all) = &with_middle else { return plain };
        let mut held = planned(all, line);
        if held.hold(items.len()) && held.keeps(&plain) { held } else { plain }
    };
    let bare = made(None);
    Plans {
        bare_width: bare.width,
        widths: items.iter().map(|item| item.width).collect(),
        with_line: line.map_or(bare, |line| made(Some(line))),
    }
}

pub struct Bar<'a> {
    pub trail: &'a [TrailEntry],
    pub plan: &'a Plan,
    pub settings: &'a IslandSettings,
    pub height: f64,
    pub notch: Option<Notch>,
    pub line: Option<AnyElement>,
    pub middle: Option<AnyElement>,
    pub turn: RefCell<Option<Turn>>,
    pub buttons: &'a Buttons,
    pub items: &'a ItemSpots,
    pub routes: Bindings,
}

impl Bar<'_> {
    fn notch_space(&self) -> f64 {
        self.notch.map_or(0.0, |notch| {
            notch.width + 2.0 * GAP * self.settings.collapsed_scale
        })
    }

    fn side(
        &self,
        side: Zone,
        zone: &[usize],
        name: Option<gpui::Div>,
        middle: Option<AnyElement>,
        theme: &Theme,
        cx: &mut Context<Island>,
    ) -> gpui::Div {
        let item = |(at, index): (usize, &usize)| {
            let entry = &self.trail[*index];
            let target = self.routes.drawn(entry, Slot::Bar(side, at));
            let made = self.turned(entry, item_contents(entry, theme, true, self.settings.shows_text))
                .id(entry.key.clone())
                .when(lively(cx), |made| {
                    made.role(Role::Button).aria_label(entry.label(theme.lang))
                })
                .rounded(theme.radius(Radius::Small))
                .cursor_pointer()
                .child(self.spot(entry.key.clone()))
                .when(entry.page.is_none(), |made| made.child(self.place()));
            focus::Item {
                key: entry.key.clone(),
                button: press::button(made, target, cx),
                vertical: false,
            }
        };
        let says = |index: &usize| says(&self.trail[*index], self.settings.shows_text);
        let at = zone.iter().position(says);
        let (before, after) = zone.split_at(at.unwrap_or(zone.len()));
        let (first, last) = if side == Zone::Right { (middle, None) } else { (None, middle) };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(unit(GAP as f32))
            .children(first)
            .children(before.iter().enumerate().map(item))
            .children(name)
            .children((before.len()..).zip(after).map(item))
            .children(last)
    }

    fn turned(&self, entry: &TrailEntry, contents: gpui::Div) -> gpui::Div {
        let Some(turn) = self.turn.borrow_mut().take_if(|turn| turn.item == entry.key) else { return contents };
        let face = div().absolute().left_0().top(unit(ITEM_HEIGHT - turn.lift)).w_full().h(unit(ITEM_HEIGHT)).child(turn.face);
        div()
            .relative()
            .flex_none()
            .h(unit(ITEM_HEIGHT))
            .overflow_hidden()
            .child(contents.top(unit(-turn.lift)))
            .child(face)
    }

    fn around_the_words(
        &self,
        row: gpui::Div,
        more: Option<AnyElement>,
        held: Option<AnyElement>,
        theme: &Theme,
        cx: &mut Context<Island>,
    ) -> gpui::Div {
        let (words, left): (Vec<usize>, Vec<usize>) = self
            .plan
            .left
            .iter()
            .copied()
            .partition(|index| self.among_the_words(*index));
        self.record(&left, &words, false);
        let right = &self.plan.right;
        let middle = self.side(Zone::Center, &words, self.name(theme), None, theme, cx).mx_auto();
        row.gap(unit(GAP as f32))
            .when(!left.is_empty(), |made| {
                made.child(self.side(Zone::Left, &left, None, None, theme, cx))
            })
            .child(div().flex_1().min_w_0().flex().child(middle))
            .when(!right.is_empty() || more.is_some() || held.is_some(), |made| {
                made.child(self.side(Zone::Right, right, None, held, theme, cx).children(more))
            })
    }

    fn name(&self, theme: &Theme) -> Option<gpui::Div> {
        shows_name(self.settings, self.notch).then(|| name(theme))
    }

    fn among_the_words(&self, index: usize) -> bool {
        is_among_the_words(&self.trail[index], &self.settings.bar_items, self.settings.shows_text)
    }

    fn has_words_in_the_middle(&self) -> bool {
        let mut shown = self.plan.left.iter();
        self.settings.text_align == BarTextAlign::Center
            && self.plan.center.is_empty()
            && self.plan.held != Some(Zone::Center)
            && self.notch.is_none()
            && self.line.is_none()
            && (shows_name(self.settings, None) || shown.any(|index| self.among_the_words(*index)))
    }

    fn spot(&self, key: SharedString) -> impl IntoElement + use<> {
        let items = Rc::clone(self.items);
        let note = move |place: gpui::Bounds<Pixels>, _: &mut Window, _: &mut App| {
            let side = |length: Pixels| f64::from(f32::from(length));
            items.borrow_mut().bounds.push((
                key.clone(),
                Bounds {
                    left: side(place.left()),
                    top: side(place.top()),
                    right: side(place.right()),
                    bottom: side(place.bottom()),
                },
            ));
        };
        canvas(note, |_, _, _, _| {}).absolute().size_full()
    }

    fn place(&self) -> impl IntoElement + use<> {
        let buttons = Rc::clone(self.buttons);
        let note = move |place: gpui::Bounds<Pixels>, _: &mut Window, _: &mut App| {
            let side = |length: Pixels| f64::from(f32::from(length));
            buttons.borrow_mut().push(Bounds {
                left: side(place.left()),
                top: side(place.top()),
                right: side(place.right()),
                bottom: side(place.bottom()),
            });
        };
        canvas(note, |_, _, _, _| {}).absolute().size_full()
    }

    fn buttons_measured(cx: &Context<Island>) -> impl IntoElement + use<> {
        let island = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, _, window, cx| {
                if island.upgrade().is_some_and(|view| view.read(cx).aim_changed()) {
                    window.defer(cx, move |window, cx| {
                        drop(island.update(cx, |view, cx| view.resume_aim(window, cx)));
                    });
                }
            },
        )
        .absolute()
        .size_full()
    }

    fn more(&self, theme: &Theme, cx: &mut Context<Island>) -> Option<AnyElement> {
        let count = self.plan.more.len();
        let ring = focus::more(theme);
        (count > 0).then(|| {
            div()
                .id("more")
                .relative()
                .when(lively(cx), |made| made.role(Role::Button).aria_label(hidden_items(count, theme.lang)))
                .tab_index(0).tab_stop(lively(cx))
                .focus_visible(move |style| style.border_color(ring.color).shadow(vec![ring]))
                .cursor_pointer()
                .child(self.place())
                .on_activate(cx.listener(|island, _, window, cx| {
                    cx.stop_propagation();
                    island.list_more(window, cx);
                }))
                .w(unit(CHIP as f32))
                .h(unit(20.0))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(theme.colors.edge)
                .bg(theme.colors.hover)
                .text_size(theme.text_size(Size::Xs))
                .text_color(theme.colors.dim)
                .child(format!("+{count}"))
                .into_any_element()
        })
    }

    pub(crate) fn vertical(&self, theme: &Theme, cx: &mut Context<Island>) -> AnyElement {
        self.record(&self.plan.left, &[], true);
        let rows = self.plan.left.iter().enumerate().map(|(at, index)| {
            let entry = &self.trail[*index];
            let target = self.routes.drawn(entry, Slot::Column(at));
            let icon = entry.icon.clone().map_or_else(
                || div().child(entry.name.chars().take(1).collect::<String>()).into_any_element(),
                |icon| Icon::new(icon).size(Size::M).paint(entry.tone).into_any_element(),
            );
            let made = div().id(entry.key.clone()).relative()
                .when(lively(cx), |made| made.role(Role::Button).aria_label(entry.label(theme.lang)))
                .size(unit(app_shell_core::bar::column::ROW_HEIGHT as f32))
                .flex().flex_none().items_center().justify_center().cursor_pointer()
                .child(icon).child(self.spot(entry.key.clone()))
                .when(entry.page.is_none(), |made| made.child(self.place()));
            focus::Item {
                key: entry.key.clone(),
                button: press::button(made, target, cx),
                vertical: true,
            }
        });
        lettered(theme).w(unit(app_shell_core::place::SIDE_COLUMN_WIDTH as f32))
            .h(px(self.height as f32)).flex().flex_col().gap(unit(6.0))
            .items_center().justify_center()
            .children(rows).children(self.more(theme, cx))
            .child(Self::buttons_measured(cx)).into_any_element()
    }

    pub fn draw(mut self, theme: &Theme, cx: &mut Context<Island>) -> AnyElement {
        let (more, plan) = (self.more(theme, cx), self.plan);
        let row = div()
            .w(px(plan.width as f32))
            .h(px(self.height as f32))
            .px(unit(PADDING as f32))
            .flex()
            .items_center();
        let held = plan.held;
        let middle = self.middle.take();
        if self.has_words_in_the_middle() {
            let made = self.around_the_words(row, more, middle, theme, cx);
            return lettered(theme).child(made).child(Self::buttons_measured(cx)).into_any_element();
        }
        self.record(&plan.left, &plan.center, false);
        let camera = self.notch_space();
        let (on_left, on_right) = if plan.chip_on_left {
            (more, None)
        } else {
            (None, more)
        };
        let name = self.name(theme);
        let has_left = !plan.left.is_empty() || name.is_some() || held == Some(Zone::Left);
        let has_right = !plan.right.is_empty() || !plan.more.is_empty() || held == Some(Zone::Right);
        let mut middle = middle;
        let mut here = |zone: Zone| if held == Some(zone) { middle.take() } else { None };
        let left = self.side(Zone::Left, &plan.left, name, here(Zone::Left), theme, cx).children(on_left);
        let center = self.side(Zone::Center, &plan.center, None, here(Zone::Center), theme, cx);
        let right = self
            .side(Zone::Right, &plan.right, None, here(Zone::Right), theme, cx)
            .children(on_right);
        let has_center = !plan.center.is_empty() || held == Some(Zone::Center);
        let is_beside = self.notch.is_none();
        let (beside, below) = if is_beside {
            (self.line, None)
        } else {
            (None, self.line)
        };
        let row = match (beside, self.notch) {
            (Some(line), _) => row
                .gap(unit(GAP as f32))
                .when(has_left, |made| made.child(left))
                .child(div().flex().flex_none().w(px(plan.line as f32)).child(line))
                .when(has_center, |made| made.child(center))
                .when(has_right, |made| {
                    made.child(right.ml_auto())
                }),
            (None, None) if plan.is_empty() => {
                row.justify_center().when(has_left, |made| made.child(left))
            }
            (None, Some(_)) => {
                let wing = || div().flex_1().min_w_0().flex();
                row.child(wing().justify_end().child(left))
                    .child(div().flex_none().w(px(camera as f32)))
                    .child(wing().child(right))
            }
            (None, None) if has_center => {
                let wing = || div().flex_1().min_w_0().flex();
                row.child(wing().child(left))
                    .child(center)
                    .child(wing().justify_end().child(right))
            }
            (None, None) => row.justify_between().child(left).child(right),
        };
        lettered(theme)
            .child(row)
            .child(Self::buttons_measured(cx))
            .children(below.map(|line| {
                div()
                    .w(px(plan.width as f32))
                    .h(px(NOTCH_DROP_HEIGHT as f32))
                    .px(unit(PADDING as f32))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(line)
            }))
            .into_any_element()
    }
}
