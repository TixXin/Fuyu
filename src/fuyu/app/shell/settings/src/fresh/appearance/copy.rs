use app_kit::{Lang, Tone};
use app_shell_core::settings::{Face, Shade};
use gpui::SharedString;

use super::{
    FOLLOW, IDLE, LookError, Snapshot, Word, blocked_by,
    feedback::{Action, Attempt, Notice, Outcome},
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

    fn status(&self, lang: Lang, changed: bool) -> (SharedString, Tone) {
        match self.attempt {
            Attempt::Written => {
                let status = match self.intent.operation {
                    Operation::Choose if self.retrying => say(("重试已保存", "Saved on retry"), lang),
                    Operation::Choose => Word::SavedSetting.shared(lang),
                    Operation::Reset => say(("已恢复默认值", "Reset to default"), lang),
                    Operation::Undo => Word::UndoneSetting.shared(lang),
                };
                if changed {
                    let suffix = say(("，随后有变", ", then changed"), lang);
                    return (format!("{status}{suffix}").into(), Tone::Warn);
                }
                (status, if self.outcome.problem() { Tone::Warn } else { Tone::Dim })
            }
            Attempt::Failed => {
                let status = if self.intent.operation == Operation::Undo {
                    Word::UndoFailed.shared(lang)
                } else if self.retrying {
                    say(("重试仍未保存", "Retry failed"), lang)
                } else {
                    Word::NotSaved.shared(lang)
                };
                (status, Tone::Danger)
            }
            _ => match self.outcome {
                Outcome::Error(LookError::InvalidColor) => (Word::LookBadColor.shared(lang), Tone::Danger),
                Outcome::Error(LookError::NonFinite | LookError::OutOfRange) => (Word::LookRange.shared(lang), Tone::Danger),
                Outcome::Error(LookError::InvalidKey | LookError::InvalidInput) => (Word::LookInput.shared(lang), Tone::Danger),
                _ => (say(("本次未写入", "Not written here"), lang), Tone::Warn),
            },
        }
    }

    pub(super) fn lines(&self, look: &Snapshot, lang: Lang) -> Lines {
        let reading = self.current(look);
        let current = reading.as_ref();
        let gate = look.snapshot().map(|now| blocked_by(now, &self.key));
        let before = self.intent.before.as_ref();
        let target = self.intent.target.as_ref();
        let reached = self.at_target(look, current);
        let (status, tone) = self.status(lang, current.is_some() && !reached);
        let heading = format!("{} · {status}", self.title(lang));
        let detail = |label, item: Option<&Reading>| {
            let value = match item {
                Some(item) => {
                    let distinguish = [current, before, target].into_iter().flatten()
                        .any(|other| other.data == item.data && other.origin != item.origin);
                    item.label(lang, distinguish)
                }
                None => say(("无法核实", "unverified"), lang).to_string(),
            };
            Detail { label: say(label, lang), value, brief: item.and_then(|reading| reading.short_font(lang)) }
        };
        let intended = if self.is_saved() {
            detail(("撤销到", "Undo to"), before)
        } else if matches!(self.outcome, Outcome::Undone) {
            detail(("撤销前", "Before undo"), before)
        } else if reached {
            detail(("原值", "Before"), before)
        } else {
            let prefix = match self.intent.operation {
                Operation::Choose if self.attempt == Attempt::Written => ("保存值", "Saved value"),
                Operation::Choose => ("目标", "Target"),
                Operation::Reset => ("还原到", "Reset to"),
                Operation::Undo => ("撤销到", "Undo to"),
            };
            detail(prefix, target)
        };
        let previous = (!reached && before.is_some() && before != current && self.outcome.problem())
            .then(|| detail(("原值", "Before"), before));
        let label = if reached && self.attempt == Attempt::Elsewhere && matches!(gate, Some(Ok(_))) {
            ("别处已设为", "Set elsewhere to")
        } else if current.is_none() {
            ("当前值", "Current value")
        } else {
            ("当前", "Current")
        };
        let now = detail(label, current);
        let hint = match gate {
            Some(Err(_)) => Some(say(("无法核实开关状态", "Can’t verify the switch"), lang)),
            Some(Ok(Some(FOLLOW))) => Some(say(("已开启跟随系统强调色", "System accent is on"), lang)),
            Some(Ok(Some(IDLE))) => Some(say(("闲置时变淡已关闭", "Fade when idle is off"), lang)),
            Some(Ok(Some(_))) => Some(say(("渐变已关闭", "Gradient is off"), lang)),
            _ if current.is_none() && self.last_known.is_some() && self.last_known.as_ref() != before
                && self.last_known.as_ref() != target => {
                Some(detail(("上次读到", "Last known"), self.last_known.as_ref()).to_string().into())
            }
            _ if self.raw_difference && current == before || !reached && current.is_some() && current == target => {
                Some(say(("值相同，保存方式有变", "Same value, stored differently"), lang))
            }
            _ => None,
        };
        let mut spoken = format!("{heading} · {now} · {intended}");
        if let Some(previous) = &previous {
            spoken.push_str(&format!(" · {previous}"));
        }
        if let Some(hint) = &hint {
            spoken.push_str(&format!(" · {hint}"));
        }
        Lines { heading, tone, current: now, intended, before: previous, hint, spoken: spoken.into() }
    }
}

impl Lines {
    pub(super) fn summary(&self) -> &str {
        self.spoken.strip_prefix(&self.heading).unwrap_or(&self.spoken).trim_start_matches(" · ")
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
            Self::Keep | Self::Edit | Self::Parent => format!("{title} · {label} · {}", lines.current.value),
            Self::Reload => format!("{title} · {label}"),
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
