use app_kit::{
    Amount, Lang, Size, Theme, Tone,
    toggle::Toggle,
    icon::IconSource,
    look_card::{LookCard, LookWall, Scene},
    text::Text,
    time_text::Clock,
};
use app_shell_core::{
    arbiter::{attention::Cause, banner::{Banner, Button}, lane::Lane},
    bar::{gestures::Gesture, lanes::Side},
};
use app_shell_ui::{Notice, TrailEntry};
use gpui::{AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div};

use super::{FreshSettings, home::{Act, Does, Poke}, themes::{fewer, island_colors}};
use crate::row::{Say, say};

const COLUMNS: u16 = 3;
const MOVES: u16 = 4;
pub(super) const TOUR_OFF: &str = "settings-demo-tour-off";
const ALL: Say = ("全部循环演示", "Play them all");
const PANEL: (f32, f32) = (0.7, 0.62);
const CARD: (f32, f32) = (0.46, 0.4);
const BAR: (f32, f32) = (0.36, 0.22);

type Move = (&'static str, Say, Say, (f32, f32), Act);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Shown {
    Notice,
    Ask,
    Alarm,
    Music,
    Countdown,
    Download,
    Long,
}

pub(super) fn now_ms(cx: &App) -> u64 {
    let since = cx.background_executor().utc_now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or_default()
}

impl Shown {
    const ALL: [Self; 7] = [Self::Notice, Self::Ask, Self::Alarm, Self::Music, Self::Countdown, Self::Download, Self::Long];

    const fn name(self) -> (&'static str, Say, Say, (f32, f32)) {
        match self {
            Self::Notice => ("notice", ("收到通知", "A notice"), ("弹一张卡片，过一会儿收回", "A card that goes away"), CARD),
            Self::Ask => ("ask", ("要你回答", "A question"), ("带按钮，等你点", "Waits for your answer"), CARD),
            Self::Alarm => ("alarm", ("计时到点", "Time is up"), ("一定让你看到", "Always reaches you"), CARD),
            Self::Long => ("long", ("长内容", "Long text"), ("检查插件内容如何截断", "Check item truncation"), BAR),
            Self::Music => ("music", ("正在放歌", "Music playing"), ("歌名留在岛上", "The song stays on the island"), BAR),
            Self::Countdown => ("countdown", ("倒计时", "Countdown"), ("剩多久一直看得到", "Time left stays in sight"), BAR),
            Self::Download => ("download", ("下载进度", "Download"), ("边下边走进度", "Progress as it goes"), BAR),
        }
    }

    pub(super) const fn words(self) -> Say {
        self.name().1
    }

    pub(super) fn trail(self, lang: Lang, now: u64) -> Option<TrailEntry> {
        let (icon, text, time, progress) = match self {
            Self::Long => ("file", ("正在同步项目资料与会议记录 · 128 个文件，剩余时间约 12 分钟", "Syncing project materials and meeting notes · 128 files, about 12 minutes left"), None, None),
            Self::Music => ("music", ("晚风 · 演示歌曲", "Evening breeze · demo song"), None, Some(Amount::Value(0.35))),
            Self::Countdown => ("timer", ("专注", "Focus"), Some(Clock::Countdown(now + 25 * 60 * 1000)), None),
            Self::Download => ("download", ("正在下载 62%", "Downloading 62%"), None, Some(Amount::Value(0.62))),
            Self::Notice | Self::Ask | Self::Alarm => return None,
        };
        Some(TrailEntry {
            key: "fuyu#demo".into(),
            plugin: "fuyu".into(),
            name: say(self.words(), lang),
            icon: Some(IconSource::Name(icon.into())),
            text: say(text, lang),
            sung: None,
            time,
            progress,
            tone: Tone::Accent,
            lane: Lane::Ongoing,
            side: Side::Left,
            center: false,
            rank: 0,
            page: None,
        })
    }

