use serde::Serialize;

use super::fullscreen::ForegroundFullscreen;

pub const FOREGROUND_APP_CHANGED_EVENT: &str = "foreground-app-changed";
pub const RECENT_LIMIT: usize = 12;

const SHELL_PROCESSES: [&str; 8] = [
    "explorer.exe",
    "searchhost.exe",
    "searchapp.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "applicationframehost.exe",
    "lockapp.exe",
    "textinputhost.exe",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundApp {
    pub process: String,
    pub name: String,
    pub on_island_monitor: bool,
    pub maximized: bool,
    pub is_browser: bool,
}

impl ForegroundApp {
    pub fn fills_its_screen(&self, fullscreen: ForegroundFullscreen) -> bool {
        self.maximized || (fullscreen.active && fullscreen.on_island_monitor == self.on_island_monitor)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentApp {
    pub process: String,
    pub name: String,
}

pub fn file_name(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).next()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

pub fn stem(process: &str) -> String {
    let lower = process.to_ascii_lowercase();
    if lower.ends_with(".exe") {
        process[..process.len() - 4].to_string()
    } else {
        process.to_string()
    }
}

pub fn is_shell(process: &str) -> bool {
    SHELL_PROCESSES.iter().any(|shell| shell.eq_ignore_ascii_case(process))
}

pub fn remember(recent: &mut Vec<RecentApp>, app: RecentApp) {
    if is_shell(&app.process) {
        return;
    }
    recent.retain(|item| !item.process.eq_ignore_ascii_case(&app.process));
    recent.insert(0, app);
    recent.truncate(RECENT_LIMIT);
}

pub fn running(apps: impl IntoIterator<Item = RecentApp>) -> Vec<RecentApp> {
    let mut list: Vec<RecentApp> = Vec::new();
    for app in apps {
        if !is_shell(&app.process) && !list.iter().any(|item| item.process.eq_ignore_ascii_case(&app.process)) {
            list.push(app);
        }
    }
    list
}

pub fn update_same_window(current: &mut Option<ForegroundApp>, maximized: bool, on_island_monitor: bool) -> bool {
    let Some(app) = current.as_mut() else {
        return false;
    };
    if app.maximized == maximized && app.on_island_monitor == on_island_monitor {
        return false;
    }
    app.maximized = maximized;
    app.on_island_monitor = on_island_monitor;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recent(process: &str) -> RecentApp {
        RecentApp { process: process.to_string(), name: stem(process) }
    }

    #[test]
    fn recent_apps_keep_the_latest_first_once_each_and_skip_the_shell() {
        let mut list = Vec::new();
        remember(&mut list, recent("Steam.exe"));
        remember(&mut list, recent("cs2.exe"));
        remember(&mut list, recent("steam.exe"));
        remember(&mut list, recent("explorer.exe"));
        assert_eq!(list.iter().map(|item| item.process.as_str()).collect::<Vec<_>>(), ["steam.exe", "cs2.exe"]);
        for index in 0..20 {
            remember(&mut list, recent(&format!("app{index}.exe")));
        }
        assert_eq!(list.len(), RECENT_LIMIT);
        assert_eq!(list[0].process, "app19.exe");
    }

    #[test]
    fn running_apps_are_listed_once_each_without_the_shell() {
        let list = running(["player.exe", "explorer.exe", "Player.exe", "ApplicationFrameHost.exe", "notes.exe"].map(recent));
        assert_eq!(list.iter().map(|item| item.process.as_str()).collect::<Vec<_>>(), ["player.exe", "notes.exe"]);
    }

    #[test]
    fn names_come_from_the_file_name_without_exe() {
        assert_eq!(file_name("C:\\Games\\VALORANT\\Valorant-Win64-Shipping.exe").as_deref(), Some("Valorant-Win64-Shipping.exe"));
        assert_eq!(file_name("/Applications/Steam.app/Contents/MacOS/steam_osx").as_deref(), Some("steam_osx"));
        assert_eq!(stem("Valorant-Win64-Shipping.EXE"), "Valorant-Win64-Shipping");
        assert_eq!(stem("Steam"), "Steam");
    }

    #[test]
    fn an_app_fills_its_screen_when_maximized_or_full_screen_on_the_same_side() {
        let app = |maximized, on_island_monitor| ForegroundApp {
            process: "slides.exe".to_string(),
            name: "Slides".to_string(),
            on_island_monitor,
            maximized,
            is_browser: false,
        };
        let full = |on_island_monitor| ForegroundFullscreen { active: true, on_island_monitor };
        let none = ForegroundFullscreen::default();
        assert!(!app(false, true).fills_its_screen(none));
        assert!(!app(false, false).fills_its_screen(none));
        assert!(app(true, true).fills_its_screen(none));
        assert!(app(false, true).fills_its_screen(full(true)));
        assert!(app(false, false).fills_its_screen(full(false)));
        assert!(!app(false, true).fills_its_screen(full(false)), "a video on the other screen is not this window");
        assert!(!app(false, false).fills_its_screen(full(true)));
    }

    #[test]
    fn same_window_updates_only_when_maximized_or_monitor_changes() {
        let mut current = Some(ForegroundApp {
            process: "chrome.exe".to_string(),
            name: "Google Chrome".to_string(),
            on_island_monitor: true,
            maximized: false,
            is_browser: true,
        });
        assert!(!update_same_window(&mut current, false, true));
        assert!(update_same_window(&mut current, true, true));
        assert_eq!(current.as_ref().map(|app| app.maximized), Some(true));
        assert!(update_same_window(&mut current, true, false));
        assert_eq!(current.as_ref().map(|app| app.on_island_monitor), Some(false));
        let mut empty = None;
        assert!(!update_same_window(&mut empty, true, true));
    }
}
