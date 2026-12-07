use std::sync::{Mutex, PoisonError};

use tauri::{
    menu::{ContextMenu, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager, Wry,
};

use crate::{island, settings_window};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrayLanguage {
    Chinese,
    English,
}

impl TrayLanguage {
    pub(crate) fn from_locale(locale: &str) -> Self {
        if locale.to_ascii_lowercase().starts_with("en") {
            Self::English
        } else {
            Self::Chinese
        }
    }
}

pub(crate) fn labels(language: TrayLanguage, island_visible: bool) -> [&'static str; 3] {
    match (language, island_visible) {
        (TrayLanguage::Chinese, true) => ["隐藏岛屿", "设置", "退出"],
        (TrayLanguage::Chinese, false) => ["显示岛屿", "设置", "退出"],
        (TrayLanguage::English, true) => ["Hide Island", "Settings", "Quit"],
        (TrayLanguage::English, false) => ["Show Island", "Settings", "Quit"],
    }
}

#[cfg(any(windows, test))]
pub(crate) fn compat_restart_label(language: TrayLanguage) -> &'static str {
    match language {
        TrayLanguage::Chinese => "兼容渲染重启",
        TrayLanguage::English => "Restart (Compat Render)",
    }
}

pub(crate) fn tooltip(language: TrayLanguage, development: bool) -> &'static str {
    match (development, language) {
        (false, _) => "Fuyu",
        (true, TrayLanguage::Chinese) => "Fuyu 开发版",
        (true, TrayLanguage::English) => "Fuyu Dev",
    }
}

pub(crate) const TRAY_ID: &str = "main";
const COMMAND_PREFIX: &str = "tray-command:";

struct TrayMenu {
    menu: Menu<Wry>,
    toggle: MenuItem<Wry>,
    settings: MenuItem<Wry>,
    #[cfg(windows)]
    compat_restart: MenuItem<Wry>,
    quit: MenuItem<Wry>,
    shown: Mutex<(TrayLanguage, bool)>,
    commands: Mutex<Vec<MenuItem<Wry>>>,
    command_line: PredefinedMenuItem<Wry>,
}

pub(crate) fn current_language(app: &AppHandle) -> TrayLanguage {
    app.try_state::<TrayMenu>().map(|menu| menu.shown.lock().unwrap_or_else(PoisonError::into_inner).0).unwrap_or(TrayLanguage::Chinese)
}

pub(crate) fn island_visible(app: &AppHandle) -> bool {
    island::main_window(app)
        .and_then(|window| window.is_visible().map_err(|error| error.to_string()))
        .unwrap_or(true)
}

fn next_shown_state(
    current: (TrayLanguage, bool),
    language: Option<TrayLanguage>,
    island_visible: bool,
) -> Option<(TrayLanguage, bool)> {
    let next = (language.unwrap_or(current.0), island_visible);
    (current != next).then_some(next)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToggleStep {
    Hide,
    ShowFocused,
    ShowWithoutFocus,
}

fn plan_toggle(island_visible: bool, from_card: bool) -> ToggleStep {
    match (island_visible, from_card) {
        (true, _) => ToggleStep::Hide,
        (false, false) => ToggleStep::ShowFocused,
        (false, true) => ToggleStep::ShowWithoutFocus,
    }
}

fn refresh(app: &AppHandle, language: Option<TrayLanguage>) {
    crate::tray_menu::push_state(app);
    let Some(menu) = app.try_state::<TrayMenu>() else { return };
    let visible = island_visible(app);
    let mut shown = menu.shown.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(next) = next_shown_state(*shown, language, visible) else {
        return;
    };
    let [toggle, settings, quit] = labels(next.0, next.1);
    let _ = menu.toggle.set_text(toggle);
    let _ = menu.settings.set_text(settings);
    #[cfg(windows)]
    let _ = menu.compat_restart.set_text(compat_restart_label(next.0));
    let _ = menu.quit.set_text(quit);
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(tooltip(next.0, crate::dev_lane::lane().is_some())));
    }
    *shown = next;
}

pub(crate) fn refresh_now(app: &AppHandle) {
    refresh(app, None);
}

