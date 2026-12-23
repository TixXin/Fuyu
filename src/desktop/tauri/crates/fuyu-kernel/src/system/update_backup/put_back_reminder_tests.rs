use super::put_back_reminder;
use crate::{
    locale::Locale,
    reminders::ReminderAction,
    settings_file::newer_values::PutBack,
    system::update::prefs::{decide_reminder_action, reminder_action_label, ReminderEffect},
};

#[test]
fn only_what_was_put_back_is_named() {
    assert_eq!(put_back_reminder(&PutBack::default(), Locale::Chinese), None);
    let all = PutBack { no_screenshot_history: true, title_only: true, presets: vec!["p1".into(), "p2".into()], widgets: vec!["w1".into()], not_fullscreen_apps: vec!["a.exe".into(), "b.exe".into(), "c.exe".into()], plugin_engines: vec!["provider".into()], tuck_choices: true };
    let told = put_back_reminder(&all, Locale::Chinese).expect("a reminder");
    assert_eq!(told.detail.as_deref(), Some("截图历史「不保留」、推送「只推标题」、2 个外观方案、1 张桌面卡片的样式、「不当全屏」名单里的 3 个应用、翻译用的插件引擎、贴边隐藏里指定的软件什么时候收。翻译已换回原来的引擎，想用别的去「设置 › AI 服务」改。用旧版本时存下的截图还在，要不要删由你定。想继续保留，可以在截图设置里改。"));
    assert!(told.completable);
    assert_eq!(decide_reminder_action(&told.id, ReminderAction::Complete), ReminderEffect::OpenScreenshotHistory);
    assert_eq!(decide_reminder_action(&told.id, ReminderAction::Dismiss), ReminderEffect::None);
    assert_eq!(reminder_action_label(&told.id, Locale::Chinese), Some("清理旧截图"));

    assert_eq!(reminder_action_label(&told.id, Locale::English), Some("Clean up screenshots"));

    let one = PutBack { plugin_engines: vec!["models".into()], ..PutBack::default() };
    assert_eq!(put_back_reminder(&one, Locale::Chinese).expect("a reminder").detail.as_deref(), Some("插件翻译引擎的设置。"));
    let one = PutBack { plugin_engines: vec!["provider".into()], ..PutBack::default() };
    let told = put_back_reminder(&one, Locale::English).expect("a reminder");
    assert_eq!(told.detail.as_deref(), Some("the plugin engine used to translate. Translation uses your earlier engine again. To use another, change it in Settings › AI services."));
    let one = PutBack { presets: vec!["p1".into()], ..PutBack::default() };
    let told = put_back_reminder(&one, Locale::English).expect("a reminder");
    assert_eq!(told.detail.as_deref(), Some("1 appearance preset."));
    assert!(!told.completable, "there is no page to open");
    assert_eq!(decide_reminder_action(&told.id, ReminderAction::Complete), ReminderEffect::None);
}
