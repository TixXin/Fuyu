use app_kit::{Lang, Tone};
use app_shell_core::settings::{Face, Shade};
use gpui::SharedString;

use super::{
    FOLLOW, LookError, Word,
    feedback::{Action, Notice, Outcome},
    values::{Data, Operation, Origin, Reading},
};
use crate::row::{PERCENT, say};

const SHORT: usize = 9;

fn percentage(ratio: f64) -> String {
    let raw = ratio.to_string();
    let (whole, digits) = raw.split_once('.').unwrap_or((&raw, ""));
    let digits = format!("{digits:0<2}");
    let (first, rest) = digits.split_at(2);
    let number = format!("{whole}{first}");
    let number = match number.trim_start_matches('0') {
        "" => "0",
        number => number,
    };
    if rest.is_empty() { number.to_owned() } else { format!("{number}.{rest}") }
}

fn noted(words: &str, note: impl std::fmt::Display, lang: Lang) -> String {
    match lang {
        Lang::Zh => format!("{words}（{note}）"),
        Lang::En => format!("{words} ({note})"),
    }
}

fn face_name(face: Face, lang: Lang) -> SharedString {
    say(match face {
        Face::Usual => ("常规", "Regular"),
        Face::Pixel => ("像素", "Pixel"),
        Face::Rounded => ("圆体", "Rounded"),
        Face::Serif => ("衬线", "Serif"),
        Face::Mono => ("等宽", "Monospace"),
    }, lang)
}

impl Reading {
    fn label(&self, lang: Lang, distinguish: bool) -> String {
        let label = match &self.data {
            Data::Ratio(value) => format!("{}{}", percentage(*value), say(PERCENT, lang)),
            Data::Seconds(value) => format!("{value}{}", Word::NoticeSeconds.text(lang)),
            Data::Switch(on) => if *on { Word::NoticeOn } else { Word::NoticeOff }.text(lang).to_owned(),
            Data::Picked(words) => say(*words, lang).to_string(),
            Data::Shade(Shade::System) => Word::FollowSystem.text(lang).to_owned(),
            Data::Shade(Shade::Light) => say(("浅色", "Light"), lang).to_string(),
            Data::Shade(Shade::Dark) => say(("深色", "Dark"), lang).to_string(),
            Data::Color(Some(value)) => format!("#{value:06X}"),
            Data::Color(None) => say(("自动配色", "Automatic"), lang).to_string(),
            Data::Font(None, Face::Usual) => say(("自带的字体", "The usual font"), lang).to_string(),
            Data::Font(None, face) => face_name(*face, lang).to_string(),
            Data::Font(Some(name), face) => noted(name, face_name(*face, lang), lang),
        };
        let suffix = match self.origin {
            Origin::ExplicitDefault if distinguish => say(("（已指定）", " (override)"), lang),
            Origin::Default if distinguish => say(("（默认）", " (default)"), lang),
            _ => return label,
        };
        format!("{label}{suffix}")
    }

    fn short_font(&self, lang: Lang) -> Option<String> {
        let Data::Font(Some(name), face) = &self.data else { return None };
        name.char_indices().nth(13)?;
        let (tail, _) = name.char_indices().rev().nth(3)?;
        let first = name.chars().take(7).collect::<String>();
        Some(noted(&format!("{}…{}", first.trim_end(), &name[tail..]), face_name(*face, lang), lang))
    }
}

pub(super) struct Detail {
    pub(super) label: SharedString,
    pub(super) value: String,
    pub(super) brief: Option<String>,
}

impl std::fmt::Display for Detail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.label, self.value)
    }
}

pub(super) struct Lines {
    pub(super) heading: String,
    pub(super) tone: Tone,
    pub(super) current: Detail,
    pub(super) intended: Detail,
    pub(super) before: Option<Detail>,
    pub(super) hint: Option<SharedString>,
    pub(super) spoken: SharedString,
}

