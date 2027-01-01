use app_kit::Lang;
use gpui::SharedString;

use super::{Review, Setting, attention, field, keep::Problem, pending};
use crate::{AtLogin, SaveIssue, SaveOutcome, SaveTarget, Word, fresh::topics::wheel, spec::text};

pub(super) struct Summary {
    pub count: u64,
    pub waiting: u64,
    pub label: SharedString,
    pub extra: Option<SharedString>,
}

impl Review {
    pub(super) fn summary(&self, lang: Lang) -> Summary {
        let mut count = self.shown.omitted;
        let mut waiting = self.shown.omitted_pending;
        let mut listed = 0;
        let mut turning = 0;
        let mut docking = 0;
        let mut gestures = 0;
        let mut certain = count == 0;
        for entry in &self.shown.entries {
            match entry.outcome {
                None => {
                    waiting += 1;
                    if entry.gesture().is_some() {
                        listed += 1;
                        gestures += 1;
                    }
                    if entry.notice().is_some() {
                        listed += 1;
                    }
                    if entry.dock().is_some() {
                        listed += 1;
                        docking += 1;
                    }
                    if entry.turn().is_some() {
                        listed += 1;
                        turning += 1;
                    }
                }
                Some(outcome) if outcome.needs_attention() => {
                    count += 1;
                    certain &= outcome == SaveOutcome::NotWritten && !self.changed.contains(&entry.id.number());
                }
                _ => {}
            }
        }
        let only = self.shown.entries.iter().find(attention);
        let label = if count + waiting == 1 && let Some(entry) = only && let Some(change) = entry.gesture() {
            let state = entry.outcome.and_then(|_| entry.id.gesture_stage())
                .map_or_else(|| Word::SavingSetting.shared(lang), |stage| stage.status(lang));
            format!("{} #{} · {state}", change.field.title().text(lang), entry.id.number()).into()
        } else if count == 0 && waiting == 0 {
            text(lang, "已核对", "Review complete")
        } else if count == 0 && gestures == waiting {
            format!("{} · {waiting}", text(lang, "正在保存手势", "Saving gestures")).into()
        } else if count == 0 && turning == waiting {
            format!("{} · {waiting}", text(lang, "正在保存翻页设置", "Saving paging settings")).into()
        } else if count == 0 && docking == waiting {
            format!("{} · {waiting}", text(lang, "正在保存停靠位置", "Saving page positions")).into()
        } else if count == 0 && listed == waiting && turning == 0 && docking == 0 && gestures == 0 {
            format!("{} · {waiting}", text(lang, "正在保存通知设置", "Saving notification settings")).into()
        } else if count == 0 {
            format!("{} · {waiting}", text(lang, "正在处理", "Saving")).into()
        } else {
            let title = if certain && listed == 0 {
                text(lang, "查看未保存的更改", "Review unsaved changes")
            } else {
                text(lang, "查看待核对的更改", "Review changes")
            };
            format!("{title} · {}", count + listed).into()
        };
        let mut extra = Vec::new();
        if self.shown.omitted > 0 {
            let n = self.shown.omitted;
            extra.push(match lang {
                Lang::Zh => format!("另有 {n} 项未列出，请回到对应设置核对。"),
                Lang::En => format!("{n} more not listed. Check the settings directly."),
            });
        }
        if waiting > listed {
            let waiting = waiting - listed;
            extra.push(match lang {
                Lang::Zh => format!("{waiting} 项仍在处理，请稍候。"),
                Lang::En => format!("Still saving {waiting}. Please wait."),
            });
        }
        Summary { count, waiting, label, extra: (!extra.is_empty()).then(|| extra.join("  ").into()) }
    }

