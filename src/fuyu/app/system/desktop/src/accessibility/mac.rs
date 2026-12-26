use std::{ffi::c_int, ptr::NonNull};

use app_system_base::{Error, Result};
use fuyu_system_desktop::accessibility::{Focused, Kind};
use objc2_core_foundation::{CFRetained, CFString, CFType};

use super::{Focus, Reader};

const TIMEOUT_SECONDS: f32 = 0.5;
const API_DISABLED: c_int = -25_211;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFGetTypeID(cf: *const CFType) -> usize;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementGetTypeID() -> usize;
    fn AXUIElementCreateSystemWide() -> *mut CFType;
    fn AXUIElementSetMessagingTimeout(element: *const CFType, timeout: f32) -> c_int;
    fn AXUIElementCopyAttributeValue(
        element: *const CFType,
        attribute: *const CFString,
        value: *mut *mut CFType,
    ) -> c_int;
    fn AXUIElementGetPid(element: *const CFType, process: *mut c_int) -> c_int;
}

fn is_ax_element(value: &CFType) -> bool {
    unsafe { CFGetTypeID(value) == AXUIElementGetTypeID() }
}

fn no_permission() -> Error {
    Error::os_permission(
        "accessibility",
        "allow Fuyu under Privacy & Security, Accessibility",
    )
}

fn attribute(element: &CFType, name: &str) -> std::result::Result<Option<CFRetained<CFType>>, c_int> {
    let name = CFString::from_str(name);
    let mut value: *mut CFType = std::ptr::null_mut();
    let status = unsafe { AXUIElementCopyAttributeValue(element, &*name, &mut value) };
    if status != 0 {
        return Err(status);
    }
    Ok(NonNull::new(value).map(|value| unsafe { CFRetained::from_raw(value) }))
}

fn text(element: &CFType, name: &str) -> String {
    attribute(element, name)
        .ok()
        .flatten()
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

trait Ax {
    type Element;
    fn focused_app(&mut self) -> std::result::Result<Option<Self::Element>, c_int>;
    fn focused_element(
        &mut self,
        app: &Self::Element,
    ) -> std::result::Result<Option<Self::Element>, c_int>;
    fn pid(&mut self, element: &Self::Element) -> Option<u32>;
    fn role(&mut self, element: &Self::Element) -> String;
    fn subrole(&mut self, element: &Self::Element) -> String;
}

struct Live(CFRetained<CFType>);

impl Ax for Live {
    type Element = CFRetained<CFType>;

    fn focused_app(&mut self) -> std::result::Result<Option<Self::Element>, c_int> {
        let app = attribute(&self.0, "AXFocusedApplication")?
            .filter(|value| is_ax_element(value));
        Ok(app)
    }

    fn focused_element(
        &mut self,
        app: &Self::Element,
    ) -> std::result::Result<Option<Self::Element>, c_int> {
        unsafe { AXUIElementSetMessagingTimeout(&**app, TIMEOUT_SECONDS) };
        let element = attribute(app, "AXFocusedUIElement")?
            .filter(|value| is_ax_element(value));
        Ok(element)
    }

    fn pid(&mut self, element: &Self::Element) -> Option<u32> {
        let mut process: c_int = 0;
        let status = unsafe { AXUIElementGetPid(&**element, &mut process) };
        (status == 0).then(|| u32::try_from(process).ok()).flatten()
    }

    fn role(&mut self, element: &Self::Element) -> String {
        unsafe { AXUIElementSetMessagingTimeout(&**element, TIMEOUT_SECONDS) };
        text(element, "AXRole")
    }

    fn subrole(&mut self, element: &Self::Element) -> String {
        text(element, "AXSubrole")
    }
}

fn take_element<E>(found: std::result::Result<Option<E>, c_int>) -> Result<E> {
    match found {
        Ok(Some(element)) => Ok(element),
        Err(API_DISABLED) => Err(no_permission()),
        Ok(None) | Err(_) => Err(Error::not_found("nothing has the focus")),
    }
}

fn own_focus() -> Focused {
    Focused {
        kind: Kind::Other,
        password: false,
        own: true,
    }
}

fn read_from(own_pid: u32, ax: &mut impl Ax) -> Result<Focused> {
    let app = take_element(ax.focused_app())?;
    if ax.pid(&app) == Some(own_pid) {
        return Ok(own_focus());
    }
    let element = take_element(ax.focused_element(&app))?;
    if ax.pid(&element) == Some(own_pid) {
        return Ok(own_focus());
    }
    let role = ax.role(&element);
    let subrole = ax.subrole(&element);
    Ok(Focused {
        kind: kind(&role),
        password: is_password(&role, &subrole),
        own: false,
    })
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
        return Err(no_permission());
    }
    let system = NonNull::new(unsafe { AXUIElementCreateSystemWide() })
        .map(|raw| unsafe { CFRetained::from_raw(raw) })
        .ok_or_else(|| Error::failed("macOS did not expose the system accessibility element"))?;
    unsafe { AXUIElementSetMessagingTimeout(&*system, TIMEOUT_SECONDS) };
    read_from(std::process::id(), &mut Live(system))
}

