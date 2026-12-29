use std::{rc::Rc, time::Duration};

use app_kit::{
    Motion, Radius, Size, Theme, Tone,
    button::Button,
    curve_pad::CurvePad,
    form::{Control, Field, FormEvent, Section, Value},
    look_card::{Beat, LookCard, LookWall, Playing, Reel, Scene},
    select::Select,
    icon::Icon,
    slider::Slider,
    stack::{Align, Stack},
    text::Text,
    unit,
};
use app_shell_core::motion::{
    curve::Curve,
    pace::{BEND_HIGH, BEND_LOW, Bend, fitted},
    preset::{Direction, MotionSettings, Preset, Timing, Track},
};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div};
use serde::{Deserialize, de::value::{Error, StrDeserializer}};

use super::{FreshSettings, body::headed, home::Act, pages, themes::island_colors};
use crate::{
    island::motion::{CLOSE_BEND, OPEN_BEND},
    row::say,
};

const OPENS_LIKE: &str = "island/motion.preset";
const SWEEP: &str = "space_sweep";
const NUMBER: &str = "space_number";
const COLUMNS: u16 = 4;
const PAD: f32 = 220.0;
const TRACED: u16 = 60;
const SIDED: [&str; 6] = ["motion.speed", "motion.close_speed", "motion.open_pace", "motion.close_pace", OPEN_BEND, CLOSE_BEND];
const PAIR: u16 = 2;
const SHUT: (f32, f32) = (0.3, 0.2);
const WIDE_OPEN: (f32, f32) = (0.7, 0.58);
const SHOWN: f64 = 300.0;
const RESTS: f64 = 300.0;
const SWEPT: f64 = 900.0;
const NUMBERED: (u64, u64, u64) = (500, 260, 1200);
pub(super) const SWEEPS: u64 = (RESTS * 2.0 + SWEPT) as u64;
pub(super) const NUMBERS: u64 = NUMBERED.0 + NUMBERED.1 * 2 + NUMBERED.2 * 2;

pub(super) fn is_curve_points(key: &str) -> bool {
    key.ends_with(OPEN_BEND) || key.ends_with(CLOSE_BEND)
}

pub(super) fn is_card(key: &str) -> bool {
    key == OPENS_LIKE || SIDED.iter().any(|ends| key.ends_with(ends)) || key.ends_with(SWEEP) || key.ends_with(NUMBER)
}

pub(super) fn scaled(mut set: MotionSettings, rate: f64) -> MotionSettings {
    set.speed *= rate;
    set.close_speed *= rate;
    set
}

pub(super) fn beside_cards(sections: &mut Vec<Section>, points: bool, theme: &Theme, set: MotionSettings) {
    for section in sections.iter_mut() {
        section.fields.retain_mut(|field| {
            let direction = if field.key.ends_with(OPEN_BEND) { Some(Direction::Open) }
                else if field.key.ends_with(CLOSE_BEND) { Some(Direction::Close) } else { None };
            if points && let Some(direction) = direction {
                let curve = app_shell_ui::opening_timing(&set, &theme.motion, direction).height.curve;
                field.control = Control::Text { value: fitted(curve).written().into(), placeholder: "0.22, 1, 0.36, 1".into() };
                field.help = say(("输入 x1, y1, x2, y2。横坐标 0 到 1，纵坐标 -0.3 到 1.3", "Enter x1, y1, x2, y2. X ranges from 0 to 1, Y from -0.3 to 1.3."), theme.lang);
                return true;
            }
            !is_card(&field.key)
        });
        section.fields.sort_by_key(|field| field.key.ends_with("motion.reduced") || field.key.ends_with("power_mode"));
    }
    if let Some(first) = sections.first_mut() {
        first.title = SharedString::default();
    }
    sections.retain(|section| !section.fields.is_empty());
}

pub(super) fn valid_points(key: &str, value: &Value) -> bool {
    if !key.ends_with(OPEN_BEND) && !key.ends_with(CLOSE_BEND) {
        return true;
    }
    let Value::Text(text) = value else { return false };
    let text = text.split_once(' ').and_then(|(first, rest)| {
        app_shell_core::motion::pace::Pace::ALL.iter().any(|pace| pace.id() == first).then_some(rest)
    }).unwrap_or(text.as_ref());
    let values: Vec<_> = text.split([',', ' ']).filter(|s| !s.is_empty()).collect();
    values.len() == 4 && values.iter().enumerate().all(|(index, part)| {
        let range = if index % 2 == 0 { 0.0..=1.0 } else { BEND_LOW..=BEND_HIGH };
        part.parse::<f64>().is_ok_and(|value| range.contains(&value))
    })
}

