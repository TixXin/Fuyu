use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    process::Command,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{Map, Value};
use tauri::{AppHandle, Emitter};
use windows::{
    core::{Interface, HSTRING},
    ApplicationModel::AppInfo,
    Foundation::Size,
    Storage::Streams::{DataReader, IInputStream},
};

use super::{
    state::{
        is_selected, notice_apps, notice_from, selected_apps, valid_app_id, AppNoticesState,
        AppNoticesStatus, Arrivals, SelectedApp,
    },
    ARRIVED_EVENT, CHANGED_EVENT, LISTENER, PLUGIN_ID,
};
use crate::{
    plugin_kernel::builtins::{self, Background},
    toast_notifications::{self, Subscription, ToastApp, ToastMatcher, ToastPoll},
    user_error::UserError,
    win32,
};

const ICON_SIZE: f32 = 64.0;
const MAX_ICON_BYTES: u64 = 256 * 1024;
const MAX_ARRIVALS_PER_POLL: usize = 5;

#[derive(Default)]
struct Inner {
    enabled: bool,
    selected: Vec<SelectedApp>,
    arrivals: Arrivals,
    state: AppNoticesState,
    icons: HashMap<String, Option<String>>,
}

struct Service {
    app: AppHandle,
    inner: Mutex<Inner>,
}

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();

fn service() -> Option<&'static Arc<Service>> {
    SERVICE.get()
}

pub(super) fn init(app: &AppHandle) {
    if SERVICE.get().is_some() {
        return;
    }
    let service = Arc::new(Service {
        app: app.clone(),
        inner: Mutex::new(Inner::default()),
    });
    if SERVICE.set(service.clone()).is_err() {
        return;
    }
    subscribe(&service, &[]);
    if let Err(error) = builtins::register(PLUGIN_ID, LISTENER, Arc::new(Listener)) {
        eprintln!("[plugins-v3] {error}");
    }
}

fn subscribe(service: &Arc<Service>, selected: &[SelectedApp]) {
    let polled = service.clone();
    toast_notifications::subscribe(Subscription {
        source: PLUGIN_ID,
        matchers: selected
            .iter()
            .map(|app| ToastMatcher::AumidExact(app.id.clone()))
            .collect(),
        executables: Vec::new(),
        needs_process: false,
        on_poll: Arc::new(move |poll| polled.on_poll(poll)),
        on_foreground: Arc::new(|_| {}),
    });
}

fn covered_by(app: &ToastApp) -> Option<&'static str> {
    toast_notifications::claimed_by(app, PLUGIN_ID)
}

struct Listener;

impl Background for Listener {
    fn start(&self) -> Result<(), String> {
        let service = service().ok_or_else(|| "app notices are not ready yet".to_string())?;
        service.configure(&builtins::config(PLUGIN_ID));
        service.set_enabled(true);
        Ok(())
    }

    fn stop(&self) {
        if let Some(service) = service() {
            service.set_enabled(false);
        }
    }

    fn running(&self) -> bool {
        service().is_some_and(|service| service.lock().enabled)
            && toast_notifications::is_source_running(PLUGIN_ID)
    }

    fn configure(&self, config: &Map<String, Value>) {
        if let Some(service) = service() {
            service.configure(config);
        }
    }
}

impl Service {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn configure(self: &Arc<Self>, config: &Map<String, Value>) {
        let selected = selected_apps(config);
        {
            let mut inner = self.lock();
            if inner.selected == selected {
                return;
            }
            inner.selected = selected.clone();
            inner.arrivals.reset();
        }
        subscribe(self, &selected);
    }

    fn set_enabled(&self, enabled: bool) {
        {
            let mut inner = self.lock();
            inner.enabled = enabled;
            inner.arrivals.reset();
            if !enabled {
                inner.icons.clear();
            }
        }
        toast_notifications::set_enabled(PLUGIN_ID, enabled);
        let status = if enabled {
            AppNoticesStatus::Waiting
        } else {
            AppNoticesStatus::Disabled
        };
        self.publish_state(status, None);
    }

