pub(crate) mod address;
pub(crate) mod ask;
mod background;
#[cfg_attr(target_os = "macos", path = "hotkey_macos.rs")]
mod hotkey;
mod key_origins;
#[cfg_attr(target_os = "macos", path = "placement_macos.rs")]
mod placement;
pub(crate) mod local_models;
pub(crate) mod provider_models;
pub(crate) mod rewrite;
pub(crate) mod selection;
#[cfg(windows)]
mod selection_clipboard;
#[cfg(target_os = "macos")]
mod selection_clipboard_macos;
#[cfg(windows)]
mod selection_keys;
mod selection_lane;
mod selection_target;
#[cfg(test)]
mod tests;
#[cfg(all(test, windows))]
mod window_tests;

use crate::user_error::UserError;
use crate::clipboard_history::{clipboard_marked_private, parse_shortcut_binding, ShortcutBinding};
use arboard::Clipboard;
use plugin_base::host_service;
use fuyu_kernel::runtime::KernelHooks;
use fuyu_platform::clipboard_gate::exclusively;
use fuyu_kernel::translation::{
    engines::{engines_with, TranslatorEngines},
    provider::{find_provider, Provider},
    request::Translated,
    saved_settings::{self, DefaultEngine},
    translate::translate,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, OnceLock,
    },
    thread,
};
use tauri::{AppHandle, Emitter, Manager};

use hotkey::{change_hotkey, change_selection_hotkey};

pub(crate) const WINDOW_LABEL: &str = "translation";
pub(crate) const PLUGIN_ID: &str = "translation";
pub(crate) use fuyu_kernel::settings::TRANSLATION_SETTINGS_KEY;
const DEFAULT_SHORTCUT: &str = "Ctrl+Shift+F";
const DEFAULT_SELECTION_SHORTCUT: &str = "Ctrl+Alt+T";
const TRANSLATION_WINDOW_OPENED_EVENT: &str = "translation-window-opened";
const TRANSLATION_SELECTION_EVENT: &str = "translation-selection";
const TRANSLATION_SELECTION_BLOCKED_EVENT: &str = "translation-selection-blocked";
const TRANSLATION_ISLAND_SHORTCUT_EVENT: &str = "translation-island-shortcut";

static APP: OnceLock<AppHandle> = OnceLock::new();
static HAS_POSITIONED_WINDOW: AtomicBool = AtomicBool::new(false);
static OPENS_IN_ISLAND: AtomicBool = AtomicBool::new(false);

#[cfg_attr(not(windows), allow(dead_code))]
pub fn init(app: &AppHandle) {
    saved_settings::set_home(crate::home_dir::fuyu_home(app.path()).ok());
    if APP.set(app.clone()).is_ok() {
        sync_from_settings(Some(app));
        background::register(app);
    }
}

pub(crate) struct ShellHooks;

impl KernelHooks for ShellHooks {
    fn apply_proxy(&self, client: reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, UserError> {
        crate::system::proxy::apply_reqwest(client)
    }

    fn translation_secret(&self, provider_id: &str) -> Result<Option<String>, UserError> {
        read_secret(find_provider(Some(provider_id))?)
    }

    fn has_translation_secret(&self, provider_id: &str) -> Result<bool, UserError> {
        has_secret(find_provider(Some(provider_id))?)
    }

    fn translation_address(&self) -> Result<Option<String>, UserError> {
        address::read()
    }

    fn translation_key_origins(&self) -> Result<Vec<String>, UserError> {
        key_origins::read()
    }

    fn approve_translation_key_origin(&self, origin: &str) -> Result<(), UserError> {
        key_origins::approve(origin)
    }
}

pub(crate) fn hooks() -> &'static Arc<dyn KernelHooks> {
    static HOOKS: OnceLock<Arc<dyn KernelHooks>> = OnceLock::new();
    HOOKS.get_or_init(|| Arc::new(ShellHooks))
}

fn capture_and_emit_selection() {
    if let Some(app) = APP.get().cloned().filter(|_| is_enabled()) {
        thread::spawn(move || {
            match selection::capture_selection() {
                selection::Captured::Elevated => {
                    let _ = app.emit(TRANSLATION_SELECTION_BLOCKED_EVENT, "elevated");
                }
                selection::Captured::Unsaved => {
                    let _ = app.emit(TRANSLATION_SELECTION_BLOCKED_EVENT, "unsaved");
                }
                selection::Captured::Busy => {}
                captured => {
                    let _ = app.emit(TRANSLATION_SELECTION_EVENT, captured.into_text());
                }
            }
        });
    }
}

