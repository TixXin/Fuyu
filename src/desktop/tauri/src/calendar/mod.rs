pub(crate) use fuyu_kernel::calendar::alerts;
pub(crate) mod background;
pub(crate) use fuyu_kernel::calendar::caldav;
mod graph;
mod graph_auth;
#[cfg_attr(target_os = "macos", path = "hotkey_macos.rs")]
mod hotkey;
pub(crate) use fuyu_kernel::calendar::ics;
pub(crate) use fuyu_kernel::calendar::meeting_link;
pub(crate) use fuyu_kernel::calendar::prefs;
mod shortcut;
pub(crate) mod secrets;
pub(crate) use fuyu_kernel::calendar::sources;
mod sync;

pub(crate) use alerts::{opens_on_body_click, reminder_action_label};
pub(crate) use background::handle_reminder_action;
#[cfg(windows)]
pub(crate) use shortcut::coexist_refresh;

pub(crate) fn init(app: &AppHandle) {
    secrets::install();
    shortcut::init(app);
    background::init(app);
}

#[tauri::command]
pub(crate) fn get_calendar_shortcut_problem() -> Option<&'static str> {
    shortcut::problem()
}

use crate::integration_health::sanitize_user_error;
use crate::user_error::UserError;
use plugin_base::host_service;
use std::time::Duration;

use chrono::{DateTime, Local, Utc};
use tauri::{AppHandle, Manager};

pub(crate) use fuyu_kernel::calendar::fetch::http_error;
use fuyu_kernel::calendar::{
    fetch::{discovered_sub_calendars, events_from_feeds, fetch_ics},
    snapshot::{window, window_for, CalendarEvents, CalendarSnapshot, CalendarSources, SourceProblem},
};
use ics::CalendarEvent;
use sources::{CalendarSource, SourceKind, SubCalendar, MAX_SOURCES};

const REFRESH_AFTER: Duration = Duration::from_secs(15 * 60);

fn app_dir(app: &AppHandle) -> Result<std::path::PathBuf, UserError> {
    secrets::install();
    crate::home_dir::fuyu_home(app.path()).map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))
}

fn home_for_host() -> Result<std::path::PathBuf, UserError> {
    secrets::install();
    crate::home_dir::current()
        .map(std::path::Path::to_path_buf)
        .ok_or_else(|| UserError::new("internal", "Something went wrong inside the island.").detail("the data folder is not set up yet"))
}

