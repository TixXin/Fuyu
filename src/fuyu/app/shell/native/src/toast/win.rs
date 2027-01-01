use std::{collections::VecDeque, marker::PhantomData, sync::Arc};

use windows::{
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    UI::Notifications::{NotificationSetting, ToastActivatedEventArgs, ToastFailedEventArgs, ToastNotification, ToastNotificationManager},
    Win32::System::{
        Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_NOEXPAND, RRF_RT_REG_DWORD, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
            RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW,
        },
        WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    },
    core::{HSTRING, IInspectable, Interface, PCWSTR, Ref, w},
};

use super::{
    Answer, BackendEvent, EventSink, ToastBackend, ToastIdentity,
    text::{PreparedToast, decode_action_arg, toast_xml},
};

const GROUP: &str = "fuyu";
const MAX_KEPT: usize = 32;
const SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const PUSH: &str = r"Software\Microsoft\Windows\CurrentVersion\PushNotifications";

struct WinRtApartment {
    initialized: bool,
    _thread_bound: PhantomData<*const ()>,
}

impl WinRtApartment {
    fn multithreaded() -> Self {
        let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
        Self { initialized, _thread_bound: PhantomData }
    }
}

impl Drop for WinRtApartment {
    fn drop(&mut self) {
        if self.initialized {
            unsafe { RoUninitialize() };
        }
    }
}

struct RegKey(HKEY);

impl Drop for RegKey {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { RegCloseKey(self.0) };
        }
    }
}

fn valid_aumid(id: &str) -> bool {
    !id.is_empty() && !id.contains(['\\', '\0'])
}

fn read_reg_string(subkey: &HSTRING, name: PCWSTR) -> Option<String> {
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let mut size: u32 = 0;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, subkey, name, flags, None, None, Some(&mut size)) }.ok().ok()?;
    if size < 2 {
        return Some(String::new());
    }
    let mut units = vec![0u16; (size as usize).div_ceil(2)];
    unsafe { RegGetValueW(HKEY_CURRENT_USER, subkey, name, flags, None, Some(units.as_mut_ptr().cast()), Some(&mut size)) }
        .ok()
        .ok()?;
    let len = (size as usize) / 2;
    units.truncate(len);
    while units.last() == Some(&0) {
        units.pop();
    }
    Some(String::from_utf16_lossy(&units))
}

fn write_reg_string(key: HKEY, name: PCWSTR, value: &str) {
    let bytes: Vec<u8> = value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    let _ = unsafe { RegSetValueExW(key, name, None, REG_SZ, Some(&bytes)) };
}

fn ensure_aumid_registered(identity: &ToastIdentity) {
    if !valid_aumid(&identity.id) {
        return;
    }
    let subkey = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{}", identity.id));
    let need_name = read_reg_string(&subkey, w!("DisplayName")).as_deref() != Some(identity.name.as_str());
    let icon = identity.icon.as_ref().map(|path| path.to_string_lossy().into_owned());
    let need_icon = icon.as_deref().is_some_and(|value| read_reg_string(&subkey, w!("IconUri")).as_deref() != Some(value));
    if !need_name && !need_icon {
        return;
    }
    let mut raw = HKEY::default();
    let created = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &subkey,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut raw,
            None,
        )
    };
    if created.is_err() {
        return;
    }
    let key = RegKey(raw);
    if need_name {
        write_reg_string(key.0, w!("DisplayName"), &identity.name);
    }
    if need_icon && let Some(icon) = icon.as_deref() {
        write_reg_string(key.0, w!("IconUri"), icon);
    }
}

fn read_reg_number(subkey: &str, name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(subkey), name, RRF_RT_REG_DWORD, None, Some((&raw mut value).cast()), Some(&mut size)) }.ok().ok()?;
    Some(value)
}