fn run_toggle(app: &AppHandle, from_card: bool) {
    let result = match plan_toggle(island_visible(app), from_card) {
        ToggleStep::Hide => {
            island::hide_island(app);
            Ok(())
        }
        ToggleStep::ShowFocused => island::show_island(app),
        ToggleStep::ShowWithoutFocus => island::show_island_without_focus(app),
    };
    if result.is_err() {
        refresh(app, None);
    }
}

pub(crate) fn toggle_island(app: &AppHandle) {
    run_toggle(app, false);
}

pub(crate) fn toggle_island_from_card(app: &AppHandle) {
    run_toggle(app, true);
}

pub(crate) fn set_native_commands(app: &AppHandle, commands: &[crate::tray_menu::commands::TrayCommand]) {
    let Some(menu) = app.try_state::<TrayMenu>() else { return };
    let mut shown = menu.commands.lock().unwrap_or_else(PoisonError::into_inner);
    for item in shown.drain(..) {
        let _ = menu.menu.remove(&item);
    }
    let _ = menu.menu.remove(&menu.command_line);
    for command in commands {
        let added = MenuItem::with_id(app, format!("{COMMAND_PREFIX}{}", command.id), &command.name, true, None::<&str>)
            .and_then(|item| menu.menu.insert(&item, shown.len()).map(|()| item));
        match added {
            Ok(item) => shown.push(item),
            Err(error) => eprintln!("failed to list a plugin command in the native tray menu: {error}"),
        }
    }
    if !shown.is_empty() {
        if let Err(error) = menu.menu.insert(&menu.command_line, shown.len()) {
            eprintln!("failed to separate plugin commands in the native tray menu: {error}");
        }
    }
}

pub(crate) fn pop_up_native_menu(app: &AppHandle) {
    let Some(menu) = app.try_state::<TrayMenu>() else { return };
    let Ok(window) = island::main_window(app) else { return };
    if let Err(error) = menu.menu.popup(window.as_ref().window()) {
        eprintln!("failed to show the tray menu: {error}");
    }
}

#[tauri::command]
pub fn set_tray_language(app: AppHandle, locale: String) {
    crate::plugin_kernel::set_locale(&locale);
    let language = TrayLanguage::from_locale(&locale);
    #[cfg(target_os = "macos")]
    crate::app_identity::set_language(&app, language);
    refresh(&app, Some(language));
}

#[tauri::command]
pub fn set_tray_mark(app: AppHandle, alpha: Option<Vec<u8>>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let image = match alpha.as_deref() {
            Some(alpha) => crate::tray_mark::from_alpha(alpha)
                .ok_or_else(|| format!("The menu bar icon must be {} by {} pixels.", crate::tray_mark::WIDTH, crate::tray_mark::HEIGHT))?,
            None => crate::tray_mark::image(),
        };
        if let Some(tray) = app.tray_by_id(TRAY_ID) {
            tray.set_icon_with_as_template(Some(image), true).map_err(|error| error.to_string())?;
        }
        let kept = crate::home_dir::fuyu_home(app.path())
            .map_err(|error| error.to_string())
            .and_then(|dir| crate::tray_mark::remember(&dir, alpha.as_deref()).map_err(|error| error.to_string()));
        if let Err(error) = kept {
            eprintln!("failed to keep the menu bar icon for the next start: {error}");
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, alpha);
    Ok(())
}

