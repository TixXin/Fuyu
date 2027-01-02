use app_kit::{Lang, Size, Theme, Tone, text::Text};
use app_shell_core::settings::Side;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, div};

use super::{Change, FreshSettings, LookError, Pending, Target, Word, say};
use crate::{fresh::{pages, undo::UndoOf}, row::Say};

pub(super) enum Outcome {
    Saved,
    Same,
    Undone,
    Rejected(LookError),
    Changed,
    Unknown,
}

pub(super) struct Message {
    pub(super) side: Side,
    pub(super) stamp: u64,
    serial: u64,
    undo: bool,
    outcome: Outcome,
    pub(super) target: Option<Target>,
}

impl Message {
    pub(super) fn new(item: &Pending, stamp: u64, outcome: Outcome) -> Self {
        let target = (matches!(outcome, Outcome::Saved) && !item.undo()).then(|| item.target.clone());
        Self { side: item.target.side, stamp, serial: item.serial, undo: item.undo(), outcome, target }
    }
}

pub(super) fn rejected(error: LookError, undo: bool) -> Say {
    match error {
        LookError::Conflict if undo => ("别处已改，未撤销", "Changed elsewhere. Undo skipped."),
        LookError::Conflict => ("别处已改，未保存", "Changed elsewhere. Not saved."),
        LookError::InvalidColor => ("请用六位颜色值", "Use a six-digit color."),
        LookError::NonFinite | LookError::OutOfRange => ("数值超出范围", "Value out of range."),
        LookError::InvalidInput | LookError::InvalidKey => ("无法使用这个值", "Invalid value."),
        LookError::InvalidData => ("原值有误，未写入", "Invalid settings. Nothing written."),
        _ if undo => ("撤销失败，未写入", "Undo failed. Nothing written."),
        _ => ("未能保存", "Not saved."),
    }
}

impl Outcome {
    pub(super) fn problem(&self) -> bool {
        matches!(self, Self::Rejected(_) | Self::Changed | Self::Unknown)
    }

    pub(super) fn words(&self, lang: Lang, undo: bool) -> SharedString {
        say(match self {
            Self::Saved => ("已保存", "Saved"),
            Self::Same => ("没有变化", "No change"),
            Self::Undone => ("已撤销", "Undone"),
            Self::Rejected(error) => rejected(*error, undo),
            Self::Changed if undo => ("撤销后又有更改", "Changed again after undo."),
            Self::Changed => ("写入后又有更改", "Changed again after saving."),
            Self::Unknown if undo => ("已写入，未能确认撤销结果", "Undo written but unverified."),
            Self::Unknown => ("已写入，未能确认结果", "Written but unverified."),
        }, lang)
    }
}

fn name(side: Side, lang: Lang) -> SharedString {
    super::super::SIDES.into_iter().find(|(one, ..)| *one == side)
        .map(|(_, _, text)| say(text, lang)).unwrap_or_default()
}

impl Target {
    pub(super) fn label(&self, lang: Lang) -> SharedString {
        let field = match &self.change {
            Change::Card(dress) => dress.name(lang),
            Change::Field(key, _) => say(match key.as_ref() {
                "look/opacity" => ("底色浓度", "Background opacity"),
                "look/material" => ("材质", "Material"),
                "look/shade" => ("明暗", "Theme"),
                "look/base" => ("底色", "Background"),
                "look/ink" => ("文字颜色", "Text color"),
                "look/accent" => ("强调色", "Accent"),
                "look/accent_from_system" => ("跟随系统强调色", "System accent"),
                "look/fade_start" => ("从哪里开始", "Starts at"),
                "look/fade_end" => ("到哪里最淡", "Faintest at"),
                "look/fade_floor" => ("最淡处的浓度", "Strength at the faintest"),
                "look/fade_curve" => ("怎么过渡", "How it changes"),
                "look/fade_toward" => ("往哪边淡", "Direction"),
                "look/fade_color" => ("淡出处的颜色", "Color where it fades"),
                _ => ("渐透", "Fade"),
            }, lang),
        };
        let side = name(self.side, lang);
        if matches!(self.change, Change::Field(_, None)) {
            let follow = say(("跟随展开", "Follow Open"), lang);
            return format!("{side} · {field} · {follow}").into();
        }
        format!("{side} · {field}").into()
    }
}

impl FreshSettings {
    pub(in crate::fresh::themes) fn side_feedback(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let state = &self.appearance.sides;
        let lang = theme.lang;
        let current = state.messages.iter().find(|m| m.serial == self.changes);
        let step = self.side_step().filter(|_| !self.undo_keys(UndoOf::Dress, cx).is_empty());
        let mut lines = Vec::new();
        for action in state.pending.iter().filter(|p| p.stack == state.stack) {
            let verb = if action.undo() { Word::ThemeUndoing } else { Word::SavingSetting };
            let label = match &action.target.change {
                Change::Field(key, Some(app_kit::form::Value::Number(amount))) if key == "look/opacity" && !action.undo() => {
                    format!("{} · {amount}%", name(action.target.side, lang))
                }
                _ => name(action.target.side, lang).to_string(),
            };
            lines.push(format!("{label} · {}", verb.text(lang)));
        }
        if lines.is_empty() && let Some(message) = current.filter(|m| !m.outcome.problem() && !matches!(m.outcome, Outcome::Saved)) {
            lines.push(format!("{} · {}", name(message.side, lang), message.outcome.words(lang, message.undo)));
        }
        let mut problem = false;
        if pages::is_look(&self.at) {
            for item in state.messages.iter().filter(|m| m.outcome.problem()) {
                problem = true;
                lines.push(format!("{} · {}", name(item.side, lang), item.outcome.words(lang, item.undo)));
            }
        }
        if let Some(step) = step {
            let undo = say(("可撤销", "Undo"), lang);
            lines.push(format!("{undo} · {}", step.target.label(lang)));
        }
        if lines.is_empty() || self.theme_pending().is_some() || self.theme_notice().is_some() {
            return None;
        }
        let message: SharedString = lines.join("   /   ").into();
        let tone = if problem { Tone::Warn } else { Tone::Dim };
        let text = Text::plain("side-result", message.clone()).size(Size::S).paint(tone).lines(2);
        Some(crate::fresh::body::docked(div().id("side-status").role(Role::Status).aria_label(message)
            .w_full().min_w_0().child(text).into_any_element()))
    }
}
