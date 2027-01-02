pub const BACKUP_KEYS: [&str; 44] = [
    "fuyu-actions",
    "fuyu-agent-approval",
    "fuyu-agent-push",
    "fuyu-agent-session-filters",
    "fuyu-agent-sounds",
    "fuyu-battery-prefs",
    "fuyu-break-reminders",
    "fuyu-calendar-prefs",
    "fuyu-clock-prefs",
    "fuyu-collapsed-items",
    "fuyu-collapsed-text",
    "fuyu-custom-panels",
    "fuyu-daily-widgets",
    "fuyu-desktop-widgets",
    "fuyu-island-pages",
    "fuyu-locale",
    "fuyu-lyrics-offsets",
    "fuyu-lyrics-source-offsets",
    "fuyu-market-plugins",
    "fuyu-music-sources",
    "fuyu-official-reset-feed",
    "fuyu-page-icons",
    "fuyu-plugin-notice-mutes",
    "fuyu-plugin-storage",
    "fuyu-qq-mail-remote-images",
    "fuyu-qq-mail-settings",
    "fuyu-qq-notifications-enabled",
    "fuyu-save-directory",
    "fuyu-screenshot-annotation",
    "fuyu-screenshot-settings",
    "fuyu-setting-presets",
    "fuyu-settings",
    "fuyu-shell-integration",
    "fuyu-side-docks",
    "fuyu-todo-prefs",
    "fuyu-translation-settings",
    "fuyu-tray-menu-layout",
    "fuyu-update-preferences",
    "fuyu-voice-input",
    "fuyu-wechat-expose-ui",
    "fuyu-wechat-hide-taskbar-button",
    "fuyu-wechat-reminders-enabled",
    "fuyu-wechat-watch-allow-mentions",
    "fuyu-wechat-watch-contacts",
];

pub const UPDATE_CHANNEL: &str = "fuyu-update-channel";

pub const ONE_TIME_KEYS: [&str; 13] = [
    "fuyu-settings-focus",
    "fuyu-translation-handoff",
    "fuyu-position-reset",
    "fuyu-panel-preview",
    "fuyu-onboarding-demo",
    "fuyu-onboarding-director",
    "fuyu-onboarding-mode",
    "fuyu-onboarding-welcome",
    "fuyu-caps-lock-demo",
    "fuyu-todo-project-edit",
    "fuyu-calendar-refresh-at",
    "fuyu-rollback-started",
    "fuyu-community-copy",
];

pub fn kept_in_settings(key: &str) -> bool {
    key == UPDATE_CHANNEL || BACKUP_KEYS.contains(&key)
}

pub fn kept_in_backup(key: &str) -> bool {
    key.starts_with("fuyu-") && !ONE_TIME_KEYS.contains(&key)
}