#[cfg(test)]
mod tests {
    use app_system_base::Code;

    use super::*;

    struct FakeAx {
        app: std::result::Result<Option<u32>, c_int>,
        element: std::result::Result<Option<u32>, c_int>,
        role: &'static str,
        subrole: &'static str,
        touched_own: bool,
    }

    impl FakeAx {
        fn new(
            app: std::result::Result<Option<u32>, c_int>,
            element: std::result::Result<Option<u32>, c_int>,
            role: &'static str,
            subrole: &'static str,
        ) -> Self {
            Self {
                app,
                element,
                role,
                subrole,
                touched_own: false,
            }
        }
    }

    impl Ax for FakeAx {
        type Element = u32;

        fn focused_app(&mut self) -> std::result::Result<Option<u32>, c_int> {
            self.app
        }

        fn focused_element(&mut self, app: &u32) -> std::result::Result<Option<u32>, c_int> {
            if *app == 42 {
                self.touched_own = true;
            }
            self.element
        }

        fn pid(&mut self, element: &u32) -> Option<u32> {
            Some(*element)
        }

        fn role(&mut self, element: &u32) -> String {
            if *element == 42 {
                self.touched_own = true;
            }
            self.role.to_owned()
        }

        fn subrole(&mut self, element: &u32) -> String {
            if *element == 42 {
                self.touched_own = true;
            }
            self.subrole.to_owned()
        }
    }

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
    fn own_process_focus_never_queries_own_ax_elements_or_attributes() {
        let mut fake = FakeAx::new(Ok(Some(42)), Ok(Some(42)), "AXTextField", "");
        let focused = read_from(42, &mut fake).unwrap();
        assert!(focused.own && !focused.password && !fake.touched_own);
        let mut nested = FakeAx::new(Ok(Some(99)), Ok(Some(42)), "AXSecureTextField", "");
        let focused = read_from(42, &mut nested).unwrap();
        assert!(focused.own && !focused.password && !nested.touched_own);
        let mut other = FakeAx::new(Ok(Some(99)), Ok(Some(99)), "AXTextField", "AXSecureTextField");
        assert_eq!(
            read_from(42, &mut other).unwrap(),
            Focused {
                kind: Kind::Edit,
                password: true,
                own: false,
            }
        );
    }

    #[test]
    fn api_disabled_error_reports_missing_accessibility_permission() {
        let mut first = FakeAx::new(Err(API_DISABLED), Ok(None), "", "");
        assert_eq!(read_from(42, &mut first).unwrap_err().code, Code::OsPermission);
        let mut second = FakeAx::new(Ok(Some(99)), Err(API_DISABLED), "", "");
        assert_eq!(read_from(42, &mut second).unwrap_err().code, Code::OsPermission);
    }

    #[test]
    fn non_ax_element_cf_types_are_rejected() {
        let text = CFString::from_static_str("not-an-ax-element");
        assert!(!is_ax_element(text.as_ref()));
        let system = NonNull::new(unsafe { AXUIElementCreateSystemWide() }).unwrap();
        let system = unsafe { CFRetained::from_raw(system) };
        assert!(is_ax_element(&system));
    }

    #[test]
    #[ignore = "needs a live macOS desktop session and Accessibility permission"]
    fn the_real_focus_can_be_asked_for() {
        if let Err(error) = (System.open_reader())() {
            assert!(
                matches!(
                    error.code,
                    Code::NotFound | Code::OsPermission | Code::Failed | Code::Timeout
                ),
                "{error}"
            );
        }
    }
}