pub(super) fn shows_words_when_locked(id: &str) -> bool {
    let ours = valid_aumid(id).then(|| read_reg_number(&format!(r"{SETTINGS}\{id}"), w!("AllowToastsAboveLock"))).flatten();
    let all = read_reg_number(SETTINGS, w!("NOC_GLOBAL_SETTING_ALLOW_TOASTS_ABOVE_LOCK"));
    let push = read_reg_number(PUSH, w!("LockScreenToastEnabled"));
    nobody_minds([ours, all, push])
}

pub(super) fn nobody_minds(settings: [Option<u32>; 3]) -> bool {
    !settings.contains(&Some(0))
}

fn allowed(setting: windows::core::Result<NotificationSetting>) -> bool {
    !matches!(setting, Ok(setting) if setting != NotificationSetting::Enabled)
}

pub(super) struct WinBackend {
    identity: ToastIdentity,
    emit: EventSink,
    registered: bool,
    kept: VecDeque<(String, ToastNotification)>,
    _apartment: WinRtApartment,
}

impl WinBackend {
    pub(super) fn new(identity: ToastIdentity, emit: EventSink) -> Self {
        let apartment = WinRtApartment::multithreaded();
        Self { identity, emit, registered: false, kept: VecDeque::new(), _apartment: apartment }
    }

    fn try_show(&mut self, toast: PreparedToast) -> windows::core::Result<Answer> {
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(&self.identity.id))?;
        if !allowed(notifier.Setting()) {
            return Ok(Answer::Refused);
        }
        let xml = XmlDocument::new()?;
        xml.LoadXml(&HSTRING::from(toast_xml(&toast)))?;
        let notification = ToastNotification::CreateToastNotification(&xml)?;
        notification.SetTag(&HSTRING::from(&toast.tag))?;
        notification.SetGroup(&HSTRING::from(GROUP))?;
        if toast.passive {
            notification.SetSuppressPopup(true)?;
        }
        let (tag_for_click, turn) = (toast.tag.clone(), toast.turn);
        let emit_for_click = Arc::clone(&self.emit);
        notification.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
            move |_sender: Ref<ToastNotification>, args: Ref<IInspectable>| {
                let arguments = args
                    .as_ref()
                    .and_then(|args| args.cast::<ToastActivatedEventArgs>().ok())
                    .and_then(|args| args.Arguments().ok())
                    .map(|arguments| arguments.to_string())
                    .unwrap_or_default();
                let action = decode_action_arg(&arguments);
                emit_for_click(BackendEvent::Pressed { tag: tag_for_click.clone(), turn, action });
                Ok(())
            },
        ))?;
        let tag_for_fail = toast.tag.clone();
        let emit_for_fail = Arc::clone(&self.emit);
        notification.Failed(&TypedEventHandler::<ToastNotification, ToastFailedEventArgs>::new(
            move |_sender: Ref<ToastNotification>, _args: Ref<ToastFailedEventArgs>| {
                emit_for_fail(BackendEvent::Refused { tag: tag_for_fail.clone(), turn });
                Ok(())
            },
        ))?;
        notifier.Show(&notification)?;
        self.kept.retain(|(kept, _)| kept != &toast.tag);
        if self.kept.len() >= MAX_KEPT {
            self.kept.pop_front();
        }
        self.kept.push_back((toast.tag, notification));
        Ok(Answer::Shown)
    }
}

impl ToastBackend for WinBackend {
    fn show(&mut self, toast: PreparedToast) -> Answer {
        if !valid_aumid(&self.identity.id) {
            return Answer::Refused;
        }
        if !self.registered {
            ensure_aumid_registered(&self.identity);
            self.registered = true;
        }
        self.try_show(toast).unwrap_or(Answer::Refused)
    }

    fn close(&mut self, tag: &str) -> bool {
        self.kept.retain(|(kept, _)| kept != tag);
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.RemoveGroupedTagWithId(&HSTRING::from(tag), &HSTRING::from(GROUP), &HSTRING::from(&self.identity.id));
        }
        false
    }

    fn clear(&mut self) {
        self.kept.clear();
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.RemoveGroupWithId(&HSTRING::from(GROUP), &HSTRING::from(&self.identity.id));
        }
    }
}
