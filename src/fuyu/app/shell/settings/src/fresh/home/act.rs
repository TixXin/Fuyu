use std::time::Duration;

use app_kit::{Lang, Motion, look_card::Playing, pointer::Pointer};
use app_shell_core::{motion::preset::{Direction, MotionSettings, Preset}, open::{collapse::{CollapseMode, Trigger}, scenes::When}, place::TuckStyle, settings::{IslandSettings, TuckSettings}};
use gpui::{Context, Task, Window};

use super::super::{FreshSettings, demo::{self, Shown}, motion, pages, try_update::TryUpdate};
use crate::row::{Say, say};

const AWAY: (f32, f32) = (0.8, 0.66);
const ON_BAR: (f32, f32) = (0.5, 0.05);
const ON_CARD: (f32, f32) = (0.5, 0.21);
const ON_PANEL: (f32, f32) = (0.5, 0.36);
const BESIDE: (f32, f32) = (0.9, 0.62);
const CLOSE_AT: (f32, f32) = (28.0, 22.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::fresh) enum Act {
    Open(Trigger),
    Close(CollapseMode),
    Tuck(When),
    Edge(TuckStyle),
    Turn,
    Burst,
    Poke(Poke, Does),
    Show(Shown),
    Move(Preset),
    Sample(Option<Direction>, f64),
    Sweep,
    Number,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::fresh) enum Poke {
    Double,
    Middle,
    Wheel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::fresh) enum Does {
    Unset,
    Toggle,
    Says(Say),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Fold,
    Open,
    Peek,
    Hide,
    Show,
    Point((f32, f32)),
    PointAtClose,
    Press,
    Unpoint,
    Turn,
    Put(Shown),
    Say(Say),
    Wait(u64),
}

use Step::{Fold, Hide, Open, Peek, Point, PointAtClose, Press, Put, Show, Turn, Unpoint, Wait};

fn clock(cx: &gpui::App) -> Duration {
    app_kit::monotonic(cx)
}

const fn keeps_time(act: Act) -> bool {
    matches!(act, Act::Move(_) | Act::Sweep | Act::Number)
}

fn after_arriving(delay_ms: f64) -> Step {
    Wait(Motion::STANDARD.travel.as_millis() as u64 + delay_ms.max(0.0).round() as u64)
}