pub(crate) fn build_tray(app: &App) -> tauri::Result<()> {
    let [toggle_text, settings_text, quit_text] = labels(TrayLanguage::Chinese, true);
    let toggle = MenuItem::with_id(app, "toggle", toggle_text, true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", settings_text, true, None::<&str>)?;
    #[cfg(windows)]
    let compat_restart = MenuItem::with_id(app, "compat_restart", compat_restart_label(TrayLanguage::Chinese), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit_text, true, None::<&str>)?;
    let command_line = PredefinedMenuItem::separator(app)?;
    #[cfg(windows)]
    let menu = Menu::with_items(app, &[&toggle, &settings, &compat_restart, &quit])?;
    #[cfg(not(windows))]
    let menu = Menu::with_items(app, &[&toggle, &settings, &quit])?;
    app.manage(TrayMenu {
        menu,
        toggle,
        settings,
        #[cfg(windows)]
        compat_restart,
        quit,
        shown: Mutex::new((TrayLanguage::Chinese, true)),
        commands: Mutex::new(Vec::new()),
        command_line,
    });

    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(tooltip(TrayLanguage::Chinese, crate::dev_lane::lane().is_some()))
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => toggle_island(app),
            "settings" => {
                if let Err(error) = settings_window::open(app) {
                    eprintln!("failed to open settings window: {error}");
                }
            }
            #[cfg(windows)]
            "compat_restart" => crate::webview_gpu::enable_manual_warp_and_restart(app),
            "quit" => {
                settings_window::remember_bounds(app);
                app.exit(0);
            }
            other => {
                if let Some(id) = other.strip_prefix(COMMAND_PREFIX) {
                    crate::tray_menu::commands::run(app, id);
                }
            }
        })
        .on_tray_icon_event(|tray, event| match event {
            TrayIconEvent::Enter { .. } | TrayIconEvent::Move { .. } => refresh(tray.app_handle(), None),
            TrayIconEvent::Click { button: MouseButton::Left | MouseButton::Right, button_state: MouseButtonState::Up, rect, .. } => {
                refresh(tray.app_handle(), None);
                crate::tray_menu::toggle(tray.app_handle(), Some(&rect));
            }
            _ => {}
        });

    #[cfg(target_os = "macos")]
    {
        let mark = crate::home_dir::fuyu_home(app.path())
            .ok()
            .and_then(|dir| crate::tray_mark::saved(&dir))
            .unwrap_or_else(crate::tray_mark::image);
        tray = tray.icon(mark).icon_as_template(true);
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }

    tray.build(app)?;
    crate::tray_visibility::apply_saved(app.handle());
    Ok(())
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::tray::set_tray_language,
            crate::tray::set_tray_mark,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests {
    use super::{labels, next_shown_state, plan_toggle, ToggleStep, TrayLanguage};

    #[test]
    fn the_menu_follows_the_language_and_names_what_the_toggle_will_do() {
        assert_eq!(TrayLanguage::from_locale("en"), TrayLanguage::English);
        assert_eq!(TrayLanguage::from_locale("en-US"), TrayLanguage::English);
        assert_eq!(TrayLanguage::from_locale("zh-CN"), TrayLanguage::Chinese);
        assert_eq!(TrayLanguage::from_locale("ja"), TrayLanguage::Chinese);
        assert_eq!(labels(TrayLanguage::Chinese, false), ["显示岛屿", "设置", "退出"]);
        assert_eq!(labels(TrayLanguage::Chinese, true)[0], "隐藏岛屿");
        assert_eq!(labels(TrayLanguage::English, false), ["Show Island", "Settings", "Quit"]);
        assert_eq!(labels(TrayLanguage::English, true)[0], "Hide Island");
        assert_eq!(super::compat_restart_label(TrayLanguage::Chinese), "兼容渲染重启");
        assert_eq!(super::compat_restart_label(TrayLanguage::English), "Restart (Compat Render)");
    }

    #[test]
    fn only_a_development_build_says_so_in_the_tooltip() {
        assert_eq!(super::tooltip(TrayLanguage::Chinese, false), "Fuyu");
        assert_eq!(super::tooltip(TrayLanguage::English, false), "Fuyu");
        assert_eq!(super::tooltip(TrayLanguage::Chinese, true), "Fuyu 开发版");
        assert_eq!(super::tooltip(TrayLanguage::English, true), "Fuyu Dev");
    }

    #[test]
    fn tray_refresh_preserves_language_and_skips_unchanged_state() {
        assert_eq!(
            next_shown_state((TrayLanguage::English, true), None, true),
            None,
        );
        assert_eq!(
            next_shown_state((TrayLanguage::English, true), None, false),
            Some((TrayLanguage::English, false)),
        );
        assert_eq!(
            next_shown_state((TrayLanguage::Chinese, false), Some(TrayLanguage::English), false),
            Some((TrayLanguage::English, false)),
        );
    }

    #[test]
    fn tray_card_toggle_reveals_island_without_stealing_focus() {
        assert_eq!(plan_toggle(true, false), ToggleStep::Hide);
        assert_eq!(plan_toggle(true, true), ToggleStep::Hide);
        assert_eq!(plan_toggle(false, false), ToggleStep::ShowFocused);
        assert_eq!(plan_toggle(false, true), ToggleStep::ShowWithoutFocus);
    }
}