async fn read_source(
    source: &CalendarSource,
    secret: &str,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<(Vec<CalendarEvent>, Vec<SubCalendar>), UserError> {
    let feeds = match source.kind {
        SourceKind::MicrosoftGraph => {
            return graph::read(source, secret, from, to)
                .await
                .map_err(|error| sanitize_user_error(error, &[secret, &source.username]));
        }
        SourceKind::Ics => vec![caldav::CalendarFeed {
            displayname: None,
            color: None,
            texts: vec![fetch_ics(secret).await.map_err(|error| sanitize_user_error(error, &[secret]))?],
        }],
        SourceKind::Caldav => {
            let account = caldav::Account { url: &source.url, username: &source.username, password: secret };
            caldav::fetch(&account, from, to)
                .await
                .map_err(|error| sanitize_user_error(error, &[secret, &source.username, &source.url]))?
        }
    };
    let calendars = discovered_sub_calendars(source, &feeds);
    Ok((events_from_feeds(source, &feeds, from, to), calendars))
}

#[tauri::command]
pub async fn get_calendar_events(app: AppHandle, refresh: bool) -> Result<CalendarSnapshot, UserError> {
    sync::read_events(&app_dir(&app)?, refresh).await
}

#[host_service("calendar.events", timeout_ms = 60_000)]
async fn events_for_host(refresh: Option<bool>) -> Result<CalendarEvents, UserError> {
    sync::read_events(&home_for_host()?, refresh.unwrap_or(false)).await.map(CalendarEvents::from)
}

#[tauri::command]
pub fn list_calendar_sources(app: AppHandle) -> Result<Vec<CalendarSource>, UserError> {
    sources::read(&app_dir(&app)?)
}

#[host_service("calendar.sources")]
fn sources_for_host() -> Result<CalendarSources, UserError> {
    Ok(sources::read(&home_for_host()?)?.into())
}

#[tauri::command]
pub async fn add_calendar_source(
    app: AppHandle,
    kind: SourceKind,
    name: String,
    url: String,
    username: String,
    secret: String,
) -> Result<CalendarSource, UserError> {
    let dir = app_dir(&app)?;
    let mut saved = sources::read(&dir)?;
    if saved.len() >= MAX_SOURCES {
        return Err(UserError::new("calendar.tooMany", format!("At most {MAX_SOURCES} calendars.")).arg("max", MAX_SOURCES));
    }
    if kind == SourceKind::MicrosoftGraph {
        return Err(UserError::new("calendar.graphSignInOnly", "A Microsoft account is added by signing in."));
    }
    let secret = secret.trim().to_string();
    if secret.is_empty() {
        return Err(if kind == SourceKind::Ics {
            UserError::new("calendar.needLink", "Fill in the subscription link.")
        } else {
            UserError::new("calendar.needPassword", "Fill in the password.")
        });
    }
    let (url, host) = match kind {
        SourceKind::MicrosoftGraph => (String::new(), String::new()),
        SourceKind::Ics => (String::new(), sources::ics_url(&secret)?.host_str().unwrap_or_default().to_string()),
        SourceKind::Caldav => {
            if username.trim().is_empty() {
                return Err(UserError::new("calendar.needAccount", "Fill in the account."));
            }
            (url.trim().to_string(), sources::host_of(&url))
        }
    };
    let name = Some(name.trim().chars().take(40).collect::<String>()).filter(|name| !name.is_empty()).unwrap_or_else(|| host.clone());
    let mut source = CalendarSource {
        id: format!("cal-{}", Utc::now().timestamp_millis()),
        kind,
        name,
        url,
        host,
        username: username.trim().to_string(),
        calendars: Vec::new(),
    };
    let (from, to) = window(Local::now());
    let (_, calendars) = read_source(&source, &secret, from, to).await?;
    source.calendars = calendars;
    let source_to_return = source.clone();
    tauri::async_runtime::spawn_blocking(move || {
        sources::save_secret(&source.id, &secret)?;
        saved.push(source);
        sources::write(&dir, &saved)
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))??;
    background::notify_sources_changed();
    Ok(source_to_return)
}

#[tauri::command]
pub async fn remove_calendar_source(app: AppHandle, id: String) -> Result<(), UserError> {
    let dir = app_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut saved = sources::read(&dir)?;
        saved.retain(|source| source.id != id);
        sources::write(&dir, &saved)?;
        graph_auth::forget_access(&id);
        sources::delete_secret(&id)
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))??;
    background::notify_sources_changed();
    Ok(())
}

#[tauri::command]
pub async fn start_graph_calendar_auth(app: AppHandle, name: Option<String>, source_id: Option<String>) -> Result<CalendarSource, UserError> {
    let source = graph_auth::sign_in(&app, &app_dir(&app)?, name, source_id).await?;
    background::notify_sources_changed();
    Ok(source)
}

#[tauri::command]
pub fn cancel_graph_calendar_auth() {
    graph_auth::cancel();
}

#[tauri::command]
pub fn graph_calendar_configured() -> bool {
    graph_auth::client_id().is_some()
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::calendar::get_calendar_events,
            crate::calendar::list_calendar_sources,
            crate::calendar::add_calendar_source,
            crate::calendar::remove_calendar_source,
            crate::calendar::start_graph_calendar_auth,
            crate::calendar::cancel_graph_calendar_auth,
            crate::calendar::graph_calendar_configured,
            crate::calendar::get_calendar_shortcut_problem,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