fn script(act: Act, set: &IslandSettings) -> Vec<Step> {
    let told = |zh, en| Step::Say((zh, en));
    let from_outside = |words, rest: &[Step]| [&[Fold, Show, Point(AWAY), Wait(500), words], rest].concat();
    let from_inside = |words, rest: &[Step]| [&[Open, Show, Point(ON_PANEL), Wait(700), words], rest].concat();
    match act {
        Act::Open(Trigger::Hover) => from_outside(told("停上去，直接打开", "Point at it and it opens"), &[Point(ON_BAR), after_arriving(set.open_delay_ms), Open]),
        Act::Open(Trigger::Preview) if set.peek_auto_expand_ms > 0.0 => from_outside(
            told("停上去先出浮笺，再停一会儿就打开", "Point for a glance, stay to open it"),
            &[Point(ON_BAR), after_arriving(set.open_delay_ms), Peek, Wait(1200), Point(ON_CARD), after_arriving(set.peek_auto_expand_ms), Open],
        ),
        Act::Open(Trigger::Preview) => from_outside(
            told("停上去先出浮笺，点它再打开", "Point for a glance, click it to open"),
            &[Point(ON_BAR), after_arriving(set.open_delay_ms), Peek, Wait(1200), Point(ON_CARD), Wait(480), Press, Wait(350), Open],
        ),
        Act::Open(Trigger::Click) => from_outside(told("停着不动，点一下才打开", "Pointing does nothing. Click to open"), &[Point(ON_BAR), Wait(1100), Press, Wait(350), Open]),
        Act::Close(CollapseMode::Leave) => from_inside(told("鼠标移开，就收起", "Move away and it closes"), &[Point(BESIDE), after_arriving(set.close_delay_ms), Fold]),
        Act::Close(CollapseMode::Outside) => from_inside(told("移开还开着，点一下别处才收", "It stays until you click elsewhere"), &[Point(BESIDE), Wait(1200), Press, Wait(350), Fold]),
        Act::Close(CollapseMode::Manual) => from_inside(
            told("一直开着，按收起按钮才收", "It stays until you press the close button"),
            &[Point(BESIDE), Wait(1100), PointAtClose, Wait(560), Press, Wait(350), Fold],
        ),
        Act::Tuck(When::Never) => from_outside(told("岛一直在", "The island is always there"), &[]),
        Act::Tuck(when) => from_outside(
            if when == When::Idle { told("一会儿没有动静，就藏进顶边", "After a quiet while it tucks into the edge") } else { told("比如有程序全屏时，藏进顶边", "It tucks away, for example in full screen") },
            &[Wait(900), Hide, Wait(1300), told("鼠标推到顶边，它就回来", "Push the pointer to the edge to bring it back"), Point((0.5, 0.01)), Wait(560), Show],
        ),
        Act::Edge(_) => from_outside(told("藏起来就是这样", "This is how it looks when tucked"), &[Hide]),
        Act::Burst => vec![Fold, Show, Unpoint, told("连续收到三条提醒", "Three reminders in a row"),
            Put(Shown::Notice), Wait(1200), Put(Shown::Alarm), Wait(1200), Put(Shown::Ask)],
        Act::Turn => from_inside(told("点两侧箭头，或左右滑，换一页", "Use the side arrows or swipe to change pages"), &[Point((0.68, 0.36)), Wait(500), Press, Wait(200), Turn, Wait(1200), Press, Wait(200), Turn]),
        Act::Poke(poke, does) => {
            let words = match poke {
                Poke::Double => told("双击收起的岛", "Double-click the closed island"),
                Poke::Middle => told("中键点收起的岛", "Middle-click the closed island"),
                Poke::Wheel => told("在收起的岛上滚滚轮", "Scroll on the closed island"),
            };
            let mut steps = from_outside(words, &[Point(ON_BAR), Wait(600), Press]);
            if poke == Poke::Double {
                steps.extend([Wait(160), Press]);
            }
            steps.push(Wait(500));
            steps.extend(match does {
                Does::Unset => vec![told("还没设动作，在「行为」里选一个", "No action yet. Choose one under Behavior")],
                Does::Toggle => vec![Open],
                Does::Says(effect) => vec![Step::Say(effect)],
            });
            steps
        }
        Act::Show(shown) => vec![Fold, Show, Unpoint, Put(shown), Step::Say(shown.words())],
        Act::Move(_) | Act::Sample(..) => Vec::new(),
        Act::Sweep => vec![Wait(motion::SWEEPS)],
        Act::Number => vec![Wait(motion::NUMBERS)],
    }
}

fn outcome(act: Act, set: &IslandSettings) -> Vec<Step> {
    let mut steps: Vec<_> = script(act, set).into_iter().filter(|step| !matches!(step, Wait(_) | Point(_) | PointAtClose | Press)).collect();
    if act == Act::Open(Trigger::Preview) {
        steps.retain(|step| *step != Open);
    }
    if act == Act::Turn {
        let mut turned = false;
        steps.retain(|step| {
            if *step == Turn {
                let keep = !turned;
                turned = true;
                keep
            } else {
                true
            }
        });
    }
    if let Act::Tuck(When::Scenes | When::Idle) = act {
        let last = steps.iter().position(|step| *step == Hide).unwrap_or(0);
        steps.truncate(last + 1);
    }
    steps
}

pub(in crate::fresh) struct Acting {
    act: Act,
    pointer: Option<(f32, f32)>,
    presses: usize,
    words: Option<Say>,
    is_hidden: bool,
    is_tour: bool,
    paused: bool,
    pinned: bool,
    since: Duration,
    lasts: Duration,
    _playing: Task<()>,
}

impl Acting {
    pub(in crate::fresh) fn touring(&self) -> Option<Act> {
        self.is_tour.then_some(self.act)
    }