    pub(super) fn notice(self, lang: Lang, now: u64) -> Option<Notice> {
        let button = |action: &str, label: Say, primary: bool| Button { action: action.to_owned(), label: say(label, lang).to_string(), primary, ..Button::default() };
        let (cause, title, body, buttons) = match self {
            Self::Notice => (Cause::UserEvent { at: now as f64 }, ("周会还有 10 分钟", "Meeting in 10 minutes"), ("这是一条演示通知", "This is a demo notice"), Vec::new()),
            Self::Ask => (Cause::NeedsAnswer, ("要运行这条命令吗？", "Run this command?"), ("演示用，点了也不会执行", "A demo. Nothing runs"), vec![button("deny", ("拒绝", "Deny"), false), button("allow", ("允许", "Allow"), true)]),
            Self::Alarm => (Cause::Timer, ("番茄钟结束", "Focus time is over"), ("起来活动一下", "Stand up and stretch"), Vec::new()),
            Self::Music | Self::Countdown | Self::Download | Self::Long => return None,
        };
        let lane = if self == Self::Ask { Lane::NeedsYou } else { Lane::Ongoing };
        Some(Notice {
            banner: Banner { id: self.name().0.to_owned(), lane, cause, title: say(title, lang).to_string(), body: say(body, lang).to_string(), buttons, ..Banner::default() },
            ..Notice::default()
        })
    }
}

fn does(gesture: &Gesture) -> Does {
    match gesture {
        Gesture::Nothing => Does::Unset,
        Gesture::Toggle => Does::Toggle,
        Gesture::PlayPause => Does::Says(("播放或暂停", "Plays or pauses")),
        Gesture::PreviousTrack => Does::Says(("切到上一首", "Goes to the previous track")),
        Gesture::NextTrack => Does::Says(("切到下一首", "Goes to the next track")),
        Gesture::VolumeUp => Does::Says(("音量调高", "Turns the volume up")),
        Gesture::VolumeDown => Does::Says(("音量调低", "Turns the volume down")),
        Gesture::Search => Does::Says(("打开搜索", "Opens search")),
        Gesture::Screenshot => Does::Says(("截图", "Takes a screenshot")),
        Gesture::Command { .. } => Does::Says(("运行你选的命令", "Runs the command you chose")),
    }
}

impl FreshSettings {
    fn moves(&self) -> Vec<Move> {
        let all = &self.known.island.gestures;
        let wheel = if all.wheel_up != app_shell_core::bar::gestures::Gesture::Nothing {
            &all.wheel_up
        } else {
            &all.wheel_down
        };
        vec![
            ("glance", ("浮笺", "Glance"), ("悬停时先看摘要", "Preview before opening"), CARD, Act::Open(app_shell_core::open::collapse::Trigger::Preview)),
            ("fullscreen", ("全屏避让", "Full screen"), ("模拟藏进屏幕边缘", "Simulated tuck at the edge"), BAR, Act::Tuck(app_shell_core::open::scenes::When::Scenes)),
            ("burst", ("连续提醒", "Back-to-back alerts"), ("依次显示三种提醒", "Preview three alerts in order"), CARD, Act::Burst),
            ("turn", ("翻页", "Change pages"), ("展开后左右换页", "Move between pages when open"), PANEL, Act::Turn),
            ("double", ("双击", "Double-click"), ("在收起的岛上双击", "On the closed island"), BAR, Act::Poke(Poke::Double, does(&all.double_click))),
            ("middle", ("中键", "Middle-click"), ("在收起的岛上点中键", "On the closed island"), BAR, Act::Poke(Poke::Middle, does(&all.middle_click))),
            ("wheel", ("滚轮", "Scroll"), ("在收起的岛上滚动", "On the closed island"), BAR, Act::Poke(Poke::Wheel, does(wheel))),
        ]
    }

    pub(super) fn touring_acts(&self) -> Vec<Act> {
        let moves = self.moves().into_iter().map(|(.., act)| act).filter(|act| !matches!(act, Act::Poke(_, Does::Unset)));
        moves.chain(Shown::ALL.into_iter().map(Act::Show)).collect()
    }

