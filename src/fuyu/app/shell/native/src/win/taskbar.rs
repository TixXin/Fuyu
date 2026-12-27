use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
            Threading::GetCurrentProcessId,
            Variant::VARIANT,
        },
        UI::{
            Accessibility::{CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationCondition, IUIAutomationElement, IUIAutomationElementArray, TreeScope_Children, TreeScope_Descendants, UIA_AutomationIdPropertyId},
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{EnumChildWindows, EnumWindows, GW_OWNER, GWLP_HWNDPARENT, GetWindow, IsWindowVisible, SetWindowLongPtrW},
        },
    },
    core::{BOOL, BSTR, Interface, Result},
};

use super::{comfort::picked, fullscreen::covered, order, screens::PLAIN_DPI};
use crate::{
    screen::Pixels,
    taskbar::{Taskbar, TaskbarPart},
};

const FIRST: &str = "Shell_TrayWnd";
const OTHERS: &str = "Shell_SecondaryTrayWnd";
const FRAME: &str = "TaskbarFrame";
const TRAY: &str = "SystemTray.";
const PATIENCE_MS: u32 = 500;

pub(super) struct Apartment(bool);

impl Apartment {
    pub(super) fn enter() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

unsafe extern "system" fn keep(window: HWND, list: LPARAM) -> BOOL {
    unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(window);
    BOOL(1)
}

fn windows() -> Vec<HWND> {
    let mut found: Vec<HWND> = Vec::new();
    drop(unsafe { EnumWindows(Some(keep), LPARAM((&raw mut found) as isize)) });
    found
}

fn children(bar: HWND) -> Vec<HWND> {
    let mut found: Vec<HWND> = Vec::new();
    _ = unsafe { EnumChildWindows(Some(bar), Some(keep), LPARAM((&raw mut found) as isize)) };
    found
}

fn owner(window: HWND) -> Option<HWND> {
    unsafe { GetWindow(window, GW_OWNER) }.ok().filter(|owner| !owner.is_invalid())
}

pub(super) fn sit_on(window: HWND, bar: Option<isize>) {
    let bar = bar.map(|bar| HWND(bar as *mut _));
    if owner(window) != bar {
        unsafe { SetWindowLongPtrW(window, GWLP_HWNDPARENT, bar.map_or(0, |bar| bar.0 as isize)) };
    }
}

fn automation() -> Result<IUIAutomation> {
    unsafe {
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        if let Ok(patient) = automation.cast::<IUIAutomation2>() {
            drop(patient.SetConnectionTimeout(PATIENCE_MS));
            drop(patient.SetTransactionTimeout(PATIENCE_MS));
        }
        Ok(automation)
    }
}

fn each(list: &IUIAutomationElementArray) -> Result<Vec<IUIAutomationElement>> {
    unsafe { (0..list.Length()?).map(|at| list.GetElement(at)).collect() }
}

fn seen(element: &IUIAutomationElement) -> Option<Pixels> {
    if unsafe { element.CurrentIsOffscreen() }.is_ok_and(|hidden| hidden.as_bool()) {
        return None;
    }
    let area: RECT = unsafe { element.CurrentBoundingRectangle() }.ok()?;
    Some(Pixels::from(area)).filter(|area| !area.is_empty())
}

fn trays(elements: &[IUIAutomationElement]) -> impl Iterator<Item = TaskbarPart> {
    elements.iter().filter(|element| unsafe { element.CurrentClassName() }.is_ok_and(|class| class.to_string().starts_with(TRAY))).filter_map(seen).map(TaskbarPart::Tray)
}

fn frame_in(children: &[IUIAutomationElement], is_frame: &IUIAutomationCondition) -> Option<(IUIAutomationElement, IUIAutomationElement)> {
    children.iter().find_map(|child| unsafe { child.FindFirst(TreeScope_Children, is_frame) }.ok().map(|frame| (child.clone(), frame)))
}

fn drawn(automation: &IUIAutomation, bar: HWND) -> Result<Vec<TaskbarPart>> {
    unsafe {
        let root = automation.ElementFromHandle(bar)?;
        let all = automation.CreateTrueCondition()?;
        let is_frame = automation.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(BSTR::from(FRAME)))?;
        let (host, frame) = match frame_in(&each(&root.FindAll(TreeScope_Children, &all)?)?, &is_frame) {
            Some((host, frame)) => (Some(host), frame),
            None => (None, root.FindFirst(TreeScope_Descendants, &is_frame)?),
        };
        let mut parts = each(&frame.FindAll(TreeScope_Children, &all)?)?.iter().filter_map(seen).map(TaskbarPart::Other).collect::<Vec<_>>();
        let buttons = parts.len();
        if let Some(host) = host {
            parts.extend(trays(&each(&host.FindAll(TreeScope_Children, &all)?)?));
        }
        if parts.len() == buttons {
            parts.extend(trays(&each(&root.FindAll(TreeScope_Descendants, &all)?)?));
        }
        Ok(parts)
    }
}

