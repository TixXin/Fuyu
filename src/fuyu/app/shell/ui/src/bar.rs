use std::rc::Rc;

use app_kit::{
    Amount, Lang, Radius, Size, Theme, Tone,
    badge::{Badge, BadgeKind},
    icon::Icon,
    progress::{Progress, ProgressStyle},
    time_text::TimeText,
    timed_text::{Sung, SungText},
    unit,
};
use app_shell_core::{
    bar::{
        items::{Offered, Zone},
        lanes::Side,
        line::{LineSize, plan_around, plan_beside},
        plan::{Measured, Plan, PlanRules, plan},
        room::{BarRoom, WidthMode},
    },
    open::linger::Bounds,
    place::{NOTCH_DROP_HEIGHT, Notch},
    settings::IslandSettings,
};
use gpui::{
    AnyElement, App, AvailableSpace, BoxShadow, Context, FontWeight, Hsla, InteractiveElement,
    IntoElement, ParentElement, Pixels, Role, SharedString, StatefulInteractiveElement, Styled,
    Window, canvas, div, point, prelude::FluentBuilder, px, size,
};

use crate::{
    host::TrailEntry,
    island::{Buttons, Island},
    letters::lettered,
    words::{hidden_items, named},
};

pub const PADDING: f64 = 14.0;
pub const GAP: f64 = 10.0;
pub const CHIP: f64 = 30.0;
const ITEM_HEIGHT: f32 = 26.0;

fn outlined(color: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color,
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(0.0),
        spread_radius: px(1.0),
        inset: false,
    }]
}

fn entry_text(entry: &TrailEntry) -> SharedString {
    if !entry.text.is_empty() {
        entry.text.clone()
    } else {
        entry.sung.as_ref().map(Sung::text).unwrap_or_default()
    }
}

fn item_contents(entry: &TrailEntry, theme: &Theme, live: bool) -> gpui::Div {
    let id = |part: &'static str| SharedString::from(format!("{}-{part}", entry.key));
    let tone = entry.tone;
    let text = entry_text(entry);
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
            Progress::new(id("progress"), entry.name.clone(), amount)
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
    item_contents(entry, theme, true)
}

impl TrailEntry {
    pub(crate) fn label(&self, lang: Lang) -> SharedString {
        if self.text.is_empty() || self.text == self.name {
            self.name.clone()
        } else {
            named(&self.name, &self.text, lang)
        }
    }
}

pub struct Plans {
    pub with_line: Plan,
    pub bare_width: f64,
}

pub fn measured_plan(
    trail: &[TrailEntry],
    settings: &IslandSettings,
    (screen_width, notch): (f64, Option<Notch>),
    line: Option<LineSize>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Plans {
    let items: Vec<Measured> = trail
        .iter()
        .map(|entry| {
            let zone = match entry.side {
                _ if entry.center => Zone::Center,
                Side::Left => Zone::Left,
                Side::Right => Zone::Right,
            };
            let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
            let drawn = item_contents(entry, theme, false)
                .into_any_element()
                .layout_as_root(room, window, cx);
            Measured {
                offered: Offered::new(&entry.key, zone, entry.rank),
                width: f64::from(f32::from(drawn.width)),
            }
        })
        .collect();
    let room = BarRoom {
        width_extra: settings.bar_width_extra,
        screen_width,
        ..BarRoom::default()
    };
    let cap = room.cap(settings.bar_mode);
    let fixed = match settings.bar_mode {
        WidthMode::Auto => None,
        WidthMode::Fixed => Some(settings.bar_fixed_width.min(cap)),
        WidthMode::Strip => Some((cap * settings.bar_strip_percent / 100.0).round()),
    };
    let rules = PlanRules {
        padding: PADDING,
        gap: GAP,
        chip: CHIP,
        cap,
        fixed,
        width_extra: settings.bar_width_extra,
        shows_more: settings.shows_more,
    };
    let saved = &settings.bar_items;
    let made = |line: Option<LineSize>| match (notch, line) {
        (Some(notch), line) => {
            let sides = (notch.width, room.max_wing_width(notch.width));
            plan_around(&items, saved, rules, sides, line)
        }
        (None, Some(line)) => plan_beside(&items, saved, rules, line),
        (None, None) => plan(&items, saved, rules),
    };
    let bare = made(None);
    Plans {
        bare_width: bare.width,
        with_line: line.map_or(bare, |line| made(Some(line))),
    }
}

pub struct Bar<'a> {
    pub trail: &'a [TrailEntry],
    pub plan: &'a Plan,
    pub height: f64,
    pub notch: Option<Notch>,
    pub line: Option<AnyElement>,
    pub buttons: &'a Buttons,
}