fn millis(ms: f64) -> Duration {
    Duration::from_secs_f64(ms.max(0.0) / 1000.0)
}

fn part(track: Track, at: f64) -> f32 {
    let gone = at - track.delay;
    if gone < 0.0 {
        0.0
    } else if track.ms <= 0.0 {
        1.0
    } else {
        track.curve.at(gone / track.ms) as f32
    }
}

fn whole(timing: &Timing) -> f64 {
    (timing.width.ms + timing.width.delay).max(timing.height.ms + timing.height.delay)
}

fn island(wide: f32, high: f32) -> Beat {
    Beat::from(Scene { wide: SHUT.0 + (WIDE_OPEN.0 - SHUT.0) * wide, high: SHUT.1 + (WIDE_OPEN.1 - SHUT.1) * high, pointer: None })
}

fn timings(set: MotionSettings, motion: Motion) -> (Timing, Timing) {
    let timing = |direction| app_shell_ui::opening_timing(&set, &motion, direction);
    (timing(Direction::Open), timing(Direction::Close))
}

pub(super) fn timetable(set: MotionSettings, motion: Motion) -> (u64, u64, u64) {
    let (open, close) = timings(set, motion);
    (SHOWN as u64, (whole(&close) + RESTS).ceil() as u64, whole(&open).ceil() as u64 + RESTS as u64)
}

fn opening(set: MotionSettings, motion: Motion, since: Option<Duration>) -> Reel {
    let (open, close) = timings(set, motion);
    let (shown, shut, opens) = timetable(set, motion);
    let (shown, shutting) = (shown as f64, (shown + shut) as f64);
    let frame = move |at: Duration| {
        let at = at.as_secs_f64() * 1000.0;
        if at < shown {
            island(1.0, 1.0)
        } else if at < shutting {
            island(1.0 - part(close.width, at - shown), 1.0 - part(close.height, at - shown))
        } else {
            island(part(open.width, at - shutting), part(open.height, at - shutting))
        }
    };
    Reel { lasts: millis(shutting + opens as f64), since, frame: Rc::new(frame) }
}

fn sweeping(since: Option<Duration>) -> Reel {
    let frame = |at: Duration| {
        let along = (at.as_secs_f64() * 1000.0 - RESTS) / SWEPT;
        Beat {
            glint: (0.0..1.0).contains(&along).then_some(along as f32),
            ..Beat::from(Scene { wide: 0.3, high: 0.2, pointer: None })
        }
    };
    Reel { lasts: Duration::from_millis(SWEEPS), since, frame: Rc::new(frame) }
}

fn numbering(since: Option<Duration>) -> Reel {
    let (before, grows, stays) = (NUMBERED.0 as f64, NUMBERED.1 as f64, NUMBERED.2 as f64);
    let lasts = NUMBERS as f64;
    let frame = move |at: Duration| {
        let at = at.as_secs_f64() * 1000.0;
        let out = ((at - before) / grows).clamp(0.0, 1.0) - ((at - before - grows - stays) / grows).clamp(0.0, 1.0);
        let out = if at >= lasts { 1.0 } else { out as f32 };
        Beat { tag: out, ..Beat::from(Scene { wide: 0.34, high: 0.2 + 0.2 * out, pointer: None }) }
    };
    Reel { lasts: millis(lasts), since, frame: Rc::new(frame) }
}

fn labelled(name: SharedString, control: impl IntoElement, theme: &Theme) -> AnyElement {
    div().w_full().flex().items_center().gap(theme.space(Size::M))
        .child(div().flex_none().child(Text::plain(name.clone(), name)))
        .child(div().flex_1().min_w_0().flex().justify_end().child(control))
        .into_any_element()
}

fn preset(id: &str) -> Option<Preset> {
    Preset::deserialize(StrDeserializer::<Error>::new(id)).ok()
}

impl FreshSettings {
    fn motion_field(fields: &[Section], ends: &str) -> Option<(SharedString, Field)> {
        fields.iter().find_map(|section| {
            let field = section.fields.iter().find(|field| field.key.ends_with(ends))?;
            Some((section.title.clone(), field.clone()))
        })
    }

