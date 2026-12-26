use fuyu_system_capture::screen::Rect;
use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
        UI::Accessibility::{
            CUIAutomation8, IUIAutomation, IUIAutomation2, TreeScope_Descendants,
            UIA_BoundingRectanglePropertyId, UIA_IsOffscreenPropertyId,
        },
    },
    core::Interface,
};

use crate::screen::{gdi::Physical, shown};

const TIMEOUT_MS: u32 = 500;

struct Apartment(bool);

impl Apartment {
    fn enter() -> Self {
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

fn read(window: HWND, limit: usize) -> windows::core::Result<Vec<Rect>> {
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        if let Ok(options) = automation.cast::<IUIAutomation2>() {
            let _ = options.SetConnectionTimeout(TIMEOUT_MS);
            let _ = options.SetTransactionTimeout(TIMEOUT_MS);
        }
        let root = automation.ElementFromHandle(window)?;
        let cache = automation.CreateCacheRequest()?;
        cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
        cache.AddProperty(UIA_IsOffscreenPropertyId)?;
        let condition = automation.ControlViewCondition()?;
        let found = root.FindAllBuildCache(TreeScope_Descendants, &condition, &cache)?;
        let count = usize::try_from(found.Length()?).unwrap_or(0).min(limit);
        let mut rects = Vec::with_capacity(count);
        for index in 0..count {
            let element = found.GetElement(index as i32)?;
            if element.CachedIsOffscreen().is_ok_and(|off| off.as_bool()) {
                continue;
            }
            if let Some(area) = element.CachedBoundingRectangle().ok().and_then(shown::rect) {
                rects.push(area);
            }
        }
        Ok(rects)
    }
}

pub fn parts(window: &str, limit: usize) -> Vec<Rect> {
    let Ok(window) = shown::parse(window) else {
        return Vec::new();
    };
    let _physical = Physical::enter();
    let _apartment = Apartment::enter();
    read(window, limit).unwrap_or_default()
}
