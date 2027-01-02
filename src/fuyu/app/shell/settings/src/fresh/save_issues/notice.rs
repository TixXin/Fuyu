use app_kit::Lang;
use app_shell_core::arbiter::notices::Mode;
use gpui::{Context, SharedString, Window};

use super::{
    FreshSettings, Known, Review, SaveId, SaveSnapshot, SaveTarget, SaveWindow,
    copy::Words, field, pending, refresh::Refresh,
};
use crate::{
    NoticeAction, NoticeChange, NoticeCompletion, NoticeReceipt, NoticeRecord, NoticeSaveError,
    NoticeSeconds, NoticeValue, SaveIssue, SaveOutcome, Word,
    fresh::{notices, pages}, pages::NOTICES, spec::text,
};

pub(super) fn key(target: &SaveTarget) -> Option<&'static str> {
    match target {
        SaveTarget::NoticePaused => Some(notices::PAUSED),
        SaveTarget::NoticeMode => Some(notices::MODE),
        SaveTarget::NoticeSeconds => Some(notices::SECONDS),
        _ => None,
    }
}

impl Review {
    pub(in crate::fresh) fn notice_owner(&self) -> &SaveWindow {
        &self.owner
    }

    pub(in crate::fresh) fn owns_notice(&self, id: &SaveId, name: &str) -> bool {
        id.window() == self.owner.generation()
            && self.log.view().entries.iter().any(|entry| entry.id == *id && key(&entry.target) == Some(name))
            && !id.superseded()
    }

    pub(super) fn refresh_with_notices(
        &self, shown: &SaveSnapshot, completed: u64, reload: u64, page: &str,
    ) -> Refresh {
        let regular = self.refresh(shown, completed, reload);
        if completed <= self.completed {
            return regular;
        }
        let mut has_notice = false;
        let mut other = false;
        for entry in shown.entries.iter().chain(&self.shown.entries) {
            let Some((revision, outcome)) = entry.id.completion() else { continue };
            if revision <= self.completed || revision > completed {
                continue;
            }
            if entry.id.notice_completion().is_some() {
                has_notice = true;
                let incoming = entry.id.window() != self.owner.generation() && !entry.id.superseded();
                if outcome != SaveOutcome::Cancelled && (self.open || incoming && pages::is_notices(page)) {
                    return Refresh::All;
                }
            } else {
                if field(&entry.target).is_none() && matches!(regular, Refresh::All) {
                    return regular;
                }
                other = true;
            }
        }
        if !has_notice {
            regular
        } else if other || self.refreshing.is_some() {
            Refresh::General
        } else {
            Refresh::None
        }
    }

    pub(super) fn notice_ready(&self, entry: &SaveIssue) -> bool {
        let Some(name) = key(&entry.target) else { return false };
        !self.checking && entry.outcome.is_some_and(SaveOutcome::needs_attention)
            && !pending(&self.shown, name)
            && self.log.notice_shown(&self.shown, &entry.id).is_some()
    }

