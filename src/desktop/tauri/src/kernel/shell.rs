use std::sync::OnceLock;

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, EventTarget, Manager, WebviewWindow};

use super::{
    background::BackgroundSettings,
    events::{EventSink, Target},
    notice_pause::{self, NoticePause},
    outlet::{self, Desk, IslandReminders, World},
    reminders::{Reminder, ReminderAction, SUMMARY_TOAST_ID},
    settings::{self, Settings, LOCALE_KEY},
    ui_language, Locale,
};
use crate::{island::WINDOW_LABEL as ISLAND, plugin_kernel::{notice_services, notifications::{self, NotificationButton}}};

use fuyu_kernel::{foundation::REMINDER_ACTION_EVENT, plugin_kernel::message_notices::ID_PREFIX as NOTICE_ID_PREFIX};

const REMINDERS_EVENT: &str = "island-reminders-changed";

static APP: OnceLock<AppHandle> = OnceLock::new();

struct AppEvents(AppHandle);

impl EventSink for AppEvents {
    fn send(&self, target: Target, name: &str, payload: Value) {
        match target {
            Target::Window(label) => {
                let _ = self.0.emit_to(label, name, payload);
            }
            Target::Everywhere => {
                let _ = self.0.emit(name, payload);
            }
            Target::PluginHost => crate::plugin_kernel::emit_to_host(name, payload),
            Target::Group { name: group, exclude } => {
                let _ = self.0.emit_filter(name, payload, |target| match target {
                    EventTarget::Window { label }
                    | EventTarget::Webview { label }
                    | EventTarget::WebviewWindow { label }
                    | EventTarget::AnyLabel { label } => match group {
                        fuyu_kernel::todos::EVENT_GROUP => crate::todos::hears_todo_changes(label, exclude.as_deref()),
                        _ => exclude.as_deref() != Some(label),
                    },
                    _ => false,
                });
            }
        }
    }
}

pub(crate) fn app_handle() -> Option<&'static AppHandle> {
    APP.get()
}

pub(crate) fn island_open() -> bool {
    APP.get().is_some_and(|app| app.get_webview_window(ISLAND).is_some())
}

pub(crate) fn world() -> World {
    let fullscreen = crate::system::fullscreen::get_foreground_fullscreen();
    let covered = fullscreen.active();
    let front = crate::system::foreground_app::get_foreground_app();
    let filled = front.as_ref().is_some_and(|app| app.fills_its_screen(fullscreen));
    let quiet = super::settings().read::<BackgroundSettings>().quiets(covered, front.as_ref().map(|app| app.process.as_str()), filled);
    World { island_open: island_open(), covered, quiet }
}

pub(crate) fn game_quiet() -> bool {
    world().quiet
}

pub(crate) fn world_changed() {
    outlet::refresh();
    crate::companion_windows::refresh();
}

fn buttons(reminder: &Reminder, locale: Locale) -> Vec<NotificationButton> {
    if let Some(custom) = crate::messages_plugin::reminder_buttons(&reminder.id, locale) {
        return custom;
    }
    let mut complete = if reminder.id == SUMMARY_TOAST_ID {
        match locale {
            Locale::Chinese => "查看",
            Locale::English => "View",
        }
    } else {
        match locale {
            Locale::Chinese => "完成",
            Locale::English => "Complete",
        }
    };
    if let Some(label) = crate::calendar::reminder_action_label(&reminder.id, locale) {
        complete = label;
    }
    if let Some(label) = crate::agent_status::reminder_action_label(&reminder.id, locale) {
        complete = label;
    }
    if let Some(label) = crate::system::update_background::reminder_action_label(&reminder.id, locale) {
        complete = label;
    }
    if let Some(label) = crate::messages_plugin::reminder_action_label(&reminder.id, locale) {
        complete = label;
    }
    let [snooze, skip] = match locale {
        Locale::Chinese => ["5 分钟后再提醒", "跳过"],
        Locale::English => ["Remind me in 5 minutes", "Skip"],
    };
    [("complete", complete, reminder.completable), ("snooze", snooze, reminder.snoozable), ("dismiss", skip, true)]
        .into_iter()
        .filter(|(_, _, offered)| *offered)
        .map(|(id, title, _)| NotificationButton { id: id.to_owned(), title: title.to_owned() })
        .collect()
}

struct Desktop;

impl Desk for Desktop {
    fn world(&self) -> World {
        world()
    }

    fn locale(&self) -> Locale {
        super::locale()
    }

    fn publish(&self, view: &IslandReminders) {
        super::send(Target::Window(ISLAND), REMINDERS_EVENT, json!(view));
    }

    fn show_toast(&self, reminder: &Reminder) {
        let silent = notice_services::replace_twin(reminder);
        let shown = notifications::show_reminder(&reminder.id, &reminder.title, reminder.detail.as_deref().unwrap_or_default(), buttons(reminder, super::locale()), silent);
        if let Err(error) = shown {
            eprintln!("could not show a reminder as a system notification: {error}");
        }
    }

