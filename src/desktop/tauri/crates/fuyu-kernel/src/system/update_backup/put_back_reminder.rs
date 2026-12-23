use crate::{
    locale::Locale,
    reminders::{Reminder, ReminderIcon},
    settings_file::newer_values::PutBack,
    system::update::prefs::{reminder_id, PUT_BACK, PUT_BACK_SCREENSHOTS},
};

const REMINDER_SOURCE: &str = "updater";

fn counted(count: usize, one: &str, many: &str) -> Option<String> {
    match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {many}")),
    }
}

pub fn put_back_reminder(done: &PutBack, locale: Locale) -> Option<Reminder> {
    if done.is_empty() {
        return None;
    }
    let engines = !done.plugin_engines.is_empty();
    let (title, parts, engine, screenshots) = match locale {
        Locale::Chinese => (
            "改回了旧版本丢掉的设置",
            [
                done.no_screenshot_history.then(|| "截图历史「不保留」".to_owned()),
                done.title_only.then(|| "推送「只推标题」".to_owned()),
                (!done.presets.is_empty()).then(|| format!("{} 个外观方案", done.presets.len())),
                (!done.widgets.is_empty()).then(|| format!("{} 张桌面卡片的样式", done.widgets.len())),
                (!done.not_fullscreen_apps.is_empty()).then(|| format!("「不当全屏」名单里的 {} 个应用", done.not_fullscreen_apps.len())),
                engines.then(|| if done.translation_engine() { "翻译用的插件引擎" } else { "插件翻译引擎的设置" }.to_owned()),
                done.tuck_choices.then(|| "贴边隐藏里指定的软件什么时候收".to_owned()),
            ],
            "翻译已换回原来的引擎，想用别的去「设置 › AI 服务」改。",
            "用旧版本时存下的截图还在，要不要删由你定。想继续保留，可以在截图设置里改。",
        ),
        Locale::English => (
            "Put back settings the older version dropped",
            [
                done.no_screenshot_history.then(|| "no screenshot history".to_owned()),
                done.title_only.then(|| "titles-only pushes".to_owned()),
                counted(done.presets.len(), "appearance preset", "appearance presets"),
                counted(done.widgets.len(), "desktop widget style", "desktop widget styles"),
                counted(done.not_fullscreen_apps.len(), "app on the Not full screen list", "apps on the Not full screen list"),
                engines.then(|| if done.translation_engine() { "the plugin engine used to translate" } else { "plugin translation engine settings" }.to_owned()),
                done.tuck_choices.then(|| "when chosen apps tuck the island".to_owned()),
            ],
            "Translation uses your earlier engine again. To use another, change it in Settings › AI services. ",
            "Screenshots kept by the older version are still there; you decide whether to delete them. To keep a history, change it in the screenshot settings.",
        ),
    };
    let (separator, end) = match locale {
        Locale::Chinese => ("、", "。"),
        Locale::English => (", ", ". "),
    };
    let mut detail = parts.into_iter().flatten().collect::<Vec<_>>().join(separator) + end;
    if done.translation_engine() {
        detail.push_str(engine);
    }
    if done.no_screenshot_history {
        detail.push_str(screenshots);
    }
    Some(Reminder {
        id: reminder_id(if done.no_screenshot_history { PUT_BACK_SCREENSHOTS } else { PUT_BACK }),
        source: REMINDER_SOURCE.to_owned(),
        icon: ReminderIcon::Bell,
        title: title.to_owned(),
        detail: Some(detail.trim_end().to_owned()),
        snoozable: false,
        completable: done.no_screenshot_history,
        owner_snoozes: false,
    })
}

#[cfg(test)]
#[path = "put_back_reminder_tests.rs"]
mod tests;
