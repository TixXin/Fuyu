use app_kit::{Lang, form::Value};
use app_shell_core::arbiter::{form::Preset, notices::{Mode, Notices}};
use gpui::SharedString;

use super::Snapshot;
use crate::{NoticeEdit, NoticeSourceEdit, Word};

pub(in crate::fresh) const PAUSED: &str = "notices/paused";
pub(in crate::fresh) const BELL: &str = "notices/quiet_button";
pub(in crate::fresh) const MODE: &str = "notices/mode";
pub(in crate::fresh) const SECONDS: &str = "notices/panel_seconds";
pub(in crate::fresh) const SOURCE: &str = "notices/source/";

pub(in crate::fresh) const PRESET: &str = "notices/preset";
pub(in crate::fresh) const WAITS: &str = "notices/waits";
pub(in crate::fresh) const MISSED: &str = "notices/missed";
pub(in crate::fresh) const MERGES: &str = "notices/merges";
pub(in crate::fresh) const BRIEF: &str = "notices/brief";
pub(in crate::fresh) const TIDE: &str = "notices/tide";
pub(in crate::fresh) const EDGE: &str = "notices/edge";
pub(in crate::fresh) const FORM: &str = "notices/form/";

pub(super) const FOLLOWS: &str = "default";
pub(super) const PRESETS: [(Preset, &str, Word); 4] = [
    (Preset::Quiet, "quiet", Word::PresetQuiet),
    (Preset::Balanced, "balanced", Word::PresetBalanced),
    (Preset::Timely, "timely", Word::PresetTimely),
    (Preset::Playful, "playful", Word::PresetPlayful),
];
pub(super) const STATES: [Option<bool>; 3] = [None, Some(true), Some(false)];

pub(super) fn mode_option(mode: Mode) -> (&'static str, Word) {
    match mode {
        Mode::Line => ("line", Word::NoticeLine),
        Mode::Banner => ("banner", Word::NoticeBanner),
        Mode::Panel => ("panel", Word::NoticePanel),
        Mode::Peek => ("peek", Word::NoticePeek),
        Mode::Flip => ("flip", Word::NoticeFlip),
        Mode::Glance => ("glance", Word::NoticeGlance),
        Mode::Tag => ("tag", Word::NoticeTag),
        Mode::Jelly => ("jelly", Word::NoticeJelly),
        Mode::Ripple => ("ripple", Word::NoticeRipple),
        Mode::Pointer => ("pointer", Word::NoticePointer),
        Mode::Drop => ("drop", Word::NoticeDroplet),
        Mode::Window => ("window", Word::NoticeWindow),
    }
}

pub(super) fn state_option(on: Option<bool>) -> (&'static str, Word) {
    match on {
        None => ("default", Word::NoticeDefault),
        Some(true) => ("on", Word::NoticeOn),
        Some(false) => ("off", Word::NoticeOff),
    }
}

pub(super) fn source_id(key: &str) -> Option<(&str, &str)> {
    let (plugin, id) = key.split_once('#')?;
    (!plugin.trim().is_empty() && !id.trim().is_empty()).then_some((plugin, id))
}