async fn off_the_main_thread(open: impl FnOnce() -> Result<(), String> + Send + 'static) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(open)
        .await
        .map_err(|error| format!("Could not open the translation window: {error}"))?
}

#[tauri::command]
pub async fn toggle_translation_window(app: AppHandle) -> Result<(), String> {
    off_the_main_thread(move || toggle(&app)).await
}

fn toggle(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        if window.is_visible().unwrap_or(false) {
            return hide(app, &window);
        }
    }
    show(app)
}

fn show(app: &AppHandle) -> Result<(), String> {
    let _changing = background::changing();
    background::cancel_idle_destroy();
    let window = background::ensure_window(app)?;
    if !HAS_POSITIONED_WINDOW.load(Ordering::Relaxed) {
        placement::place(&window)?;
        HAS_POSITIONED_WINDOW.store(true, Ordering::Relaxed);
    }
    crate::webview_memory::showing(&window);
    window.show().map_err(|error| error.to_string())?;
    focus_translation_window(app, &window)?;
    let _ = app.emit(TRANSLATION_WINDOW_OPENED_EVENT, ());
    Ok(())
}

fn hide(app: &AppHandle, window: &tauri::WebviewWindow) -> Result<(), String> {
    window.hide().map_err(|error| error.to_string())?;
    crate::webview_memory::hidden_auxiliary(window);
    background::schedule_idle_destroy(app);
    Ok(())
}

#[cfg(target_os = "macos")]
fn focus_translation_window(app: &AppHandle, window: &tauri::WebviewWindow) -> Result<(), String> {
    let handle = app.clone();
    let target = window.clone();
    app.run_on_main_thread(move || {
        if !crate::macos::island_panel::make_panel_key(&handle, WINDOW_LABEL) {
            let _ = target.set_focus();
        }
        let webview: &tauri::Webview = target.as_ref();
        let _ = webview.set_focus();
    })
    .map_err(|error| error.to_string())
}

#[cfg(not(target_os = "macos"))]
fn focus_translation_window(_: &AppHandle, window: &tauri::WebviewWindow) -> Result<(), String> {
    window.set_focus().map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn present_translation_window(app: AppHandle) -> Result<(), String> {
    off_the_main_thread(move || present(&app)).await
}

fn present(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        if window.is_visible().unwrap_or(false) {
            background::cancel_idle_destroy();
            focus_translation_window(app, &window)?;
            let _ = app.emit(TRANSLATION_WINDOW_OPENED_EVENT, ());
            return Ok(());
        }
    }
    show(app)
}

#[tauri::command]
pub fn hide_translation_window(app: AppHandle) -> Result<(), String> {
    let Some(window) = app.get_webview_window(WINDOW_LABEL) else {
        return Ok(());
    };
    hide(&app, &window)
}

#[tauri::command]
pub async fn read_translation_clipboard(automatic: Option<bool>) -> Result<Option<String>, UserError> {
    let is_automatic = automatic.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || read_for_panel(is_automatic, clipboard_marked_private, read_clipboard_text_or_image))
        .await
        .map_err(|error| UserError::new("clipboard.read", "Could not read the clipboard.").detail(error))?
}

fn read_for_panel(
    is_automatic: bool,
    is_private: impl Fn() -> bool,
    read: impl FnOnce() -> Result<Option<String>, UserError>,
) -> Result<Option<String>, UserError> {
    if is_automatic && is_private() {
        return Ok(None);
    }
    Ok(read()?.filter(|_| !is_automatic || !is_private()))
}

fn read_clipboard_text_or_image() -> Result<Option<String>, UserError> {
    let mut clipboard = Clipboard::new().map_err(|error| UserError::new("clipboard.read", "Could not read the clipboard.").detail(error))?;
    if let Some(Ok(text)) = exclusively(|| clipboard.get_text()) {
        if !text.trim().is_empty() {
            return Ok(Some(text));
        }
    }
    let Some(Ok(image)) = exclusively(|| clipboard.get_image()) else {
        return Ok(None);
    };
    let (width, height) = (u32::try_from(image.width).unwrap_or(0), u32::try_from(image.height).unwrap_or(0));
    if width == 0 || height == 0 {
        return Ok(None);
    }
    let (fit_width, fit_height) = crate::ocr_language::readable_size(width, height);
    let lines = if (fit_width, fit_height) != (width, height) {
        let Some(rgba) = image::RgbaImage::from_raw(width, height, image.bytes.into_owned()) else {
            return Ok(None);
        };
        let resized = image::DynamicImage::ImageRgba8(rgba)
            .resize_exact(fit_width, fit_height, image::imageops::FilterType::Triangle)
            .to_rgba8();
        crate::platform::ocr::recognize_words(resized.width(), resized.height(), resized.as_raw())
    } else {
        crate::platform::ocr::recognize_words(width, height, image.bytes.as_ref())
    };
    let Some(lines) = lines else {
        return Ok(None);
    };
    let text = crate::screenshot::ocr_layout::lay_out(&lines);
    Ok((!text.trim().is_empty()).then_some(text))
}

