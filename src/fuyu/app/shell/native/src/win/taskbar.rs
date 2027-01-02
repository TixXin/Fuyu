use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
            Threading::GetCurrentProcessId,
            Variant::VARIANT,
        },
        UI::{
            Accessibility::{
                CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationCondition, IUIAutomationElement, IUIAutomationElementArray, TreeScope_Children,
                TreeScope_Descendants, UIA_AutomationIdPropertyId, UIA_GroupControlTypeId, UIA_PaneControlTypeId,
            },
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                EnumChildWindows, EnumWindows, FindWindowExW, GA_PARENT, GW_OWNER, GWLP_HWNDPARENT, GetAncestor, GetWindow, IsWindowVisible, SetWindowLongPtrW,
            },
        },
    },
    core::{BOOL, BSTR, Interface, Result, w},
};

use super::{comfort::picked, fullscreen::covered, order, screens::PLAIN_DPI};
use crate::{
    screen::Pixels,
    taskbar::{Taskbar, TaskbarPart},
};

const FIRST: &str = "Shell_TrayWnd";
const OTHERS: &str = "Shell_SecondaryTrayWnd";
const FRAME: &str = "TaskbarFrame";
const REPEATER: &str = "TaskbarFrameRepeater";
const TRAY: &str = "SystemTray.";
const TRAY_WND: &str = "TrayNotifyWnd";
const REBAR: &str = "ReBarWindow32";
const COVER_PERCENT: i64 = 90;
const MAX_DEPTH: usize = 8;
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

fn direct_children(bar: HWND) -> Vec<HWND> {
    let mut found: Vec<HWND> = Vec::new();
    _ = unsafe { EnumChildWindows(Some(bar), Some(keep), LPARAM((&raw mut found) as isize)) };
    found.retain(|child| unsafe { GetAncestor(*child, GA_PARENT) } == bar);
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

fn is_as_long_as(area: Pixels, bar: Pixels) -> bool {
    let (width, height) = (bar.width(), bar.height());
    let (length, whole) = if width >= height { (area.width(), width) } else { (area.height(), height) };
    whole > 0 && i64::from(length) * 100 >= i64::from(whole) * COVER_PERCENT
}

fn holds_buttons(element: &IUIAutomationElement, bar: Pixels) -> bool {
    unsafe { element.CurrentAutomationId() }.is_ok_and(|id| id == REPEATER)
        || unsafe { element.CurrentControlType() }.is_ok_and(|kind| kind == UIA_GroupControlTypeId || kind == UIA_PaneControlTypeId)
            && unsafe { element.CurrentBoundingRectangle() }.is_ok_and(|rect| is_as_long_as(Pixels::from(rect), bar))
}

fn collect_buttons(
    elements: &[IUIAutomationElement],
    all: &IUIAutomationCondition,
    bar: Pixels,
    depth: usize,
    parts: &mut Vec<TaskbarPart>,
) -> Result<()> {
    for element in elements {
        if depth < MAX_DEPTH && holds_buttons(element, bar) {
            let inside = each(&unsafe { element.FindAll(TreeScope_Children, all) }?)?;
            if !inside.is_empty() {
                collect_buttons(&inside, all, bar, depth + 1, parts)?;
                continue;
            }
        }
        if let Some(area) = seen(element) {
            parts.push(TaskbarPart::Other(area));
        }
    }
    Ok(())
}

fn classic_parts(automation: &IUIAutomation, all: &IUIAutomationCondition, bar: HWND, area: Pixels) -> Option<Vec<TaskbarPart>> {
    let has_tray = unsafe { FindWindowExW(Some(bar), None, w!("TrayNotifyWnd"), None) }.is_ok_and(|found| !found.is_invalid());
    if !has_tray {
        return None;
    }
    let mut parts = Vec::new();
    for child in direct_children(bar) {
        if !unsafe { IsWindowVisible(child) }.as_bool() || order::is_cloaked(child) {
            continue;
        }
        let Some(rect) = order::frame(child).filter(|rect| !rect.is_empty() && rect.overlap(&area).is_some()) else {
            continue;
        };
        match order::class(child).as_str() {
            TRAY_WND => parts.push(TaskbarPart::Tray(rect)),
            REBAR => {
                if let Ok(rebar) = unsafe { automation.ElementFromHandle(child) }
                    && let Ok(found) = unsafe { rebar.FindAll(TreeScope_Children, all) }.and_then(|list| each(&list))
                {
                    drop(collect_buttons(&found, all, area, 0, &mut parts));
                }
            }
            _ if !is_as_long_as(rect, area) => parts.push(TaskbarPart::Other(rect)),
            _ => {}
        }
    }
    (!parts.is_empty()).then_some(parts)
}

fn drawn(automation: &IUIAutomation, bar: HWND, area: Pixels) -> Result<Option<Vec<TaskbarPart>>> {
    unsafe {
        let root = automation.ElementFromHandle(bar)?;
        let all = automation.CreateTrueCondition()?;
        let is_frame = automation.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(BSTR::from(FRAME)))?;
        let found = match frame_in(&each(&root.FindAll(TreeScope_Children, &all)?)?, &is_frame) {
            Some((host, frame)) => Some((Some(host), frame)),
            None => root.FindFirst(TreeScope_Descendants, &is_frame).ok().map(|frame| (None, frame)),
        };
        let Some((host, frame)) = found else {
            return Ok(classic_parts(automation, &all, bar, area));
        };
        let mut parts = Vec::new();
        collect_buttons(&each(&frame.FindAll(TreeScope_Children, &all)?)?, &all, area, 0, &mut parts)?;
        let buttons = parts.len();
        if let Some(host) = host {
            parts.extend(trays(&each(&host.FindAll(TreeScope_Children, &all)?)?));
        }
        if parts.len() == buttons {
            parts.extend(trays(&each(&root.FindAll(TreeScope_Descendants, &all)?)?));
        }
        Ok(Some(parts))
    }
}