impl Bar<'_> {
    fn side(&self, zone: &[usize], theme: &Theme, cx: &mut Context<Island>) -> gpui::Div {
        let item = |index: &usize| {
            let entry = &self.trail[*index];
            let key = entry.key.clone();
            let ring = theme.colors.focus;
            contents(entry, theme)
                .id(entry.key.clone())
                .role(Role::Button)
                .aria_label(entry.label(theme.lang))
                .tab_index(0)
                .rounded(theme.radius(Radius::Small))
                .focus_visible(move |style| style.shadow(outlined(ring)))
                .cursor_pointer()
                .when(entry.page.is_none(), |made| made.child(self.place()))
                .on_click(cx.listener(move |island, _, window, cx| {
                    cx.stop_propagation();
                    island.trail_pressed(&key, window, cx);
                }))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(GAP as f32))
            .children(zone.iter().map(item))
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

    fn more(&self, theme: &Theme, cx: &mut Context<Island>) -> Option<AnyElement> {
        let count = self.plan.more.len();
        let ring = theme.colors.focus;
        (count > 0).then(|| {
            div()
                .id("more")
                .relative()
                .role(Role::Button)
                .aria_label(hidden_items(count, theme.lang))
                .tab_index(0)
                .focus_visible(move |style| style.shadow(outlined(ring)))
                .cursor_pointer()
                .child(self.place())
                .on_click(cx.listener(|island, _, window, cx| {
                    cx.stop_propagation();
                    island.list_more(window, cx);
                }))
                .w(px(CHIP as f32))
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

    pub fn draw(self, theme: &Theme, cx: &mut Context<Island>) -> AnyElement {
        self.buttons.borrow_mut().clear();
        let (more, plan) = (self.more(theme, cx), self.plan);
        let (on_left, on_right) = if plan.chip_on_left {
            (more, None)
        } else {
            (None, more)
        };
        let left = self.side(&plan.left, theme, cx).children(on_left);
        let center = self.side(&plan.center, theme, cx);
        let right = self.side(&plan.right, theme, cx).children(on_right);
        let has_center = !plan.center.is_empty();
        let row = div()
            .w(px(plan.width as f32))
            .h(px(self.height as f32))
            .px(px(PADDING as f32))
            .flex()
            .items_center();
        let is_beside = self.notch.is_none();
        let (beside, below) = if is_beside {
            (self.line, None)
        } else {
            (None, self.line)
        };
        let row = match (beside, self.notch) {
            (Some(line), _) => row
                .gap(px(GAP as f32))
                .when(!plan.left.is_empty(), |made| made.child(left))
                .child(div().flex().flex_none().w(px(plan.line as f32)).child(line))
                .when(has_center, |made| made.child(center))
                .when(!plan.right.is_empty() || !plan.more.is_empty(), |made| {
                    made.child(right.ml_auto())
                }),
            (None, None) if plan.is_empty() => row
                .justify_center()
                .child(Badge::new(BadgeKind::Dot).paint(Tone::Dim)),
            (None, Some(notch)) => {
                let wing = || div().flex_1().min_w_0().flex();
                let camera = notch.width + 2.0 * GAP;
                row.child(wing().justify_end().child(left))
                    .child(div().flex_none().w(px(camera as f32)))
                    .child(wing().child(right))
            }
            (None, None) => row
                .justify_between()
                .child(left)
                .when(has_center, |made| made.child(center))
                .child(right),
        };
        lettered(theme)
            .child(row)
            .children(below.map(|line| {
                div()
                    .w(px(plan.width as f32))
                    .h(px(NOTCH_DROP_HEIGHT as f32))
                    .px(px(PADDING as f32))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(line)
            }))
            .into_any_element()
    }
}
