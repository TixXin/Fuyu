use std::{rc::Rc, time::Duration};

use app_kit::{
    Motion, Radius, Size, Theme,
    curve_pad::CurvePad,
    form::{Control, Field, FormEvent, Section, Value},
    look_card::{Beat, LookCard, LookWall, Playing, Reel, Scene},
    unit,
};
use app_shell_core::motion::{
    pace::{BEND_HIGH, BEND_LOW, Bend},
    preset::{Direction, MotionSettings, Preset, Timing, Track},
};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, div};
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
const PAIR: u16 = 2;
const SHUT: (f32, f32) = (0.3, 0.2);
const WIDE_OPEN: (f32, f32) = (0.7, 0.58);
const SHOWN: f64 = 300.0;
const RESTS: f64 = 300.0;
const SWEPT: f64 = 900.0;
const NUMBERED: (u64, u64, u64) = (500, 260, 1200);
pub(super) const SWEEPS: u64 = (RESTS * 2.0 + SWEPT) as u64;
pub(super) const NUMBERS: u64 = NUMBERED.0 + NUMBERED.1 * 2 + NUMBERED.2 * 2;

pub(super) fn is_card(key: &str) -> bool {
    key == OPENS_LIKE || key.ends_with(OPEN_BEND) || key.ends_with(CLOSE_BEND) || key.ends_with(SWEEP) || key.ends_with(NUMBER)
}

pub(super) fn beside_cards(sections: &mut Vec<Section>) {
    for section in sections.iter_mut() {
        section.fields.retain(|field| !is_card(&field.key));
        section.fields.sort_by_key(|field| field.key.ends_with("motion.reduced") || field.key.ends_with("power_mode"));
    }
    if let Some(first) = sections.first_mut() {
        first.title = SharedString::default();
    }
    sections.retain(|section| !section.fields.is_empty());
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

fn preset(id: &str) -> Option<Preset> {
    Preset::deserialize(StrDeserializer::<Error>::new(id)).ok()
}

impl FreshSettings {
    fn motion_field(&self, ends: &str, theme: &Theme) -> Option<(SharedString, Field)> {
        self.topic_sections(theme.lang).into_iter().find_map(|section| {
            let field = section.fields.into_iter().find(|field| field.key.ends_with(ends))?;
            Some((section.title, field))
        })
    }

    pub(super) fn openings(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let (title, field) = self.motion_field(OPENS_LIKE, theme)?;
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
        let wall = LookWall::new(OPENS_LIKE, field.title, COLUMNS).cards(cards);
        Some(headed(title, div().w_full().child(wall), theme))
    }

    pub(super) fn paces(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        if self.at != pages::MOTION {
            return None;
        }
        let pads = [OPEN_BEND, CLOSE_BEND].into_iter().filter_map(|ends| {
            let (_, field) = self.motion_field(ends, theme)?;
            let Control::Text { value, .. } = field.control else { return None };
            let bend = Bend::read(&value)?;
            let (key, picked) = (field.key.clone(), cx.weak_entity());
            let pad = CurvePad::new(SharedString::from(format!("motion-{ends}")), field.title.clone(), bend.0, (BEND_LOW, BEND_HIGH))
                .on_change(move |points, window, cx| {
                    let event = FormEvent::Change { key: key.clone(), value: Value::Text(Bend(points).written().into()) };
                    let _ = picked.update(cx, |this, cx| this.topic_event(&event, window, cx));
                });
            let card = div().w_full().flex().justify_center().py(theme.space(Size::S)).rounded(theme.radius(Radius::Large)).bg(theme.colors.card).child(div().w_full().max_w(unit(PAD)).child(pad));
            Some(div().flex_1().min_w_0().child(headed(field.title, card, theme)))
        }).collect::<Vec<_>>();
        (!pads.is_empty()).then(|| div().w_full().flex().gap(theme.space(Size::L)).children(pads).into_any_element())
    }

    pub(super) fn switching(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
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
        let cards = parts.into_iter().filter_map(|(ends, act, reel, tag)| {
            let (part, field) = self.motion_field(ends, theme)?;
            title = Some(part);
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
        Some(headed(title, div().w_full().child(wall), theme))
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