    fn on_poll(&self, poll: ToastPoll) {
        if !self.lock().enabled {
            return;
        }
        let (status, error) = match poll {
            ToastPoll::Listening(items) => {
                let covered: HashSet<(u32, i64)> = items
                    .iter()
                    .filter(|item| covered_by(&item.app).is_some())
                    .map(|item| (item.id, item.ticks))
                    .collect();
                let (fresh, selected) = {
                    let mut inner = self.lock();
                    let fresh = inner.arrivals.take_new(items, |item| covered.contains(&(item.id, item.ticks)));
                    (fresh, inner.selected.clone())
                };
                let skip = fresh.len().saturating_sub(MAX_ARRIVALS_PER_POLL);
                for item in fresh.into_iter().skip(skip) {
                    let notice = notice_from(&item, &selected, self.icon_for(&item.app.aumid));
                    if crate::messages_plugin::island_banner_visible(&self.app)
                        && !crate::kernel::plugin_notices_muted(PLUGIN_ID)
                    {
                        let _ = crate::island::entry::tell(&self.app, ARRIVED_EVENT, notice);
                    }
                }
                (AppNoticesStatus::Listening, None)
            }
            ToastPoll::PermissionDenied => {
                self.lock().arrivals.reset();
                (AppNoticesStatus::PermissionDenied, None)
            }
            ToastPoll::PermissionRequired => {
                self.lock().arrivals.reset();
                (AppNoticesStatus::PermissionRequired, None)
            }
            ToastPoll::Error(message) => (
                AppNoticesStatus::Error,
                Some(toast_notifications::resolve_error(message)),
            ),
        };
        self.publish_state(status, error);
    }

    fn publish_state(&self, status: AppNoticesStatus, error: Option<UserError>) {
        let next = AppNoticesState {
            status,
            error,
            apps: notice_apps(toast_notifications::recent_apps(), covered_by),
        };
        {
            let mut inner = self.lock();
            if inner.state == next {
                return;
            }
            inner.state = next.clone();
        }
        let _ = self
            .app
            .emit_to(crate::settings_window::WINDOW_LABEL, CHANGED_EVENT, next);
    }

    fn icon_for(&self, aumid: &str) -> Option<String> {
        let key = aumid.to_lowercase();
        if let Some(cached) = self.lock().icons.get(&key) {
            return cached.clone();
        }
        let icon = read_icon(aumid);
        self.lock().icons.insert(key, icon.clone());
        icon
    }
}

pub(super) fn state() -> Result<AppNoticesState, UserError> {
    let Some(service) = service() else {
        return Ok(AppNoticesState::default());
    };
    let mut state = service.lock().state.clone();
    state.apps = notice_apps(toast_notifications::recent_apps(), covered_by);
    Ok(state)
}

fn is_known(id: &str) -> bool {
    service().is_some_and(|service| is_selected(&service.lock().selected, id))
        || toast_notifications::recent_apps()
            .iter()
            .any(|app| app.aumid.eq_ignore_ascii_case(id))
}

pub(super) fn open_app(id: &str) -> Result<(), UserError> {
    let id = id.trim();
    if !valid_app_id(id) || !is_known(id) {
        return Err(UserError::new(
            "appNotices.unknownApp",
            "This app is not among the apps that sent notifications.",
        ));
    }
    if id.contains('!') {
        if let Ok(process_id) = win32::app_activation::activate_application(id) {
            win32::window::allow_set_foreground_window(process_id);
            return Ok(());
        }
    }
    let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Command::new(PathBuf::from(system_root).join("explorer.exe"))
        .arg(format!(r"shell:AppsFolder\{id}"))
        .status()
        .map(|_| ())
        .map_err(|error| {
            UserError::new("appNotices.open", "Could not open the app.").detail(error)
        })
}

fn read_icon(aumid: &str) -> Option<String> {
    let _apartment = win32::com::WinRtApartment::multithreaded().ok()?;
    let info = AppInfo::GetFromAppUserModelId(&HSTRING::from(aumid)).ok()?;
    let reference = info
        .DisplayInfo()
        .ok()?
        .GetLogo(Size {
            Width: ICON_SIZE,
            Height: ICON_SIZE,
        })
        .ok()?;
    let stream = pollster::block_on(reference.OpenReadAsync().ok()?).ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_ICON_BYTES {
        return None;
    }
    let input: IInputStream = stream.cast().ok()?;
    let reader = DataReader::CreateDataReader(&input).ok()?;
    let loaded = pollster::block_on(reader.LoadAsync(size as u32).ok()?).ok()?;
    let mut buffer = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut buffer).ok()?;
    let mime = if buffer.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if buffer.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        "image/png"
    } else {
        return None;
    };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(&buffer)))
}