pub(super) fn enabled(notices: &Notices, pair: &(String, String)) -> Option<bool> {
    if notices.wishes.sources_off.contains(pair) {
        Some(false)
    } else {
        notices.wishes.sources_on.contains(pair).then_some(true)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Setting {
    Paused(bool),
    Bell(bool),
    Mode(Mode),
    Waits(bool),
    Missed(bool),
    Merges(bool),
    Brief(bool),
    Tide(bool),
    Edge(bool),
    Form((String, String), Option<Mode>),
    Seconds(u8),
    Source((String, String), Option<bool>),
}

impl Setting {
    pub(super) fn from_field(key: &str, value: &Value, snapshot: &Snapshot) -> Option<Self> {
        match (key, value) {
            (PAUSED, Value::Flag(on)) => Some(Self::Paused(*on)),
            (BELL, Value::Flag(on)) => Some(Self::Bell(*on)),
            (WAITS, Value::Flag(on)) => Some(Self::Waits(*on)),
            (MISSED, Value::Flag(on)) => Some(Self::Missed(*on)),
            (MERGES, Value::Flag(on)) => Some(Self::Merges(*on)),
            (BRIEF, Value::Flag(on)) => Some(Self::Brief(*on)),
            (TIDE, Value::Flag(on)) => Some(Self::Tide(*on)),
            (EDGE, Value::Flag(on)) => Some(Self::Edge(*on)),
            (MODE, Value::Text(pick)) => Mode::ALL.into_iter()
                .find(|mode| pick == mode_option(*mode).0)
                .map(Self::Mode),
            (SECONDS, Value::Number(n)) if snapshot.values.mode == Mode::Panel
                && (3.0..=10.0).contains(n) && n.fract() == 0.0 => Some(Self::Seconds(*n as u8)),
            (_, Value::Text(pick)) if key.starts_with(FORM) => {
                let raw = key.strip_prefix(FORM)?;
                let offer = snapshot.sources.iter().find(|offer| offer.key == raw)?;
                let (plugin, id) = source_id(&offer.key)?;
                let mode = Mode::ALL.into_iter().find(|mode| pick == mode_option(*mode).0);
                (mode.is_some() || pick == FOLLOWS).then(|| Self::Form((plugin.to_owned(), id.to_owned()), mode))
            }
            (_, Value::Text(pick)) => {
                let raw = key.strip_prefix(SOURCE)?;
                let offer = snapshot.sources.iter().find(|offer| offer.key == raw)?;
                let (plugin, id) = source_id(&offer.key)?;
                let on = STATES.into_iter().find(|on| pick == state_option(*on).0)?;
                Some(Self::Source((plugin.to_owned(), id.to_owned()), on))
            }
            _ => None,
        }
    }

    pub(super) fn matches(&self, values: &Notices) -> bool {
        match self {
            Self::Paused(on) => *on == values.paused,
            Self::Bell(on) => *on == values.quiet_button,
            Self::Mode(mode) => *mode == values.mode,
            Self::Waits(on) => *on == values.waits,
            Self::Missed(on) => *on == values.missed,
            Self::Merges(on) => *on == values.merges,
            Self::Brief(on) => *on == values.brief,
            Self::Tide(on) => *on == values.tide,
            Self::Edge(on) => *on == values.edge,
            Self::Form((plugin, id), mode) => *mode == values.route(plugin, id).mode,
            Self::Seconds(seconds) => *seconds == values.panel_seconds,
            Self::Source(pair, on) => *on == enabled(values, pair),
        }
    }

    pub(super) fn current(&self, values: &Notices) -> Self {
        match self {
            Self::Paused(_) => Self::Paused(values.paused),
            Self::Bell(_) => Self::Bell(values.quiet_button),
            Self::Mode(_) => Self::Mode(values.mode),
            Self::Waits(_) => Self::Waits(values.waits),
            Self::Missed(_) => Self::Missed(values.missed),
            Self::Merges(_) => Self::Merges(values.merges),
            Self::Brief(_) => Self::Brief(values.brief),
            Self::Tide(_) => Self::Tide(values.tide),
            Self::Edge(_) => Self::Edge(values.edge),
            Self::Form(pair, _) => Self::Form(pair.clone(), values.route(&pair.0, &pair.1).mode),
            Self::Seconds(_) => Self::Seconds(values.panel_seconds),
            Self::Source(pair, _) => Self::Source(pair.clone(), enabled(values, pair)),
        }
    }

    pub(super) fn title(&self, snapshot: &Snapshot, fallback: &crate::NoticeSnapshot, lang: Lang) -> SharedString {
        match self {
            Self::Paused(_) => Word::NoticePause.shared(lang),
            Self::Bell(_) => Word::NoticeBell.shared(lang),
            Self::Mode(_) => Word::NoticeMode.shared(lang),
            Self::Waits(_) => Word::NoticeWaits.shared(lang),
            Self::Missed(_) => Word::NoticeMissed.shared(lang),
            Self::Merges(_) => Word::NoticeMerges.shared(lang),
            Self::Brief(_) => Word::NoticeBrief.shared(lang),
            Self::Tide(_) => Word::NoticeTide.shared(lang),
            Self::Edge(_) => Word::NoticeEdge.shared(lang),
            Self::Seconds(_) => Word::NoticeDuration.shared(lang),
            Self::Source((plugin, id), _) | Self::Form((plugin, id), _) => {
                if let Some(label) = snapshot.source_label(plugin, id, lang) {
                    return label;
                }
                let offers = super::sources::available(fallback.sources().unwrap_or_default().to_vec());
                let wanted = format!("{plugin}#{id}");
                let labels = super::sources::labels(&offers, lang);
                offers.iter().zip(labels).find(|(offer, _)| offer.key == wanted)
                    .map(|(_, label)| label)
                    .unwrap_or_else(|| wanted.into())
            }
        }
    }

    pub(super) fn label(&self, lang: Lang) -> SharedString {
        match self {
            Self::Paused(true) => Word::NoticeSuspended.shared(lang),
            Self::Paused(false) => Word::NoticeActive.shared(lang),
            Self::Bell(on) | Self::Waits(on) | Self::Missed(on) | Self::Merges(on) | Self::Brief(on) | Self::Tide(on) | Self::Edge(on) => state_option(Some(*on)).1.shared(lang),
            Self::Mode(mode) => mode_option(*mode).1.shared(lang),
            Self::Form(_, mode) => mode.map_or(Word::NoticeDefault, |mode| mode_option(mode).1).shared(lang),
            Self::Seconds(n) => format!("{n}{}", Word::NoticeSeconds.text(lang)).into(),
            Self::Source(_, on) => state_option(*on).1.shared(lang),
        }
    }

    pub(super) fn edit(&self) -> NoticeEdit {
        let mut edit = NoticeEdit::default();
        match self {
            Self::Paused(on) => edit.paused = Some(*on),
            Self::Bell(on) => edit.quiet_button = Some(*on),
            Self::Mode(mode) => edit.mode = Some(*mode),
            Self::Waits(on) => edit.waits = Some(*on),
            Self::Missed(on) => edit.missed = Some(*on),
            Self::Merges(on) => edit.merges = Some(*on),
            Self::Brief(on) => edit.brief = Some(*on),
            Self::Tide(on) => edit.tide = Some(*on),
            Self::Edge(on) => edit.edge = Some(*on),
            Self::Form(pair, mode) => {
                edit.sources.insert(pair.clone(), NoticeSourceEdit {
                    mode: Some(*mode),
                    ..NoticeSourceEdit::default()
                });
            }
            Self::Seconds(seconds) => edit.panel_seconds = Some(*seconds),
            Self::Source(pair, on) => {
                edit.sources.insert(pair.clone(), NoticeSourceEdit {
                    enabled: Some(*on),
                    ..NoticeSourceEdit::default()
                });
            }
        }
        edit
    }
}
