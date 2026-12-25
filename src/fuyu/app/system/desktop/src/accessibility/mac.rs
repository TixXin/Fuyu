use std::{ffi::c_int, ptr::NonNull};

use app_system_base::{Error, Result};
use fuyu_system_desktop::accessibility::{Focused, Kind};
use objc2_core_foundation::{CFRetained, CFString, CFType};

use super::{Focus, Reader};

const TIMEOUT_SECONDS: f32 = 0.5;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementCreateSystemWide() -> *mut CFType;
    fn AXUIElementSetMessagingTimeout(element: *const CFType, timeout: f32) -> c_int;
    fn AXUIElementCopyAttributeValue(
        element: *const CFType,
        attribute: *const CFString,
        value: *mut *mut CFType,
    ) -> c_int;
    fn AXUIElementGetPid(element: *const CFType, process: *mut c_int) -> c_int;
}

fn attribute(element: &CFType, name: &str) -> Option<CFRetained<CFType>> {
    let name = CFString::from_str(name);
    let mut value: *mut CFType = std::ptr::null_mut();
    let status = unsafe { AXUIElementCopyAttributeValue(element, &*name, &mut value) };
    if status != 0 {
        return None;
    }
    NonNull::new(value).map(|value| unsafe { CFRetained::from_raw(value) })
}

fn text(element: &CFType, name: &str) -> String {
    attribute(element, name)
        .and_then(|value| Some(value.downcast_ref::<CFString>()?.to_string()))
        .unwrap_or_default()
}

fn kind(role: &str) -> Kind {
    match role {
        "AXTextField" | "AXSecureTextField" | "AXSearchField" | "AXComboBox" => Kind::Edit,
        "AXTextArea" | "AXWebArea" => Kind::Document,
        "AXButton" | "AXCheckBox" | "AXRadioButton" | "AXPopUpButton" | "AXMenuButton" => {
            Kind::Button
        }
        "AXList" | "AXMenu" | "AXMenuItem" | "AXMenuBarItem" | "AXOutline" | "AXRow" | "AXCell"
        | "AXTable" | "AXTabGroup" => Kind::List,
        _ => Kind::Other,
    }
}

fn is_password(role: &str, subrole: &str) -> bool {
    role == "AXSecureTextField" || subrole == "AXSecureTextField"
}

#[derive(Default)]
pub struct System;

impl Focus for System {
    fn open_reader(&self) -> Reader {
        Box::new(read_focused)
    }
}

fn read_focused() -> Result<Focused> {
    if unsafe { AXIsProcessTrusted() } == 0 {
        return Err(Error::os_permission(
            "accessibility",
            "allow Fuyu under Privacy & Security, Accessibility",
        ));
    }
    let system = NonNull::new(unsafe { AXUIElementCreateSystemWide() })
        .map(|raw| unsafe { CFRetained::from_raw(raw) })
        .ok_or_else(|| Error::failed("macOS did not expose the system accessibility element"))?;
    unsafe { AXUIElementSetMessagingTimeout(&*system, TIMEOUT_SECONDS) };
    let element = attribute(&system, "AXFocusedUIElement")
        .ok_or_else(|| Error::not_found("nothing has the focus"))?;
    unsafe { AXUIElementSetMessagingTimeout(&*element, TIMEOUT_SECONDS) };
    let mut process: c_int = 0;
    let status = unsafe { AXUIElementGetPid(&*element, &mut process) };
    let own = status == 0 && u32::try_from(process).ok() == Some(std::process::id());
    let role = text(&element, "AXRole");
    let subrole = text(&element, "AXSubrole");
    Ok(Focused {
        kind: kind(&role),
        password: is_password(&role, &subrole),
        own,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ax_roles_become_the_five_kinds_and_secure_fields_are_passwords() {
        assert_eq!(kind("AXTextField"), Kind::Edit);
        assert_eq!(kind("AXSecureTextField"), Kind::Edit);
        assert_eq!(kind("AXSearchField"), Kind::Edit);
        assert_eq!(kind("AXTextArea"), Kind::Document);
        assert_eq!(kind("AXWebArea"), Kind::Document);
        assert_eq!(kind("AXCheckBox"), Kind::Button);
        assert_eq!(kind("AXMenuButton"), Kind::Button);
        assert_eq!(kind("AXOutline"), Kind::List);
        assert_eq!(kind("AXTabGroup"), Kind::List);
        assert_eq!(kind("AXStaticText"), Kind::Other);
        assert!(is_password("AXTextField", "AXSecureTextField"));
        assert!(is_password("AXSecureTextField", ""));
        assert!(!is_password("AXTextField", "AXSearchField"));
    }

    #[test]
    #[ignore = "needs a live macOS desktop session and Accessibility permission"]
    fn the_real_focus_can_be_asked_for() {
        if let Err(error) = (System.open_reader())() {
            assert!(
                matches!(
                    error.code,
                    app_system_base::Code::NotFound
                        | app_system_base::Code::OsPermission
                        | app_system_base::Code::Failed
                        | app_system_base::Code::Timeout
                ),
                "{error}"
            );
        }
    }
}