impl Notice {
    pub(super) fn previous_label(&self, lang: Lang) -> Option<SharedString> {
        let before = self.intent.before.as_ref()?;
        let value = before.label(lang, true);
        Some(format!("{} {value}", say(("原值", "Before"), lang)).into())
    }

    pub(super) fn target_label(&self, lang: Lang) -> String {
        self.intent.target.as_ref().map_or_else(
            || say(("暂时无法核对", "Can't verify yet"), lang).to_string(),
            |target| target.label(lang, true),
        )
    }

    fn status(&self, lang: Lang, reached: bool) -> (SharedString, Tone) {
        match self.outcome {
            Outcome::Saved(_) if self.intent.operation == Operation::Reset => {
                (say(("已恢复默认值", "Reset to default"), lang), Tone::Dim)
            }
            Outcome::Saved(_) => (Word::SavedSetting.shared(lang), Tone::Dim),
            Outcome::Undone => (Word::UndoneSetting.shared(lang), Tone::Dim),
            Outcome::Unconfirmed => (say(("请重新核对", "Check again"), lang), Tone::Warn),
            Outcome::UndoFailed => (Word::UndoFailed.shared(lang), Tone::Danger),
            _ if reached => (say(("已经是这个值", "Already set"), lang), Tone::Plain),
            Outcome::Failed(_) if self.retrying => (say(("重试仍未保存", "Retry failed"), lang), Tone::Danger),
            Outcome::Failed(_) => (Word::NotSaved.shared(lang), Tone::Danger),
            Outcome::Error(LookError::Conflict) => (say(("设置已变", "Setting changed"), lang), Tone::Warn),
            Outcome::Error(LookError::InvalidColor) => (Word::LookBadColor.shared(lang), Tone::Danger),
            Outcome::Error(LookError::NonFinite | LookError::OutOfRange) => (Word::LookRange.shared(lang), Tone::Danger),
            Outcome::Error(LookError::InvalidKey | LookError::InvalidInput) => (Word::LookInput.shared(lang), Tone::Danger),
            _ => (say(("请核对当前值", "Review current value"), lang), Tone::Warn),
        }
    }

    pub(super) fn lines(&self, current: Option<&Reading>, blocked: Option<&str>, lang: Lang) -> Lines {
        let before = self.intent.before.as_ref();
        let target = self.intent.target.as_ref();
        let reached = self.intent.reached(current);
        let (status, tone) = self.status(lang, reached);
        let heading = format!("{} · {status}", self.title(lang));
        let detail = |label, item: Option<&Reading>| {
            let value = match item {
                Some(item) => {
                    let distinguish = [current, before, target].into_iter().flatten()
                        .any(|other| other.data == item.data && other.origin != item.origin);
                    item.label(lang, distinguish)
                }
                None => say(("暂时无法核对", "unavailable"), lang).to_string(),
            };
            Detail { label: say(label, lang), value, brief: item.and_then(|reading| reading.short_font(lang)) }
        };
        let intended = if matches!(self.outcome, Outcome::Saved(_)) {
            detail(("撤销到", "Undo to"), before)
        } else if matches!(self.outcome, Outcome::Undone) {
            detail(("撤销前", "Before undo"), before)
        } else {
            let prefix = match self.intent.operation {
                Operation::Choose => ("你选择了", "You chose"),
                Operation::Reset => ("恢复默认值", "Reset to default"),
                Operation::Undo => ("撤销到", "Undo to"),
            };
            detail(prefix, target)
        };
        let previous = (before != current && self.outcome.problem()).then(|| detail(("原值", "Before"), before));
        let now = detail(if current.is_some() { ("当前", "Current") } else { ("当前值", "Current value") }, current);
        let hint = match blocked {
            Some(FOLLOW) => Some(Word::LookAccentFirst.shared(lang)),
            Some(_) => Some(Word::LookIdleFirst.shared(lang)),
            None if current.is_none() && self.last_known.is_some() && self.last_known.as_ref() != before => {
                Some(detail(("上次读到", "Last known"), self.last_known.as_ref()).to_string().into())
            }
            None if matches!(self.outcome, Outcome::Error(LookError::InvalidData)) => Some(Word::ReadFailed.shared(lang)),
            None if self.raw_difference && current == before => {
                Some(say(("原值相同，保存方式有变。", "The original value was stored differently."), lang))
            }
            _ => None,
        };
        let mut spoken = if self.outcome.problem() && target.is_some() {
            format!("{heading} · {intended} · {now}")
        } else {
            format!("{heading} · {now} · {intended}")
        };
        if let Some(previous) = &previous {
            spoken.push_str(&format!(" · {previous}"));
        }
        if let Some(hint) = &hint {
            spoken.push_str(&format!(" · {hint}"));
        }
        Lines { heading, tone, current: now, intended, before: previous, hint, spoken: spoken.into() }
    }
}