    pub(in crate::fresh) fn playing(&self, act: Act) -> Option<Playing> {
        (!self.paused && !self.lasts.is_zero() && self.act == act).then_some(Playing { since: self.since, lasts: self.lasts })
    }

    pub(super) fn caption(&self, lang: Lang) -> Option<gpui::SharedString> {
        self.words.map(|words| say(words, lang))
    }

    pub(super) fn drawn(&self, lang: Lang, told: bool) -> Pointer {
        let words = self.words.filter(|_| told).map(|words| say(words, lang)).unwrap_or_default();
        Pointer::new("act-pointer", self.pointer, self.presses).says(words)
    }

    pub(super) fn tucks(&self, saved: &TuckSettings) -> Option<(TuckSettings, bool)> {
        match self.act {
            Act::Tuck(_) => Some((*saved, !self.is_hidden)),
            Act::Edge(style) if style == saved.style => Some((*saved, !self.is_hidden)),
            Act::Edge(style) => Some((TuckSettings { style, lip_height: 0.0, ..*saved }, !self.is_hidden)),
            Act::Open(_) | Act::Close(_) | Act::Turn | Act::Burst | Act::Poke(..) | Act::Show(_) | Act::Move(_) | Act::Sample(..) | Act::Sweep | Act::Number => None,
        }
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn act(&mut self, act: Act, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.stage.acting.as_ref().is_some_and(|acting| acting.paused || acting.pinned) {
            return;
        }
        let Some((before, is_tour)) = self.stage.acting.as_ref().map(|acting| (acting.act, acting.is_tour)) else {
            if over {
                self.start_act(act, window, cx);
            }
            return;
        };
        if over && (before != act || is_tour) {
            self.start_act(act, window, cx);
        } else if !over && !is_tour && before == act {
            self.end_act(window, cx);
            self.tour(window, cx);
        }
    }

    pub(in crate::fresh) fn end_act(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(_) = self.stage.acting.take() else { return };
        self.show_peek(false, window, cx);
        self.show_shown(None, window, cx);
        self.try_motion(None, cx);
        self.turn_stage(window, cx);
        cx.notify();
    }

    pub(in crate::fresh) fn act_again(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.start_act(act, window, cx);
        if let Some(acting) = &mut self.stage.acting {
            acting.pinned = true;
        }
    }

    pub(in crate::fresh) fn replay_in_tour(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let mut acts = self.touring_acts();
        if let Some(i) = acts.iter().position(|a| *a == act) {
            acts.rotate_left(i);
        } else {
            acts.insert(0, act);
        }
        self.play_all(acts, true, window, cx);
    }

    pub(in crate::fresh) fn playing_now(&self) -> Option<(Act, bool)> {
        self.stage.acting.as_ref().map(|a| (a.act, a.paused))
    }

    pub(in crate::fresh) fn pause_demo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(acting) = &mut self.stage.acting else { return };
        if acting.paused {
            let act = acting.act;
            if acting.is_tour {
                let mut acts = self.touring_acts();
                if let Some(i) = acts.iter().position(|a| *a == act) {
                    acts.rotate_left(i);
                }
                self.play_all(acts, true, window, cx);
            } else {
                self.act_again(act, window, cx);
            }
        } else {
            acting.paused = true;
            acting._playing = Task::ready(());
            cx.notify();
        }
    }

    pub(in crate::fresh) fn stop_sample(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.stage.acting.as_ref().is_some_and(|a| matches!(a.act, Act::Sample(..))) {
            self.end_act(window, cx);
        }
    }

    pub(in crate::fresh) fn quiet_preview(&self, cx: &gpui::App) -> bool {
        cx.reduce_motion() || self.known.island.motion.reduced || self.known.island.power_mode == app_shell_core::settings::PowerMode::Saver
    }