#[tauri::command]
pub fn copy_translation_result(text: String) -> Result<(), UserError> {
    let copy = || {
        Clipboard::new()
            .map_err(|error| UserError::new("clipboard.open", "Could not open the clipboard.").detail(error))?
            .set_text(text)
            .map_err(|error| UserError::new("translation.copy", "Could not copy the translation.").detail(error))
    };
    exclusively(copy).unwrap_or_else(|| Err(UserError::new("clipboard.open", "Could not open the clipboard.")))
}

#[cfg(not(test))]
mod secret_store {
    use super::Provider;
    use crate::user_error::{credential, UserError};
    use keyring::{Entry, Error as KeyringError};

    fn entry(provider: &Provider) -> Result<Entry, UserError> {
        Entry::new(&crate::dev_lane::service("com.tixxin.fuyu.translation"), provider.id).map_err(credential::open)
    }

    pub(super) fn exists(provider: &Provider) -> Result<bool, UserError> {
        #[cfg(target_os = "macos")]
        {
            crate::macos::keychain::generic_password_exists(
                &crate::dev_lane::service("com.tixxin.fuyu.translation"),
                provider.id,
            )
            .map_err(credential::read)
        }
        #[cfg(not(target_os = "macos"))]
        {
            Ok(read(provider)?.is_some())
        }
    }

    pub(super) fn read(provider: &Provider) -> Result<Option<String>, UserError> {
        match entry(provider)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(credential::read(error)),
        }
    }

    pub(super) fn write(provider: &Provider, secret: &str) -> Result<(), UserError> {
        entry(provider)?.set_password(secret).map_err(credential::save)
    }

    pub(super) fn delete(provider: &Provider) -> Result<(), UserError> {
        match entry(provider)?.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(error) => Err(credential::delete(error)),
        }
    }
}

#[cfg(test)]
mod secret_store {
    use super::Provider;
    use crate::user_error::UserError;
    use std::collections::HashMap;
    use std::sync::{Mutex, PoisonError};

    static STORED: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

    pub(super) fn exists(provider: &Provider) -> Result<bool, UserError> {
        Ok(read(provider)?.is_some())
    }

    pub(super) fn read(provider: &Provider) -> Result<Option<String>, UserError> {
        Ok(STORED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|map| map.get(provider.id).cloned()))
    }

    pub(super) fn write(provider: &Provider, secret: &str) -> Result<(), UserError> {
        STORED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashMap::new)
            .insert(provider.id.to_owned(), secret.to_owned());
        Ok(())
    }

    pub(super) fn delete(provider: &Provider) -> Result<(), UserError> {
        if let Some(map) = STORED.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
            map.remove(provider.id);
        }
        Ok(())
    }

    pub(super) fn clear() {
        if let Some(map) = STORED.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
            map.clear();
        }
    }
}

fn has_secret(provider: &Provider) -> Result<bool, UserError> {
    secret_store::exists(provider)
}

fn read_secret(provider: &Provider) -> Result<Option<String>, UserError> {
    secret_store::read(provider)
}

