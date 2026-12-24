use app_system_base::{Error, OsResultExt, Result};
use fuyu_system_desktop::accessibility::{Focused, Kind};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
        UI::Accessibility::{
            CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement,
            UIA_ButtonControlTypeId, UIA_CONTROLTYPE_ID, UIA_CheckBoxControlTypeId,
            UIA_ComboBoxControlTypeId, UIA_DataGridControlTypeId, UIA_DataItemControlTypeId,
            UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_ListControlTypeId,
            UIA_ListItemControlTypeId, UIA_MenuBarControlTypeId, UIA_MenuControlTypeId,
            UIA_MenuItemControlTypeId, UIA_RadioButtonControlTypeId, UIA_SplitButtonControlTypeId,
            UIA_TabControlTypeId, UIA_TabItemControlTypeId, UIA_TreeControlTypeId,
            UIA_TreeItemControlTypeId,
        },
    },
    core::Interface,
};

use super::{Focus, Reader};

const PATIENCE_MS: u32 = 1_000;

#[derive(Default)]
pub struct System;

struct Apartment;

impl Apartment {
    fn enter() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .os()?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn kind(control: UIA_CONTROLTYPE_ID) -> Kind {
    const BUTTONS: [UIA_CONTROLTYPE_ID; 4] = [
        UIA_ButtonControlTypeId,
        UIA_CheckBoxControlTypeId,
        UIA_RadioButtonControlTypeId,
        UIA_SplitButtonControlTypeId,
    ];
    const LISTS: [UIA_CONTROLTYPE_ID; 12] = [
        UIA_ComboBoxControlTypeId,
        UIA_DataGridControlTypeId,
        UIA_DataItemControlTypeId,
        UIA_ListControlTypeId,
        UIA_ListItemControlTypeId,
        UIA_MenuBarControlTypeId,
        UIA_MenuControlTypeId,
        UIA_MenuItemControlTypeId,
        UIA_TabControlTypeId,
        UIA_TabItemControlTypeId,
        UIA_TreeControlTypeId,
        UIA_TreeItemControlTypeId,
    ];
    match control {
        control if control == UIA_EditControlTypeId => Kind::Edit,
        control if control == UIA_DocumentControlTypeId => Kind::Document,
        control if BUTTONS.contains(&control) => Kind::Button,
        control if LISTS.contains(&control) => Kind::List,
        _ => Kind::Other,
    }
}

fn describe(element: &IUIAutomationElement) -> Result<Focused> {
    let process = unsafe { element.CurrentProcessId() }.os()?;
    let control = unsafe { element.CurrentControlType() }.os()?;
    let password = unsafe { element.CurrentIsPassword() }.os()?;
    Ok(Focused {
        kind: kind(control),
        password: password.as_bool(),
        own: process as u32 == std::process::id(),
    })
}

struct Automation {
    automation: IUIAutomation,
    _apartment: Apartment,
}

impl Automation {
    fn open() -> Result<Self> {
        let apartment = Apartment::enter()?;
        let automation: IUIAutomation2 =
            unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.os()?;
        unsafe {
            automation.SetConnectionTimeout(PATIENCE_MS).os()?;
            automation.SetTransactionTimeout(PATIENCE_MS).os()?;
        }
        Ok(Self {
            automation: automation.cast().os()?,
            _apartment: apartment,
        })
    }

    fn focused(&self) -> Result<Focused> {
        let element = unsafe { self.automation.GetFocusedElement() }
            .map_err(|_| Error::not_found("nothing has the focus"))?;
        describe(&element)
    }
}

impl Focus for System {
    fn open_reader(&self) -> Reader {
        match Automation::open() {
            Ok(automation) => Box::new(move || automation.focused()),
            Err(error) => Box::new(move || Err(error.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use app_system_base::Code;

    use super::*;

    #[test]
    fn control_types_become_the_five_kinds() {
        assert_eq!(kind(UIA_EditControlTypeId), Kind::Edit);
        assert_eq!(kind(UIA_DocumentControlTypeId), Kind::Document);
        assert_eq!(kind(UIA_CheckBoxControlTypeId), Kind::Button);
        assert_eq!(kind(UIA_TreeItemControlTypeId), Kind::List);
        assert_eq!(kind(UIA_CONTROLTYPE_ID(0)), Kind::Other);
    }

    #[test]
    fn the_real_focus_can_be_asked_for() {
        if let Err(error) = (System.open_reader())() {
            assert!(
                matches!(error.code, Code::NotFound | Code::Failed | Code::Timeout),
                "{error}"
            );
        }
    }
}