    pub(super) fn words(&self, entry: &SaveIssue, now: Option<Setting>, lang: Lang) -> Words {
        if let SaveTarget::PluginSwitch(location) | SaveTarget::PluginSetting(location)
            | SaveTarget::NoticeSource(location) = &entry.target
        {
            let mut title = Word::runtime(location.runtime()).shared(lang);
            if let Some(plugin) = location.plugin() {
                title = format!("{title} · {plugin}").into();
            }
            let values = match &entry.target {
                SaveTarget::PluginSwitch(_) => text(lang, "插件开关", "Plugin switch"),
                SaveTarget::NoticeSource(_) => text(lang, "通知来源", "Notification source"),
                _ => text(lang, "插件设置", "Plugin setting"),
            };
            let status = if entry.outcome == Some(SaveOutcome::NotWritten) {
                Word::NotApplied.shared(lang)
            } else {
                text(lang, "结果待核对", "Check the result")
            };
            let hint = text(lang, "请到对应插件核对。", "Check this plugin directly.");
            return Words { title, values, status, hint };
        }
        if let Some(key) = super::wheel_key(&entry.target) {
            let status = if entry.outcome == Some(SaveOutcome::NotWritten) {
                Word::NotApplied.shared(lang)
            } else {
                text(lang, "结果待核对", "Check the result")
            };
            return Words {
                title: wheel::title(key, lang),
                values: text(lang, "滚轮翻页设置", "Wheel paging setting"),
                status,
                hint: text(lang, "请到手势页核对。", "Check it on the gestures page."),
            };
        }
        let login = entry.target == SaveTarget::AtLogin;
        let proposed = if login {
            entry.id.login_choice().map(|on| Setting::Login(if on { AtLogin::On } else { AtLogin::Off }))
        } else {
            self.change(entry).map(|change| change.to)
        };
        let mut title = match entry.target {
            SaveTarget::AtLogin => Word::LoginFeedback,
            SaveTarget::Language { .. } => Word::AppLanguage,
            SaveTarget::IslandShown { .. } => Word::ShowFuyu,
            _ => Word::Settings,
        }.shared(lang);
        if login {
            let number = entry.id.number();
            title = match lang {
                Lang::Zh if entry.id.superseded() => format!("{title} #{number}（较早的请求）"),
                Lang::En if entry.id.superseded() => format!("{title} #{number} (earlier request)"),
                _ => format!("{title} #{number}"),
            }.into();
        } else if let Some(key) = field(&entry.target)
            && self.shown.entries.iter().filter(attention).any(|other| {
                other.id != entry.id && field(&other.target) == Some(key)
            })
        {
            title = format!("{title} #{}", entry.id.number()).into();
        }
        let current = now.map(|value| value.label().shared(lang)).unwrap_or_else(|| {
            if self.checking { Word::ReadingSetting.shared(lang) } else { text(lang, "未知", "Unknown") }
        });
        let values = if let Some(to) = proposed {
            let proposed = match to {
                Setting::Show(true) => Word::ShowIsland,
                Setting::Show(false) => Word::HideIsland,
                other => other.label(),
            }.text(lang);
            match lang {
                Lang::Zh if login => format!("当前「{current}」 · 当时选了「{proposed}」"),
                Lang::Zh if matches!(now, Some(Setting::Show(_))) => format!("{current}，你选了{proposed}"),
                Lang::Zh => format!("现在是{current}，你选了{proposed}"),
                Lang::En => format!("Now: {current}  ·  You chose: {proposed}"),
            }
        } else if login {
            match lang {
                Lang::Zh => format!("当前「{current}」 · 这次的选择未记录"),
                Lang::En => format!("Now: {current}  ·  No choice recorded for this request"),
            }
        } else {
            match lang {
                Lang::Zh => format!("当前为{current}，上次的选择未记录"),
                Lang::En => format!("Now: {current}  ·  Previous choice not recorded"),
            }
        };
        let warning = self.login_warning.as_ref()
            .filter(|(id, value, _)| *id == entry.id && *value == now)
            .map(|(_, _, word)| *word)
            .or(match now {
                Some(Setting::Login(AtLogin::Blocked)) if cfg!(target_os = "macos") => Some(Word::LoginPendingMac),
                Some(Setting::Login(AtLogin::Blocked)) => Some(Word::LoginPending),
                _ => None,
            });
        let saving = field(&entry.target).is_some_and(|key| pending(&self.shown, key));
        let problem = self.feedback.get(&entry.id.number()).filter(|_| !self.checking && !saving);
        let chosen = proposed.is_some_and(|to| Some(to) == now);
        let status = if self.checking {
            Word::ReadingSetting.shared(lang)
        } else if saving {
            Word::SavingSetting.shared(lang)
        } else if now.is_none() && matches!(problem, Some(Problem::Unread(_))) {
            text(lang, "无法核对", "Could not verify")
        } else if now.is_none() {
            text(lang, "请重新读取", "Reload to check")
        } else if let Some(word) = warning {
            match word {
                Word::LoginPendingMac => text(lang, "等待允许", "Awaiting approval"),
                Word::LoginPending => text(lang, "Windows 未启用", "Disabled by Windows"),
                Word::LoginFailed | Word::LoginFailedMac | Word::LoginPathLong | Word::LoginPathInvalid => Word::NotApplied.shared(lang),
                _ => word.shared(lang),
            }
        } else if now == Some(Setting::Login(AtLogin::Elsewhere)) {
            text(lang, "登录时打开另一份浮屿", "Another copy opens at login")
        } else if login && chosen {
            if matches!(problem, Some(Problem::Changed(_))) {
                text(lang, "当前值已变，与当时的选择一致", "Value changed and now matches")
            } else {
                text(lang, "当前值与选择一致", "Current value matches")
            }
        } else if chosen {
            text(lang, "已是你的选择，无需重试", "Already set as chosen. No retry needed.")
        } else if matches!(problem, Some(Problem::Changed(_))) {
            text(lang, "当前值已变", "Value changed")
        } else if self.changed.contains(&entry.id.number()) {
            if entry.outcome == Some(SaveOutcome::NotWritten) {
                text(lang, "未保存，请核对当前值", "Not saved. Check the current value.")
            } else {
                text(lang, "请核对当前值", "Check the current value")
            }
        } else if entry.outcome == Some(SaveOutcome::NotWritten) {
            Word::NotApplied.shared(lang)
        } else {
            text(lang, "结果待核对", "Check the result")
        };
        let hint = match entry.target {
            _ if matches!(problem, Some(Problem::ListChanged)) => {
                match lang {
                    Lang::Zh => format!("清单已更新。「{title}」未保留，请核对后再选。"),
                    Lang::En => format!("List changed. “{title}” wasn’t confirmed. Check and choose again."),
                }.into()
            }
            _ if saving => text(lang, "请等保存完成，再核对这一项。", "Wait for this save to finish before checking the value."),
            SaveTarget::AtLogin if chosen => {
                text(lang, "无法确认这次是否存上。核对后可选「保留当前值」。", "Save unconfirmed. If correct, choose Keep current value.")
            }
            _ if chosen => {
                text(lang, "核对无误后，可选「保留当前值」。", "If correct, choose Keep current value.")
            }
            SaveTarget::Language { .. } | SaveTarget::IslandShown { .. }
                if !self.checking && now.is_none() => {
                text(lang, "请重新读取，再核对当前值。", "Reload to check the current value.")
            }
            SaveTarget::Language { .. } | SaveTarget::IslandShown { .. }
                if matches!(problem, Some(Problem::Changed(_))) => {
                text(lang, "请核对新值。这次保留没有改动设置。", "Check the new value. No settings were changed.")
            }
            SaveTarget::AtLogin if let Some(word @ (Word::LoginPathLong | Word::LoginPathInvalid)) = warning => {
                word.shared(lang)
            }
            SaveTarget::Language { .. } if self.rows.len() > 1 => {
                text(lang, "切换语言会重启部分插件，可能中断运行。", "Switching restarts some plugins and may interrupt their work.")
            }
            SaveTarget::Language { .. } => Word::AppLanguageHelp.shared(lang),
            SaveTarget::IslandShown { .. } if cfg!(target_os = "macos") => {
                text(lang, "隐藏后浮屿仍在运行，可从菜单栏找回岛", "Fuyu keeps running. Restore the island from the menu bar")
            }
            SaveTarget::IslandShown { .. } => {
                text(lang, "隐藏后浮屿仍在运行，可从系统托盘找回岛", "Fuyu keeps running. Restore the island from the system tray")
            }
            SaveTarget::AtLogin if let Some(word @ (Word::LoginPendingMac | Word::LoginPending)) = warning => word.shared(lang),
            SaveTarget::AtLogin if cfg!(target_os = "macos") => {
                text(lang, "请在「系统设置」的「登录项」中核对浮屿。", "Check Fuyu in Login Items in System Settings.")
            }
            SaveTarget::AtLogin => {
                text(lang, "请在任务管理器的「启动应用」中核对浮屿。", "Check Fuyu under Startup apps in Task Manager.")
            }
            _ => text(lang, "请到对应设置核对。", "Check this setting directly."),
        };
        Words { title, values: values.into(), status, hint }
    }
}

pub(super) struct Words {
    pub title: SharedString,
    pub values: SharedString,
    pub status: SharedString,
    pub hint: SharedString,
}

pub(super) fn page_name(review: &Review, lang: Lang) -> SharedString {
    let number = review.start + 1;
    let total = review.rows.len();
    let end = total.min(review.start + super::PER_PAGE);
    let title = text(lang, "核对更改", "Review changes");
    if total > super::PER_PAGE {
        format!("{title} · {number}–{end} / {total}").into()
    } else {
        title
    }
}