    fn close_toast(&self, id: &str) {
        notifications::close_reminder(id);
    }
}

fn act(id: &str, action: ReminderAction) -> bool {
    let acted = match crate::todos::try_kernel() {
        Some(kernel) => kernel.foundation().act_on_island_reminder(id, action, Some(kernel.todos())),
        None => {
            let acted = outlet::act(id, action);
            if acted {
                if action == ReminderAction::Complete {
                    crate::todos::complete_from_reminder(id);
                }
                super::send(Target::Window(ISLAND), REMINDER_ACTION_EVENT, json!({ "id": id, "action": action }));
            }
            acted
        }
    };
    if acted {
        crate::timer::reminder_acted(id, action);
        crate::messages_plugin::handle_reminder_action(APP.get(), id, action);
        if let Some(app) = APP.get() {
            crate::calendar::handle_reminder_action(app, id, action);
            crate::agent_status::handle_reminder_action(app, id, action);
            crate::system::update_background::handle_reminder_action(app, id, action);
        }
    }
    acted
}

pub(crate) fn toast_clicked(id: &str, action: Option<&str>) {
    if id.starts_with(NOTICE_ID_PREFIX) {
        notice_services::notice_clicked(id, action);
        return;
    }
    if id == SUMMARY_TOAST_ID {
        outlet::forget_toast(id);
        notifications::close_reminder(id);
        if action.is_none() || action == Some("complete") {
            if let Some(app) = APP.get() {
                let _ = crate::island::show_island(app);
            }
        }
        return;
    }
    if let Some(action) = action {
        if crate::messages_plugin::handle_custom_toast_action(id, action) {
            outlet::act(id, ReminderAction::Dismiss);
            return;
        }
    }
    act(id, match action {
        Some("complete") => ReminderAction::Complete,
        Some("snooze") => ReminderAction::Snooze,
        None if crate::calendar::opens_on_body_click(id) => ReminderAction::Complete,
        None if crate::agent_status::opens_on_body_click(id) => ReminderAction::Complete,
        None if crate::system::update_background::opens_on_body_click(id) => ReminderAction::Complete,
        None if crate::messages_plugin::opens_on_body_click(id) => ReminderAction::Complete,
        _ => ReminderAction::Dismiss,
    });
}

#[tauri::command]
pub async fn get_island_reminders(window: WebviewWindow) -> IslandReminders {
    if window.label() != ISLAND {
        return IslandReminders::default();
    }
    match crate::todos::try_kernel() {
        Some(kernel) => kernel.foundation().get_island_reminders(world()),
        None => outlet::view(world()),
    }
}

#[tauri::command]
pub async fn push_island_reminder(reminder: Reminder) {
    match crate::todos::try_kernel() {
        Some(kernel) => kernel.foundation().push_island_reminder(reminder),
        None => outlet::push(reminder),
    }
}

#[tauri::command]
pub async fn act_on_island_reminder(id: String, action: ReminderAction) -> bool {
    act(&id, action)
}

#[tauri::command]
pub async fn set_notice_pause(app: AppHandle, pause: Option<NoticePause>) -> Result<(), String> {
    if let Some(kernel) = crate::todos::try_kernel() {
        return kernel.foundation().set_notice_pause(pause);
    }
    if !outlet::set_pause(pause.clone()) {
        return Ok(());
    }
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    notice_pause::save(&home, pause.as_ref())
}

pub(crate) fn page_language(app: &AppHandle, locale: &str) {
    super::set_locale(locale);
    let saved = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string()).and_then(|home| ui_language::save(&home, Locale::parse(locale)).map_err(|error| error.to_string()));
    if let Err(error) = saved {
        eprintln!("could not remember the language of the page: {error}");
    }
}

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let home = crate::home_dir::fuyu_home(app.path()).ok();
    let settings = home
        .as_ref()
        .and_then(|home| std::fs::read_to_string(home.join(crate::settings_file::FILE_NAME)).ok())
        .map(|text| Settings::parse(&text))
        .unwrap_or_default();
    let chosen = settings.text(LOCALE_KEY).is_some();
    let kernel = super::create_shell_kernel(std::sync::Arc::new(AppEvents(app.clone())), settings);
    if let Some(locale) = home.as_deref().filter(|_| !chosen).and_then(ui_language::load) {
        kernel.set_locale(locale);
    }
    let handle = app.clone();
    kernel.on_locale(move |_| {
        crate::plugin_kernel::notify_locale_changed();
        crate::timer::refresh();
        crate::shell_integration::sync_from_settings();
        let app = handle.clone();
        let shown = handle.run_on_main_thread(move || {
            #[cfg(target_os = "macos")]
            crate::app_identity::language_changed(&app);
            crate::tray::refresh_now(&app);
        });
        if let Err(error) = shown {
            eprintln!("failed to show the new language: {error}");
        }
    });
    kernel.on_settings(|_, _| crate::companion_windows::refresh());
    settings::init_global(kernel);
    outlet::start(home.as_deref().and_then(notice_pause::load), Desktop);
}