#[tauri::command]
pub async fn has_translation_secret(provider: Option<String>) -> Result<bool, UserError> {
    let provider = find_provider(provider.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || has_secret(provider))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[host_service("translator.engines")]
fn engines() -> Result<TranslatorEngines, UserError> {
    engines_with(has_secret, || Ok(saved_settings::read().custom_base_url))
}

#[host_service("translator.defaultEngine")]
fn default_engine(purpose: Option<String>) -> Result<DefaultEngine, UserError> {
    Ok(saved_settings::read().engine_for(purpose.as_deref()))
}

#[tauri::command]
pub async fn save_translation_secret(secret: String, provider: Option<String>) -> Result<(), UserError> {
    let provider = find_provider(provider.as_deref())?;
    let secret = secret.trim().to_string();
    if secret.is_empty() || secret.len() > 2_000 {
        return Err(UserError::new("translation.key", "Enter a valid API key."));
    }
    tauri::async_runtime::spawn_blocking(move || {
        secret_store::write(provider, &secret)?;
        if provider.id == "custom" {
            key_origins::reset_to(address::read()?.as_deref())?;
        }
        Ok::<(), UserError>(())
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn delete_translation_secret(provider: Option<String>) -> Result<(), UserError> {
    let provider = find_provider(provider.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || {
        secret_store::delete(provider)?;
        if provider.id == "custom" {
            key_origins::reset_to(None)?;
        }
        Ok::<(), UserError>(())
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn translate_text(
    text: String,
    direction: String,
    provider: Option<String>,
    base_url: Option<String>,
    model: Option<String>,
    reasoning_effort: Option<String>,
) -> Result<String, UserError> {
    translate(hooks(), text, direction, provider, base_url, model, reasoning_effort).await.map(|translated| translated.text)
}

#[tauri::command]
pub async fn translate_with_plugin(text: String, direction: String, engine: String, model: Option<String>) -> Result<String, serde_json::Value> {
    tauri::async_runtime::spawn_blocking(move || crate::plugin_kernel::host_service_call::translate(&text, &direction, &engine, model.as_deref()))
        .await
        .map_err(|error| serde_json::json!(UserError::new("internal", "Something went wrong inside the island.").detail(error)))?
}

#[host_service("translator.translate", timeout_ms = 120_000)]
async fn translate_for_host(text: String, direction: String, provider: Option<String>, model: Option<String>) -> Result<Translated, UserError> {
    let choice = saved_settings::read().resolve_for_host_purpose(saved_settings::AiPurpose::Translate, provider.as_deref(), model.as_deref());
    translate(hooks(), text, direction, Some(choice.provider), None, choice.model, choice.reasoning_effort).await
}

#[derive(Clone)]
pub(super) enum WantedBinding {
    Default,
    Off,
    Set(ShortcutBinding),
}

impl WantedBinding {
    pub(super) fn from_option(binding: Option<ShortcutBinding>) -> Self {
        match binding {
            Some(binding) => Self::Set(binding),
            None => Self::Off,
        }
    }

    pub(super) fn resolve(&self, default_shortcut: &str) -> Option<ShortcutBinding> {
        match self {
            Self::Default => parse_shortcut_binding(default_shortcut),
            Self::Off => None,
            Self::Set(binding) => Some(binding.clone()),
        }
    }
}

pub(super) fn parse_optional_shortcut(shortcut: &str) -> Result<Option<ShortcutBinding>, UserError> {
    let shortcut = shortcut.trim();
    if shortcut.is_empty() {
        return Ok(None);
    }
    parse_shortcut_binding(shortcut)
        .map(Some)
        .ok_or_else(|| UserError::new("shortcut.invalid", "That shortcut is not valid; use at least one modifier key."))
}

#[tauri::command]
pub async fn set_translation_shortcut(shortcut: String) -> Result<String, UserError> {
    let binding = parse_optional_shortcut(&shortcut)?;
    if !hotkey::running() {
        let label = binding.as_ref().map(|item| item.label.clone()).unwrap_or_default();
        hotkey::want(binding);
        return Ok(label);
    }
    tauri::async_runtime::spawn_blocking(move || change_hotkey(binding))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub fn set_translation_target(island: bool) {
    OPENS_IN_ISLAND.store(island, Ordering::SeqCst);
}

#[tauri::command]
pub async fn set_translation_selection_shortcut(shortcut: String) -> Result<String, UserError> {
    let binding = parse_optional_shortcut(&shortcut)?;
    if !hotkey::running() {
        let label = binding.as_ref().map(|item| item.label.clone()).unwrap_or_default();
        hotkey::want_selection(binding);
        return Ok(label);
    }
    tauri::async_runtime::spawn_blocking(move || change_selection_hotkey(binding))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

pub(crate) fn parse_translation_target_is_island(raw_settings: Option<&str>) -> bool {
    let Some(serde_json::Value::Object(map)) = raw_settings.and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok()) else {
        return true;
    };
    match map.get("translationTarget").and_then(serde_json::Value::as_str) {
        Some("window") => false,
        Some("island") | None => true,
        _ => false,
    }
}

pub(crate) fn parse_translation_shortcuts(raw: Option<&str>) -> (String, String) {
    let Some(serde_json::Value::Object(map)) = raw.and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok()) else {
        return (DEFAULT_SHORTCUT.to_owned(), DEFAULT_SELECTION_SHORTCUT.to_owned());
    };
    let shortcut = map
        .get("shortcut")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| DEFAULT_SHORTCUT.to_owned());
    let selection = map
        .get("selectionShortcut")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| DEFAULT_SELECTION_SHORTCUT.to_owned());
    (shortcut, selection)
}

pub(crate) fn should_open_in_island(target_is_island: bool, island_open: bool) -> bool {
    target_is_island && island_open
}

pub(crate) fn parse_translation_custom_address(raw: Option<&str>) -> Option<String> {
    raw.and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .and_then(|value| value.get("customBaseUrl").and_then(serde_json::Value::as_str).map(|s| s.trim().to_owned()))
}

pub(crate) fn sync_from_settings(app: Option<&AppHandle>) {
    let settings = crate::kernel::settings();
    let in_island = parse_translation_target_is_island(settings.text("fuyu-settings"));
    OPENS_IN_ISLAND.store(in_island, Ordering::SeqCst);
    if in_island && crate::kernel::shell::island_open() {
        if let Some(app) = app {
            let _ = hide_translation_window(app.clone());
        }
    }
    let raw_translation = settings.text(TRANSLATION_SETTINGS_KEY);
    if let Some(custom_address) = parse_translation_custom_address(raw_translation) {
        let _ = thread::Builder::new().name("translation-address-sync".into()).spawn(move || {
            if let Err(error) = address::save(&custom_address) {
                eprintln!("could not sync custom translation address: {error}");
            }
        });
    }
    let (shortcut, selection_shortcut) = parse_translation_shortcuts(raw_translation);
    let main_binding = parse_optional_shortcut(&shortcut).ok();
    let selection_binding = parse_optional_shortcut(&selection_shortcut).ok();
    if !hotkey::running() {
        if let Some(binding) = main_binding {
            hotkey::want(binding);
        }
        if let Some(binding) = selection_binding {
            hotkey::want_selection(binding);
        }
        return;
    }
    let _ = thread::Builder::new().name("translation-hotkey-sync".into()).spawn(move || {
        if let Some(binding) = main_binding {
            let _ = change_hotkey(binding);
        }
        if let Some(binding) = selection_binding {
            let _ = change_selection_hotkey(binding);
        }
    });
}

pub(crate) fn settings_changed(keys: &std::collections::BTreeSet<&'static str>) {
    if keys.contains("fuyu-settings") || keys.contains(TRANSLATION_SETTINGS_KEY) {
        sync_from_settings(APP.get());
    }
}

pub(crate) fn is_enabled() -> bool {
    crate::plugin_kernel::builtins::is_enabled(PLUGIN_ID)
}

pub(crate) fn open_translator(app: &AppHandle) {
    if !is_enabled() {
        return;
    }
    if should_open_in_island(OPENS_IN_ISLAND.load(Ordering::SeqCst), crate::kernel::shell::island_open()) {
        let _ = crate::island::entry::open(app, crate::island::entry::Reveal::Shortcut, TRANSLATION_ISLAND_SHORTCUT_EVENT, ());
    } else {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(error) = toggle(&app) {
                eprintln!("could not open the translation window: {error}");
            }
        });
    }
}

#[cfg(windows)]
pub(crate) fn coexist_refresh() {
    hotkey::coexist_refresh();
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::translation::toggle_translation_window,
            crate::translation::hide_translation_window,
            crate::translation::read_translation_clipboard,
            crate::translation::copy_translation_result,
            crate::translation::has_translation_secret,
            crate::translation::save_translation_secret,
            crate::translation::delete_translation_secret,
            crate::translation::address::save_translation_custom_address,
            crate::translation::translate_text,
            crate::translation::translate_with_plugin,
            crate::translation::rewrite::rewrite_text,
            crate::translation::ask::ask_ai,
            crate::translation::ask::stop_ai_request,
            crate::translation::ask::ai_status,
            crate::translation::local_models::detect_local_models,
            crate::translation::provider_models::list_provider_models,
            crate::translation::set_translation_shortcut,
            crate::translation::set_translation_selection_shortcut,
            crate::translation::present_translation_window,
            crate::translation::set_translation_target,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