fn guests_with(bar: HWND, area: Pixels, windows: &[HWND], skipped: &[u32]) -> Vec<TaskbarPart> {
    let beside = windows.iter().copied().filter(|window| owner(*window) == Some(bar) && !skipped.contains(&order::owner_process(*window)));
    let inside = direct_children(bar).into_iter().filter(|window| !skipped.contains(&order::owner_process(*window)));
    beside
        .chain(inside)
        .filter(|window| unsafe { IsWindowVisible(*window) }.as_bool() && !order::is_cloaked(*window))
        .filter_map(order::frame)
        .filter(|guest| !guest.is_empty() && guest.overlap(&area).is_some())
        .map(TaskbarPart::Other)
        .collect()
}

fn guests(bar: HWND, area: Pixels, windows: &[HWND]) -> Vec<TaskbarPart> {
    let hosts = [unsafe { GetCurrentProcessId() }, order::owner_process(bar)];
    guests_with(bar, area, windows, &hosts)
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
        let parts = automation.as_ref().and_then(|automation| drawn(automation, bar, area).ok().flatten()).map(|mut parts| {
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
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WS_CHILD, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
    };

    use super::*;

    fn test_window(style: WINDOW_STYLE, left: i32, width: i32, parent: Option<HWND>) -> HWND {
        let extended = if style.contains(WS_CHILD) { WINDOW_EX_STYLE(0) } else { WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW };
        unsafe { CreateWindowExW(extended, w!("STATIC"), w!("fuyu-taskbar-test"), style, left, 0, width, 40, parent, None, None, None) }.unwrap()
    }

    #[test]
    fn wide_containers_are_flagged_for_expansion_and_small_buttons_are_not() {
        let horizontal = Pixels::new(0, 1040, 1920, 40);
        assert!(is_as_long_as(Pixels::new(0, 1040, 1920, 40), horizontal));
        assert!(is_as_long_as(Pixels::new(40, 1040, 1728, 40), horizontal));
        assert!(!is_as_long_as(Pixels::new(40, 1040, 1727, 40), horizontal));
        assert!(!is_as_long_as(Pixels::new(800, 1040, 44, 40), horizontal));
        let vertical = Pixels::new(0, 0, 60, 1080);
        assert!(is_as_long_as(Pixels::new(0, 0, 60, 972), vertical));
        assert!(!is_as_long_as(Pixels::new(0, 0, 60, 50), vertical));
        assert!(!is_as_long_as(Pixels::new(0, 0, 10, 10), Pixels::default()));
    }

    #[test]
    fn guests_only_count_visible_uncloaked_direct_children_and_exclude_host_processes() {
        let bar = test_window(WS_POPUP | WS_VISIBLE, -32000, 800, None);
        let child = test_window(WS_CHILD | WS_VISIBLE, 500, 120, Some(bar));
        let _grandchild = test_window(WS_CHILD | WS_VISIBLE, 10, 30, Some(child));
        let _hidden = test_window(WS_CHILD, 200, 60, Some(bar));
        let _empty = test_window(WS_CHILD | WS_VISIBLE, 300, 0, Some(bar));
        let owned = test_window(WS_POPUP | WS_VISIBLE, -31900, 80, Some(bar));
        let area = order::frame(bar).unwrap();
        if unsafe { IsWindowVisible(child) }.as_bool() && !order::is_cloaked(child) {
            let found = guests_with(bar, area, &[owned], &[]);
            assert_eq!(found, vec![TaskbarPart::Other(order::frame(owned).unwrap()), TaskbarPart::Other(order::frame(child).unwrap())]);
            order::cloak(owned, true);
            if order::is_cloaked(owned) {
                let uncloaked = guests_with(bar, area, &[owned], &[]);
                assert_eq!(uncloaked, vec![TaskbarPart::Other(order::frame(child).unwrap())]);
            }
            assert!(guests_with(bar, area, &[owned], &[order::owner_process(bar)]).is_empty());
        }
        drop(unsafe { DestroyWindow(owned) });
        drop(unsafe { DestroyWindow(bar) });
    }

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