    pub(super) fn openings(&self, fields: &[Section], narrow: bool, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let (title, field) = Self::motion_field(fields, OPENS_LIKE)?;
        let (Control::Choice { options, value, .. } | Control::Select { options, value, .. }) = field.control else { return None };
        let colors = island_colors(&self.known.look.shown, theme);
        let cards = options.into_iter().filter_map(|option| {
            let preset = preset(&option.id)?;
            let act = Act::Move(preset);
            let (shown, picked) = (cx.weak_entity(), cx.weak_entity());
            let id = option.id.clone();
            let playing = self.stage.playing(act);
            let reel = opening(MotionSettings { preset, ..self.known.island.motion }, theme.motion, playing.map(|playing| playing.since));
            Some(LookCard::new(SharedString::from(format!("motion-{id}")), option.label, colors)
                .reel(reel, self.stage.wall_picture())
                .playing(playing)
                .picked(option.id == value)
                .on_hover(move |over, window, cx| {
                    let _ = shown.update(cx, |this, cx| this.act(act, over, window, cx));
                })
                .on_press(move |window, cx| {
                    let event = FormEvent::Change { key: OPENS_LIKE.into(), value: Value::Text(id.clone()) };
                    let _ = picked.update(cx, |this, cx| this.topic_event(&event, window, cx));
                }))
        }).collect::<Vec<_>>();
        let wall = LookWall::new(OPENS_LIKE, field.title, if narrow { 2 } else { COLUMNS }).cards(cards);
        Some(headed(title, self.highlight_card(OPENS_LIKE, wall, theme), theme))
    }

    pub(super) fn sides(&self, fields: &[Section], narrow: bool, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        if self.at != pages::MOTION {
            return None;
        }
        let sides = [
            (("展开", "Opening"), Direction::Open, "motion.speed", "motion.open_pace", OPEN_BEND),
            (("收起", "Closing"), Direction::Close, "motion.close_speed", "motion.close_pace", CLOSE_BEND),
        ];
        let columns = sides.into_iter().filter_map(|(title, direction, speed, pace, bend)| {
            let card = div().w_full().flex().flex_col().gap(theme.space(Size::M)).p(theme.space(Size::L))
                .rounded(theme.radius(Radius::Large)).bg(theme.colors.card)
                .child(self.speed_row(fields, speed, theme, cx)?)
                .child(self.pace_row(fields, pace, theme, cx)?)
                .child(self.curve_row(fields, bend, direction, theme, cx)?);
            let pane = if narrow { div().w_full() } else { div().flex_1().min_w_0() };
            Some(pane.id(bend).child(headed(say(title, theme.lang), card, theme)))
        }).collect::<Vec<_>>();
        let row = div().w_full().flex().items_start().gap(theme.space(Size::L));
        let row = if narrow { row.flex_col() } else { row };
        (!columns.is_empty()).then(|| div().w_full().flex().flex_col().gap(theme.space(Size::M))
            .child(self.motion_controls(theme, cx)).child(row.children(columns)).into_any_element())
    }