    fn demo_controls(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        use app_kit::button::Button as Action;
        use super::pages;
        let lang = theme.lang;
        let (pause, play, link, stop) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        let active = self.playing_now();
        let paused = active.is_some_and(|(_, paused)| paused);
        let pause = Action::new("pause-demo", say(if paused { ("从本段重播", "Restart scene") } else { ("暂停轮播", "Pause playback") }, lang))
            .size(Size::S).disabled(active.is_none() || self.quiet_preview(cx)).on_press(move |window, cx| {
                let _ = pause.update(cx, |this, cx| this.pause_demo(window, cx));
            });
        let replay = Action::new("replay-demo", say(("重新演示", "Replay"), lang)).size(Size::S)
            .disabled(!self.stage.can_play(cx)).on_press(move |window, cx| {
                let _ = play.update(cx, |this, cx| {
                    let act = this.playing_now().map_or(Act::Show(Shown::Notice), |(act, _)| act);
                    if this.stage.touring().is_some() {
                        this.replay_in_tour(act, window, cx);
                    } else {
                        this.act_again(act, window, cx);
                    }
                });
            });
        let stop = Action::new("end-demo", say(("结束单项演示", "End solo preview"), lang)).size(Size::S)
            .disabled(active.is_none() || self.stage.touring().is_some()).on_press(move |window, cx| {
                let _ = stop.update(cx, |this, cx| {
                    this.end_act(window, cx);
                    this.tour(window, cx);
                });
            });
        let to = match active.map(|(act, _)| act) {
            Some(Act::Tuck(_)) => pages::TUCK,
            Some(Act::Open(_)) => pages::OPENING,
            Some(Act::Show(Shown::Notice | Shown::Alarm | Shown::Ask) | Act::Burst) => crate::pages::NOTICES,
            Some(Act::Show(_)) => pages::HOME,
            _ => pages::GESTURES,
        };
        let title = pages::title(to, &[], lang, &self.panels.layout);
        let link = Action::new("demo-settings", format!("{} · {title}", say(("调整", "Edit"), lang))).size(Size::S)
            .on_press(move |window, cx| {
                let _ = link.update(cx, |this, cx| {
                    this.enter(to.into(), window, cx);
                    if to == pages::HOME {
                        this.show_stage(false, window, cx);
                    }
                });
            });
        div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::S))
            .child(pause).child(replay).child(stop).child(link).into_any_element()
    }

    pub(super) fn demo(&self, narrow: bool, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let colors = island_colors(&self.known.look.shown, theme);
        let playing = self.playing_now().map(|(act, _)| act);
        let card = |id: &'static str, name: Say, note: Say, (wide, high): (f32, f32), act: Act| {
            let (shown, pressed) = (cx.weak_entity(), cx.weak_entity());
            LookCard::new(SharedString::from(format!("demo-{id}")), say(name, lang), colors)
                .scene(Scene { wide, high, pointer: None }, self.stage.wall_picture())
                .note(say(note, lang))
                .playing(self.stage.playing(act))
                .picked(playing == Some(act))
                .on_hover(move |over, window, cx| {
                    let _ = shown.update(cx, |this, cx| this.act(act, over, window, cx));
                })
                .on_press(move |window, cx| {
                    let _ = pressed.update(cx, |this, cx| this.act_again(act, window, cx));
                })
        };
        let moves = self.moves().into_iter().map(|(id, name, note, size, act)| card(id, name, note, size, act));
        let states = Shown::ALL.into_iter().map(|one| {
            let (id, name, note, size) = one.name();
            card(id, name, note, size, Act::Show(one))
        });
        let this = cx.weak_entity();
        let quiet = self.quiet_preview(cx);
        let reason = if !self.stage.can_play(cx) {
            Some(("需要横向浮屿才能演示", "Preview requires a horizontal island"))
        } else if quiet {
            Some(("减少动画或省电时只展示结果", "Reduced motion or power saving shows only the result"))
        } else {
            None
        };
        let all = Toggle::new("demo-all", say(ALL, lang), reason.is_none() && !self.stage.tour_off).disabled(reason.is_some()).on_change(move |on, window, cx| {
            let _ = this.update(cx, |this, cx| this.set_tour(on, window, cx));
        });
        let part = |id: &'static str, title: Say, after: Option<AnyElement>, wall: LookWall| {
            div().w_full().flex().flex_col().gap(theme.space(Size::Xs))
                .child(div().id(id).w_full().min_h(theme.control_height(Size::S)).flex().flex_wrap().items_center().gap(theme.space(Size::M)).px(theme.space(Size::Xs))
                    .child(Text::plain("title", say(title, lang)).size(Size::S).bold(true))
                    .child(div().flex_1())
                    .children(after.map(|after| div().flex_none().child(after))))
                .child(wall)
        };
        let moves = LookWall::new("demo-moves", say(("怎么操作", "What you can do"), lang), fewer(MOVES, narrow)).cards(moves);
        let states = LookWall::new("demo-states", say(("岛上会出现什么", "What the island shows"), lang), fewer(COLUMNS, narrow)).cards(states);
        div().w_full().flex().flex_col().gap(theme.space(Size::L))
            .child(self.demo_controls(theme, cx))
            .children(reason.map(|message| Text::plain("demo-reason", say(message, lang)).size(Size::S).paint(Tone::Dim)))
            .child(part("demo-moves-head", ("怎么操作", "What you can do"), Some(all.into_any_element()), moves))
            .child(part("demo-states-head", ("岛上会出现什么", "What the island shows"), None, states))
            .into_any_element()
    }
}