    pub(in crate::fresh) fn tour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != pages::DEMO || self.stage.tour_off || self.stage.acting.is_some() || !self.loaded || !window.is_window_active() || self.quiet_preview(cx) {
            return;
        }
        self.play_all(self.touring_acts(), true, window, cx);
    }

    pub(in crate::fresh) fn set_tour(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.stage.tour_off = !on;
        self.keep(demo::TOUR_OFF, !on, cx);
        if on {
            self.end_act(window, cx);
            self.tour(window, cx);
        } else {
            self.end_act(window, cx);
        }
        cx.notify();
    }

    fn start_act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_replay();
        self.play_all(vec![act], false, window, cx);
    }

    fn play_all(&mut self, acts: Vec<Act>, is_tour: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&first) = acts.first() else { return };
        if self.turning.is_some() {
            return;
        }
        if !self.stage.can_play(cx) {
            return;
        }
        self.show_shown(None, window, cx);
        let still = self.quiet_preview(cx);
        let set = &self.known.island;
        let theme = app_kit::Theme::of(cx).motion;
        let steps = |act| match act {
            Act::Sample(direction, rate) if !still => {
                let (shown, shut, opens) = motion::timetable(motion::scaled(set.motion, rate), theme);
                match direction {
                    Some(Direction::Open) => vec![Unpoint, Fold, Wait(shut), Open, Wait(opens)],
                    Some(Direction::Close) => vec![Unpoint, Open, Wait(opens), Fold, Wait(shut)],
                    None => vec![Unpoint, Fold, Wait(shut), Open, Wait(opens + shown)],
                }
            }
            Act::Move(preset) if !still => {
                let (shown, shut, opens) = motion::timetable(MotionSettings { preset, ..set.motion }, theme);
                vec![Show, Unpoint, Open, Wait(shown), Fold, Wait(shut), Open, Wait(opens)]
            }
            _ if still => outcome(act, set),
            _ => script(act, set),
        };
        let rounds: Vec<_> = acts.into_iter().map(|act| {
            let steps = steps(act);
            let waits: u64 = steps.iter().filter_map(|step| if let Wait(time) = step { Some(*time) } else { None }).sum();
            let lasts = match act {
                _ if still => Duration::ZERO,
                _ if keeps_time(act) => Duration::from_millis(waits),
                _ => Duration::from_millis(waits) + Motion::STANDARD.encore + Motion::STANDARD.interlude,
            };
            (act, steps, lasts)
        }).collect();
        let lasts = rounds.first().map_or(Duration::ZERO, |(.., lasts)| *lasts);
        let since = clock(cx);
        let playing = cx.spawn_in(window, async move |this, cx| {
            let mut due = since;
            loop {
                for (act, steps, lasts) in &rounds {
                    if this.update(cx, |this, cx| this.turn_to_act(*act, *lasts, cx)).is_err() {
                        return;
                    }
                    for &step in steps {
                        if let Wait(time) = step {
                            let mut wait = Duration::from_millis(time);
                            if keeps_time(*act) {
                                due += wait;
                                wait = due.saturating_sub(cx.update(|_, cx| clock(cx)).unwrap_or(due));
                            }
                            cx.background_executor().timer(wait).await;
                        } else if this.update_in(cx, |this, window, cx| this.play(step, window, cx)).is_err() {
                            return;
                        }
                    }
                    if still {
                        return;
                    }
                    if matches!(act, Act::Sample(Some(_), _)) {
                        cx.background_executor().timer(Motion::STANDARD.encore).await;
                        this.try_update_in(cx, |this, window, cx| this.end_act(window, cx));
                        return;
                    }
                    if keeps_time(*act) {
                        continue;
                    }
                    cx.background_executor().timer(Motion::STANDARD.encore).await;
                    if this.update_in(cx, |this, window, cx| this.show_shown(None, window, cx)).is_err() {
                        return;
                    }
                    cx.background_executor().timer(Motion::STANDARD.interlude).await;
                }
            }
        });
        let (pointer, presses) = self.stage.acting.as_ref().map_or((None, 0), |before| (before.pointer, before.presses));
        self.stage.acting = Some(Acting { act: first, pointer, presses, words: None, is_hidden: false, is_tour, paused: false, pinned: false, since, lasts, _playing: playing });
        cx.notify();
    }

    fn turn_to_act(&mut self, act: Act, lasts: Duration, cx: &mut Context<Self>) {
        let Some(acting) = &mut self.stage.acting else { return };
        if acting.act != act {
            acting.act = act;
            acting.words = None;
            acting.is_hidden = false;
        }
        if !keeps_time(act) {
            (acting.since, acting.lasts) = (clock(cx), lasts);
        }
        cx.notify();
    }

    fn play(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let close_at = self.stage.island.as_ref().and_then(|island| {
            let island = island.read(cx);
            let (at, desk) = (island.outline_drawn()?, self.stage.desk_at.get().size);
            if desk.width <= gpui::px(0.0) || desk.height <= gpui::px(0.0) {
                return None;
            }
            let one = at.size.width / island.picture_size().width.max(1.0) as f32;
            Some(((at.right() - one * CLOSE_AT.0) / desk.width, (at.top() + one * CLOSE_AT.1) / desk.height))
        });
        let Some(acting) = &mut self.stage.acting else { return };
        let tried = match acting.act {
            Act::Sample(_, rate) => Some(motion::scaled(self.known.island.motion, rate)),
            Act::Move(preset) => Some(MotionSettings { preset, ..self.known.island.motion }),
            _ => None,
        };
        match step {
            Fold | Open | Peek | Turn | Put(_) | Wait(_) => {}
            Unpoint => acting.pointer = None,
            Hide => acting.is_hidden = true,
            Show => acting.is_hidden = false,
            Point(at) => acting.pointer = Some(at),
            PointAtClose => acting.pointer = close_at.or(acting.pointer),
            Press => acting.presses += 1,
            Step::Say(words) => acting.words = Some(words),
        }
        match step {
            Fold | Open => {
                self.try_motion(tried, cx);
                self.show_peek(false, window, cx);
                self.stage_to(step == Open, window, cx);
            }
            Peek => self.show_peek(true, window, cx),
            Turn => {
                if let Some(island) = &self.stage.island {
                    island.update(cx, |island, cx| island.turn_picture_page(window, cx));
                }
            }
            Put(shown) => self.show_shown(Some(shown), window, cx),
            _ => {}
        }
        cx.notify();
    }

    fn show_shown(&self, shown: Option<Shown>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(island) = &self.stage.island else { return };
        let lang = app_kit::Theme::of(cx).lang;
        let now = demo::now_ms(cx);
        let trail = shown.and_then(|shown| shown.trail(lang, now));
        let notice = shown.and_then(|shown| shown.notice(lang, now));
        island.update(cx, |island, cx| {
            island.try_picture_trail(trail, window, cx);
            island.try_picture_notice(notice, window, cx);
        });
    }

    fn try_motion(&self, tried: Option<MotionSettings>, cx: &mut Context<Self>) {
        if let Some(island) = &self.stage.island {
            island.update(cx, |island, _| island.try_picture_motion(tried));
        }
    }

    fn show_peek(&self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(island) = &self.stage.island {
            island.update(cx, |island, cx| island.show_picture_peek(on, window, cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn less_motion_goes_straight_to_what_a_choice_ends_in() {
        let set = IslandSettings::default();
        let last = |act| outcome(act, &set).into_iter().rfind(|step| !matches!(step, Step::Say(_)));
        assert_eq!(last(Act::Open(Trigger::Hover)), Some(Open));
        assert_eq!(last(Act::Open(Trigger::Preview)), Some(Peek));
        assert_eq!(last(Act::Close(CollapseMode::Manual)), Some(Fold));
        assert_eq!(last(Act::Tuck(When::Idle)), Some(Hide));
        assert_eq!(last(Act::Edge(TuckStyle::Hidden)), Some(Hide));
        assert_eq!(outcome(Act::Turn, &set).into_iter().filter(|step| *step == Turn).count(), 1);
        for act in [Act::Open(Trigger::Click), Act::Close(CollapseMode::Outside), Act::Tuck(When::Never)] {
            assert!(!outcome(act, &set).iter().any(|step| matches!(step, Wait(_) | Point(_) | Press)));
        }
    }
}