    fn motion_controls(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let rate = self.stage.rate;
        let blocked = self.quiet_preview(cx) || !self.stage.can_play(cx);
        let buttons = [
            ("sample-open", ("展开一次", "Open once"), Some(Direction::Open)),
            ("sample-close", ("收起一次", "Close once"), Some(Direction::Close)),
            ("sample-loop", ("循环", "Loop"), None),
        ].map(|(id, name, direction)| {
            let this = cx.weak_entity();
            Button::new(id, say(name, lang)).size(Size::S).disabled(blocked).on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.act_again(Act::Sample(direction, rate), window, cx));
            })
        });
        let (stop, speed, sync) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        let speeds = [("1", "1×"), ("0.5", "0.5×"), ("0.25", "0.25×")].map(|(id, title)| app_kit::Opt::new(id, title));
        let speed = Select::new("sample-rate", say(("预览速度", "Playback rate"), lang), speeds)
            .value(rate.to_string()).disabled(blocked).on_pick(move |id, window, cx| {
                let _ = speed.update(cx, |this, cx| {
                    this.stop_sample(window, cx);
                    this.stage.rate = id.parse().unwrap_or(1.0);
                    cx.notify();
                });
            });
        let stop = Button::new("sample-stop", say(("停止", "Stop"), lang)).size(Size::S)
            .on_press(move |window, cx| {
                let _ = stop.update(cx, |this, cx| {
                    this.stop_replay();
                    this.end_act(window, cx);
                    this.turn_stage(window, cx);
                });
            });
        let copy = Button::new("copy-opening", say(("复制展开参数到收起", "Copy opening to closing"), lang)).size(Size::S)
            .on_press(move |window, cx| {
                let _ = sync.update(cx, |this, cx| {
                    this.stop_sample(window, cx);
                    this.stop_replay();
                    let from = this.known.island.clone();
                    let mut next = from.clone();
                    next.motion.close_speed = from.motion.speed;
                    next.motion.close_pace = from.motion.open_pace;
                    next.motion.close_bend = from.motion.open_bend;
                    this.commit_preview(from, next, crate::Word::TabMotion, window, cx);
                });
            });
        let controls = div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::S))
            .children(buttons).child(stop).child(div().w(unit(90.0)).child(speed)).child(copy);
        let hint = if blocked {
            Some(("减少动画、省电或无法显示横向岛时，暂停播放", "Playback pauses with reduced motion, power saving or no horizontal island."))
        } else if self.curves_open {
            Some(("细线是默认曲线。下方可输入精确坐标", "The thin line shows the default curve. Enter exact points below."))
        } else { None };
        div().w_full().flex().flex_col().gap(theme.space(Size::S)).child(controls)
            .children(hint.map(|words| Text::plain("curve-guide", say(words, lang)).paint(Tone::Dim).size(Size::S).lines(2))).into_any_element()
    }

    fn speed_row(&self, fields: &[Section], ends: &str, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let (_, field) = Self::motion_field(fields, ends)?;
        let Control::Slider { value, limits, unit: told, .. } = field.control else { return None };
        let (key, picked) = (field.key.clone(), cx.weak_entity());
        let slider = Slider::new(SharedString::from(format!("motion-{ends}")), field.title, limits.min, limits.max, value)
            .step(limits.step)
            .unit(told)
            .reading(true)
            .wheel(false)
            .on_change(move |value, window, cx| {
                let event = FormEvent::Change { key: key.clone(), value: Value::Number(value) };
                let _ = picked.update(cx, |this, cx| this.topic_event(&event, window, cx));
            });
        Some(self.highlight_card(&field.key, labelled(say(("速度", "Speed"), theme.lang), slider, theme), theme))
    }

    fn pace_row(&self, fields: &[Section], ends: &str, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let (_, field) = Self::motion_field(fields, ends)?;
        let Control::Select { options, value, .. } = field.control else { return None };
        let (key, picked) = (field.key.clone(), cx.weak_entity());
        let select = Select::new(SharedString::from(format!("motion-{ends}")), field.title, options)
            .value(value)
            .on_pick(move |id, window, cx| {
                let event = FormEvent::Change { key: key.clone(), value: Value::Text(id) };
                let _ = picked.update(cx, |this, cx| this.topic_event(&event, window, cx));
            });
        Some(self.highlight_card(&field.key, labelled(say(("曲线", "Curve"), theme.lang), select, theme), theme))
    }

    fn curve_row(&self, fields: &[Section], ends: &str, direction: Direction, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let (_, field) = Self::motion_field(fields, ends)?;
        if !self.curves_open {
            return Some(self.curves_fold(ends, theme, cx));
        }
        let curve = app_shell_ui::opening_timing(&self.known.island.motion, &theme.motion, direction).height.curve;
        let trace = if matches!(curve, Curve::Bezier(..)) {
            Vec::new()
        } else {
            (0..=TRACED).map(|step| curve.at(f64::from(step) / f64::from(TRACED))).collect()
        };
        let [x1, y1, x2, y2] = fitted(curve).0;
        let (key, picked) = (field.key.clone(), cx.weak_entity());
        let pad = CurvePad::new(SharedString::from(format!("motion-{ends}")), field.title, [x1, y1, x2, y2], (BEND_LOW, BEND_HIGH))
            .reference({
                let original = app_shell_ui::opening_timing(&MotionSettings::default(), &theme.motion, direction).height.curve;
                (0..=TRACED).map(|step| original.at(f64::from(step) / f64::from(TRACED))).collect()
            })
            .trace(trace)
            .on_change(move |points, window, cx| {
                let event = FormEvent::Change { key: key.clone(), value: Value::Text(Bend(points).written().into()) };
                let _ = picked.update(cx, |this, cx| this.topic_event(&event, window, cx));
            });
        let restore = cx.weak_entity();
        let restore_key = field.key.clone();
        let reset = Button::new(SharedString::from(format!("reset-{ends}")), say(("恢复默认曲线", "Reset curve"), theme.lang))
            .size(Size::S).on_press(move |window, cx| {
                let event = FormEvent::Change { key: restore_key.clone(), value: Value::Text(format!("preset {}", Bend::default().written()).into()) };
                let _ = restore.update(cx, |this, cx| this.topic_event(&event, window, cx));
            });
        let numbers = SharedString::from(format!("({x1:.2}, {y1:.2})  ({x2:.2}, {y2:.2})"));
        let shown = self.curves_open.then(|| div().w_full().flex().flex_col().items_center().gap(theme.space(Size::Xs))
            .child(div().w_full().max_w(unit(PAD)).child(pad))
            .child(Text::plain(SharedString::from(format!("motion-{ends}-points")), numbers).size(Size::S).paint(Tone::Dim)).child(reset));
        Some(self.highlight_card(&field.key, div().w_full().flex().flex_col().gap(theme.space(Size::S))
            .child(self.curves_fold(ends, theme, cx))
            .children(shown), theme))
    }

    fn curves_fold(&self, ends: &str, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let open = self.curves_open;
        let title = say(("曲线控制点", "Curve points"), theme.lang);
        let told = if open { ("收起曲线控制点", "Hide curve points") } else { ("展开曲线控制点", "Show curve points") };
        let folding = cx.weak_entity();
        let line = Stack::new(SharedString::from(format!("motion-{ends}-fold")))
            .across()
            .align(Align::Between)
            .padded(Size::S)
            .name(say(told, theme.lang))
            .on_press(move |window, cx| {
                let _ = folding.update(cx, |this, cx| {
                    this.curves_open = !this.curves_open;
                    this.fill(window, cx);
                    cx.notify();
                });
            })
            .child(Text::plain(SharedString::from(format!("motion-{ends}-fold-title")), title))
            .child(Icon::new(if open { "chevron-up" } else { "chevron-down" }).size(Size::S).paint(Tone::Dim));
        div().mx(-theme.space(Size::S)).mb(-theme.space(Size::S)).child(line).into_any_element()
    }

    pub(super) fn switching(&self, fields: &[Section], theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        if self.at != pages::MOTION {
            return None;
        }
        let colors = island_colors(&self.known.look.shown, theme);
        let number = say(("桌面 2", "Desktop 2"), theme.lang);
        let mut title = None;
        let since = |act| self.stage.playing(act).map(|playing: Playing| playing.since);
        let sweep = sweeping(since(Act::Sweep));
        let numbered = numbering(since(Act::Number));
        let parts = [(SWEEP, Act::Sweep, sweep, SharedString::default()), (NUMBER, Act::Number, numbered, number)];
        let mut matched = None;
        let cards = parts.into_iter().filter_map(|(ends, act, reel, tag)| {
            let (part, field) = Self::motion_field(fields, ends)?;
            title = Some(part);
            if self.is_card_pointed(&field.key) {
                matched = Some(field.key.clone());
            }
            let Control::Toggle(is_on) = field.control else { return None };
            let (key, shown, picked) = (field.key.clone(), cx.weak_entity(), cx.weak_entity());
            Some(LookCard::new(SharedString::from(format!("motion-{ends}")), field.title, colors)
                .reel(reel, self.stage.wall_picture())
                .tag(tag)
                .playing(self.stage.playing(act))
                .note(field.help)
                .switch()
                .picked(is_on)
                .on_hover(move |over, window, cx| {
                    let _ = shown.update(cx, |this, cx| this.act(act, over, window, cx));
                })
                .on_press(move |window, cx| {
                    let event = FormEvent::Change { key: key.clone(), value: Value::Flag(!is_on) };
                    let _ = picked.update(cx, |this, cx| this.topic_event(&event, window, cx));
                }))
        }).collect::<Vec<_>>();
        let title = title?;
        let wall = LookWall::new("motion-desktops", title.clone(), PAIR).switches().cards(cards);
        let wall = match matched {
            Some(key) => self.highlight_card(&key, wall, theme),
            None => wall.into_any_element(),
        };
        Some(headed(title, wall, theme))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_of_opening_has_a_moving_picture_that_ends_open() {
        let part = &crate::island::MOTION[0];
        let now = app_shell_core::settings::IslandSettings::default();
        let field = part.fields(&now, &crate::Facts::default(), app_kit::Lang::Zh).into_iter().find(|field| field.key == OPENS_LIKE).unwrap();
        let (Control::Choice { options, .. } | Control::Select { options, .. }) = field.control else { panic!("{OPENS_LIKE}") };
        assert_eq!(options.iter().filter_map(|option| preset(&option.id)).collect::<Vec<_>>(), Preset::ALL);
        for preset in Preset::ALL {
            let reel = opening(MotionSettings { preset, ..MotionSettings::default() }, Motion::STANDARD, None);
            assert_eq!((reel.frame)(reel.lasts), island(1.0, 1.0), "{preset:?}");
        }
    }
}