    pub(super) fn notice_words(&self, entry: &SaveIssue, record: NoticeRecord, known: &Known, lang: Lang) -> Words {
        let raw = known.notices.notice_values();
        let pause = |on| (if on { Word::NoticeSuspended } else { Word::NoticeActive }).text(lang).to_owned();
        let style = |mode| notices::Snapshot::mode_name(mode).text(lang).to_owned();
        let duration = |n| format!("{n}{}", Word::NoticeSeconds.text(lang));
        let (item, original, proposed, current) = match record.change {
            NoticeChange::Paused { original, proposed } => (
                Word::NoticePause.shared(lang), value(original, pause, lang), pause(proposed),
                value(raw.map_or(NoticeValue::Unreadable, |s| s.paused()), pause, lang),
            ),
            NoticeChange::Mode { original, proposed } => (
                text(lang, "默认提醒方式", "Default alert style"), value(original, style, lang), style(proposed),
                value(raw.map_or(NoticeValue::Unreadable, |s| s.mode()), style, lang),
            ),
            NoticeChange::Seconds { original, proposed, .. } => (
                text(lang, "提醒停留时间", "Alert duration"), seconds(original, lang), duration(proposed),
                seconds(raw.map_or(NoticeSeconds::Unreadable, |s| s.panel_seconds()), lang),
            ),
        };
        let action = match record.action {
            NoticeAction::Change => None,
            NoticeAction::Undo => Some(Word::UndoSetting.shared(lang)),
            NoticeAction::RetryChange => Some(Word::RetrySetting.shared(lang)),
            NoticeAction::RetryUndo => Some(Word::RetryUndo.shared(lang)),
            NoticeAction::ConfirmChange => Some(text(lang, "确认修改", "Confirmed change")),
            NoticeAction::ConfirmUndo => Some(text(lang, "确认撤销", "Confirmed undo")),
        };
        let mut title = format!("{item} #{}", entry.id.number());
        if let Some(action) = action {
            title.push_str(&format!(" · {action}"));
        }
        if entry.id.superseded() {
            title.push_str(&text(lang, "（较早的请求）", " (earlier request)"));
        }
        let current = if self.checking { Word::ReadingSetting.text(lang).to_owned() } else { current };
        let values = match lang {
            Lang::Zh => format!("原值 {original} · 当时选了 {proposed} · 最近读取 {current}"),
            Lang::En => format!("Was {original} · Chose {proposed} · Last read {current}"),
        };
        let hint = if record.completion.is_none() || key(&entry.target).is_some_and(|key| pending(&self.shown, key)) {
            text(lang, "请等保存结束再核对。", "Wait for saving to finish.")
        } else if self.checking {
            Word::ReadingSetting.shared(lang)
        } else if let NoticeChange::Seconds { mode, .. } = record.change
            && let Some(now @ (NoticeValue::Stored(_) | NoticeValue::Defaulted(_))) = raw.map(|s| s.mode())
            && now != NoticeValue::Stored(Mode::Panel)
        {
            let before = value(mode, style, lang);
            let now = value(now, style, lang);
            match lang {
                Lang::Zh => format!("{before} → {now}。停留时间已隐藏，可去核对提醒方式。"),
                Lang::En => format!("{before} → {now}. Check the alert style in settings."),
            }.into()
        } else {
            text(lang, "可重新读取。点「已阅」只移除这条记录。", "Reload to check. “Mark as read” clears only this record.")
        };
        Words { title: title.into(), values: values.into(), status: status(record.completion, lang), hint }
    }
}

fn status(completion: Option<NoticeCompletion>, lang: Lang) -> SharedString {
    match completion {
        None => Word::SavingSetting.shared(lang),
        Some(NoticeCompletion::Checked { receipt, latest }) => match receipt {
            NoticeReceipt::Rejected(_) => text(lang, "写入前被拒绝", "Save rejected"),
            NoticeReceipt::Written(first) if [first, latest].contains(&Err(NoticeSaveError::Conflict)) => {
                text(lang, "写入后有改动", "Changed after saving")
            }
            NoticeReceipt::Written(Ok(())) if latest.is_ok() => text(lang, "当时已保存", "Saved at the time"),
            NoticeReceipt::Written(_) => Word::NoticeUnverified.shared(lang),
            NoticeReceipt::Unchanged => text(lang, "当时已是所选值，未写入", "Already set at the time"),
            NoticeReceipt::Unknown(_) => Word::NoticeSaveUnknown.shared(lang),
        },
        Some(NoticeCompletion::Abandoned) => Word::NoticeSaveUnknown.shared(lang),
        Some(NoticeCompletion::Cancelled) => Word::NoticeNotWritten.shared(lang),
    }
}

fn value<T>(reading: NoticeValue<T>, label: impl FnOnce(T) -> String, lang: Lang) -> String {
    match reading {
        NoticeValue::Stored(v) => label(v),
        NoticeValue::Defaulted(v) => match lang {
            Lang::Zh => format!("{}（默认）", label(v)),
            Lang::En => format!("{} (default)", label(v)),
        },
        NoticeValue::Invalid => text(lang, "无效", "Invalid").to_string(),
        NoticeValue::Unreadable => text(lang, "读不到", "Unreadable").to_string(),
    }
}

fn seconds(reading: NoticeSeconds, lang: Lang) -> String {
    let reading = match reading {
        NoticeSeconds::Stored(n) => NoticeValue::Stored(n),
        NoticeSeconds::Defaulted(n) => NoticeValue::Defaulted(n),
        NoticeSeconds::Invalid => return text(lang, "无效（限 3–10 秒）", "Invalid (3–10 s only)").to_string(),
        NoticeSeconds::Unreadable => NoticeValue::Unreadable,
    };
    value(reading, |n| format!("{n}{}", Word::NoticeSeconds.text(lang)), lang)
}

impl FreshSettings {
    pub(super) fn locate_notice_setting(&mut self, name: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_review(cx);
        self.go(NOTICES.into(), window, cx);
        let row = if name == notices::SECONDS && !self.rows.iter().any(|row| row == name) {
            notices::MODE
        } else {
            name
        };
        self.expect_locate_focus(window, cx);
        self.arm_locate_focus(row.into());
        let scroll = self.scroll.clone();
        self.form.update(cx, |form, cx| form.point(row, Some(scroll), cx));
    }
}
