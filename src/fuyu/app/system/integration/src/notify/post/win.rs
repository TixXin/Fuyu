use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, OnceLock},
};

use app_system_base::{Error, OsResultExt, Result, main_thread::MainThread, path::from_slash};
use fuyu_system_integration::notify::{Access, Post, Quiet};
use windows::{
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    UI::Notifications::{
        NotificationSetting, ToastActivatedEventArgs, ToastNotification, ToastNotificationManager,
        ToastNotifier,
    },
    Win32::{
        System::{
            Com::CoIncrementMTAUsage,
            Registry::{
                HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
                RRF_RT_REG_DWORD, RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW,
            },
        },
        UI::Shell::{QUNS_ACCEPTS_NOTIFICATIONS, SHQueryUserNotificationState},
    },
    core::{HSTRING, IInspectable, Interface, PCWSTR, Ref, w},
};

use super::{Click, Native};

const GROUP: &str = "fuyu-plugins";
const ID: &str = match option_env!("FUYU_RELEASE_NAME") {
    Some(name) => name,
    None => "com.tixxin.fuyu-next.dev",
};

pub(super) struct System {
    click: Click,
    apartment: OnceLock<bool>,
    kept: Arc<Mutex<HashMap<String, ToastNotification>>>,
}

impl System {
    pub(super) fn new(_: MainThread, click: Click) -> Self {
        Self {
            click,
            apartment: OnceLock::new(),
            kept: Arc::default(),
        }
    }

    fn notifier(&self) -> Result<ToastNotifier> {
        if !self
            .apartment
            .get_or_init(|| unsafe { CoIncrementMTAUsage() }.is_ok())
        {
            return Err(Error::failed("COM could not be started"));
        }
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(ID)).os()
    }
}

fn register() -> Result<()> {
    let path = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{ID}"));
    let mut key = HKEY::default();
    let mut disposition = Default::default();
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &path,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            Some(&mut disposition),
        )
        .ok()
        .os()?;
        let saved = if disposition.0 == 1 {
            let bytes: Vec<_> = "Fuyu"
                .encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect();
            RegSetValueExW(key, w!("DisplayName"), None, REG_SZ, Some(&bytes))
                .ok()
                .os()
        } else {
            Ok(())
        };
        let _ = RegCloseKey(key);
        saved
    }
}

const SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const PUSH: &str = r"Software\Microsoft\Windows\CurrentVersion\PushNotifications";

fn number(path: &str, name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(path),
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    }
    .is_ok()
    .then_some(value)
}

fn own_above_lock() -> Option<u32> {
    number(&format!(r"{SETTINGS}\{ID}"), w!("AllowToastsAboveLock"))
}

fn hide_locked() -> Option<bool> {
    own_above_lock().map(|value| value == 0)
}

fn words_allowed_when_locked() -> bool {
    let all = number(SETTINGS, w!("NOC_GLOBAL_SETTING_ALLOW_TOASTS_ABOVE_LOCK"));
    let push = number(PUSH, w!("LockScreenToastEnabled"));
    ![own_above_lock(), all, push].contains(&Some(0))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn xml(post: &Post) -> Result<String> {
    use std::fmt::Write;
    let mut xml = format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text>"#,
        escape(&post.title),
        escape(&post.body)
    );
    if let Some(path) = &post.image {
        let url =
            url::Url::from_file_path(from_slash(path)).map_err(|_| Error::invalid("image path"))?;
        let _ = write!(xml, r#"<image src="{}"/>"#, escape(url.as_str()));
    }
    xml.push_str("</binding></visual>");
    if !post.buttons.is_empty() {
        xml.push_str("<actions>");
        for (i, button) in post.buttons.iter().enumerate() {
            let _ = write!(
                xml,
                r#"<action content="{}" arguments="{i}" activationType="foreground"/>"#,
                escape(&button.label)
            );
        }
        xml.push_str("</actions>");
    }
    if post.silent {
        xml.push_str(r#"<audio silent="true"/>"#);
    }
    xml.push_str("</toast>");
    Ok(xml)
}

impl Native for System {
    fn prepare(&self) -> Result<()> {
        register()
    }

    fn state(&self) -> Result<Quiet> {
        let enabled = self.notifier()?.Setting().os()? == NotificationSetting::Enabled;
        let quiet = unsafe { SHQueryUserNotificationState() }
            .ok()
            .map(|s| s != QUNS_ACCEPTS_NOTIFICATIONS);
        Ok(Quiet {
            access: if enabled {
                Access::Allowed
            } else {
                Access::Denied
            },
            quiet,
            hide_locked: hide_locked(),
        })
    }

    fn authorize(&self) -> Result<bool> {
        Ok(false)
    }

    fn locked(&self) -> Option<bool> {
        app_system_machine::power::is_locked().ok()
    }

    fn words_when_locked(&self) -> bool {
        words_allowed_when_locked()
    }

    fn show(&self, tag: &str, post: &Post, passive: bool) -> Result<()> {
        let doc = XmlDocument::new().os()?;
        doc.LoadXml(&HSTRING::from(xml(post)?)).os()?;
        let item = ToastNotification::CreateToastNotification(&doc).os()?;
        item.SetTag(&HSTRING::from(tag)).os()?;
        item.SetGroup(&HSTRING::from(GROUP)).os()?;
        if passive {
            item.SetSuppressPopup(true).os()?;
        }
        let (clicked, name) = (self.click.clone(), tag.to_owned());
        let kept = Arc::downgrade(&self.kept);
        item.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
            move |_: Ref<ToastNotification>, args: Ref<IInspectable>| {
                let index = args
                    .as_ref()
                    .and_then(|a| a.cast::<ToastActivatedEventArgs>().ok())
                    .and_then(|a| a.Arguments().ok())
                    .and_then(|v| v.to_string().parse().ok());
                clicked(&name, index);
                if let Some(kept) = kept.upgrade() {
                    kept.lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .remove(&name);
                }
                Ok(())
            },
        ))
        .os()?;
        self.notifier()?.Show(&item).os()?;
        self.kept
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(tag.to_owned(), item);
        Ok(())
    }

    fn close(&self, tag: &str) -> Result<()> {
        self.kept
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(tag);
        ToastNotificationManager::History()
            .os()?
            .RemoveGroupedTagWithId(
                &HSTRING::from(tag),
                &HSTRING::from(GROUP),
                &HSTRING::from(ID),
            )
            .os()
    }

    fn present(&self) -> Result<HashSet<String>> {
        let shown = ToastNotificationManager::History()
            .os()?
            .GetHistoryWithId(&HSTRING::from(ID))
            .os()?;
        (0..shown.Size().os()?)
            .map(|index| Ok(shown.GetAt(index).os()?.Tag().os()?.to_string()))
            .collect()
    }
}