impl Action {
    pub(super) fn label(self, lang: Lang, count: usize, lines: &Lines) -> SharedString {
        match self {
            Self::Retry if lines.intended.value.chars().count() <= SHORT => {
                format!("{} {}", Word::RetrySetting.text(lang), lines.intended.value).into()
            }
            Self::Retry => Word::RetrySetting.shared(lang),
            Self::Undo => Word::UndoSetting.shared(lang),
            Self::Keep => Word::NoticeKeep.shared(lang),
            Self::Reload => Word::ReadAgain.shared(lang),
            Self::Edit => say(("重新编辑", "Edit again"), lang),
            Self::Parent => say(("查看开关", "Go to switch"), lang),
            Self::Next => noted(&say(("下一项", "Next"), lang), count, lang).into(),
        }
    }

    pub(super) fn name(self, label: &str, title: &str, lines: &Lines) -> String {
        match self {
            Self::Keep => format!("{title} · {label} · {}", lines.current.value),
            Self::Undo => format!("{title} · {}", lines.intended),
            Self::Retry if label.ends_with(&lines.intended.value) => format!("{title} · {label}"),
            _ => format!("{title} · {label} · {}", lines.intended),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_is_said_in_whole_percents_and_nothing_is_still_a_number() {
        for (ratio, said) in [(0.0, "0"), (0.001, "0.1"), (0.05, "5"), (0.5, "50"), (0.655, "65.5"), (1.0, "100"), (1.25, "125")] {
            assert_eq!(percentage(ratio), said);
        }
    }

    #[test]
    fn a_font_and_a_count_carry_the_brackets_of_their_language() {
        let font = Reading { data: Data::Font(Some("A Rather Long Family Name".into()), Face::Mono), origin: Origin::Custom };
        assert_eq!(font.label(Lang::Zh, false), "A Rather Long Family Name（等宽）");
        assert_eq!(font.label(Lang::En, false), "A Rather Long Family Name (Monospace)");
        assert_eq!(font.short_font(Lang::Zh).unwrap(), "A Rathe…Name（等宽）");
        assert_eq!(font.short_font(Lang::En).unwrap(), "A Rathe…Name (Monospace)");
        assert_eq!(noted("下一项", 3, Lang::Zh), "下一项（3）");
    }

    #[test]
    fn a_retry_names_a_short_value_by_its_letters_not_its_bytes() {
        let lines = |value: &str| {
            let detail = || Detail { label: "".into(), value: value.to_owned(), brief: None };
            Lines { heading: String::new(), tone: Tone::Plain, current: detail(), intended: detail(), before: None, hint: None, spoken: "".into() }
        };
        assert_eq!(Action::Retry.label(Lang::Zh, 1, &lines("自带的字体")).to_string(), format!("{} 自带的字体", Word::RetrySetting.text(Lang::Zh)));
        assert_eq!(Action::Retry.label(Lang::En, 1, &lines("The usual font")), Word::RetrySetting.shared(Lang::En));
    }
}