fn guests(bar: HWND, area: Pixels, windows: &[HWND]) -> Vec<TaskbarPart> {
    let hosts = [unsafe { GetCurrentProcessId() }, order::owner_process(bar)];
    let beside = windows.iter().copied().filter(|window| owner(*window) == Some(bar) && order::owner_process(*window) != hosts[0]);
    let inside = children(bar).into_iter().filter(|window| !hosts.contains(&order::owner_process(*window)));
    beside
        .chain(inside)
        .filter(|window| unsafe { IsWindowVisible(*window) }.as_bool())
        .filter_map(order::frame)
        .filter(|guest| guest.overlap(&area).is_some())
        .map(TaskbarPart::Other)
        .collect()
}

#[must_use]
pub fn taskbar_at_top(screen: Pixels, work: Pixels) -> bool {
    work.top > screen.top && windows().into_iter().any(|window| {
        matches!(order::class(window).as_str(), FIRST | OTHERS)
            && order::frame(window).is_some_and(|area| crate::rules::topmost::is_top_bar(&area, &screen, &work))
    })
}

#[must_use]
pub fn taskbars() -> Vec<Taskbar> {
    let _apartment = Apartment::enter();
    let windows = windows();
    let bars = windows
        .iter()
        .filter_map(|window| match order::class(*window).as_str() {
            FIRST => Some((*window, true)),
            OTHERS => Some((*window, false)),
            _ => None,
        })
        .collect::<Vec<_>>();
    if bars.is_empty() {
        return Vec::new();
    }
    let (automation, taken, light) = (automation().ok(), covered(), picked("SystemUsesLightTheme") == Some(true));
    let describe = |(bar, primary): (HWND, bool)| {
        let (area, screen) = (order::frame(bar)?, order::screen_of(bar)?.0);
        let parts = automation.as_ref().and_then(|automation| drawn(automation, bar).ok()).map(|mut parts| {
            parts.extend(guests(bar, area, &windows));
            parts
        });
        let scale = match unsafe { GetDpiForWindow(bar) } {
            0 => 1.0,
            dpi => dpi as f32 / PLAIN_DPI,
        };
        Some(Taskbar { id: bar.0 as isize, area, screen, scale, primary, covered: taken.contains(&screen), light, parts })
    };
    bars.into_iter().filter_map(describe).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taskbar_is_read_with_its_screen_and_what_is_on_it() {
        let bars = taskbars();
        assert!(bars.iter().filter(|bar| bar.primary).count() <= 1);
        for bar in &bars {
            assert!(!bar.area.is_empty() && !bar.screen.is_empty() && bar.scale >= 1.0, "{bar:?}");
            for part in bar.parts.iter().flatten() {
                let (TaskbarPart::Tray(area) | TaskbarPart::Other(area)) = part;
                assert!(!area.is_empty(), "{bar:?}");
            }
        }
    }
}
