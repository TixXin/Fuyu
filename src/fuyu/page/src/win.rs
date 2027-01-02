use std::{
    cell::RefCell,
    io,
    path::Path,
    process::ExitCode,
    rc::Rc,
    sync::{Mutex, PoisonError, atomic::{AtomicIsize, Ordering}},
};

use nsh_engine::{App, Bundle, HostChannel};
use nsh_platform_windows::{AppOptions, AppView, Appearance, AssetBase};
use windows::{
    Win32::{
        Foundation::{COLORREF, CloseHandle, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_CLOAK, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
            Gdi::{
                CreateSolidBrush, DeleteObject, FillRect, GetMonitorInfoW, HBRUSH, HDC, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
                MonitorFromPoint, UpdateWindow,
            },
        },
        Security::{GetTokenInformation, TOKEN_QUERY, TokenIsAppContainer},
        System::{
            LibraryLoader::GetModuleHandleW,
            Ole::OleInitialize,
            Threading::{GetCurrentProcess, GetCurrentThreadId, OpenProcessToken},
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{GetFocus, GetKeyState, SetFocus, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_MENU, VK_SHIFT, VK_W},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DispatchMessageW, EnumThreadWindows, GW_OWNER, GetClientRect, GetCursorPos, GetMessageW, GetWindow, GetWindowRect,
                IDC_ARROW, IsIconic, IsWindowVisible, LoadCursorW, MSG, MoveWindow, PostMessageW, RegisterClassW, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER,
                SetForegroundWindow, SetWindowPos, SetWindowTextW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_ACTIVATE, WM_APP, WM_CLOSE, WM_DPICHANGED, WM_ERASEBKGND,
                WM_KEYDOWN, WM_WINDOWPOSCHANGED, WNDCLASSW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
            },
        },
    },
    core::{BOOL, HSTRING, w},
};

use crate::talk::{Look, Order, Said, Start, leave, say};

const STACK_BYTES: usize = 8 << 20;
const USUAL_DPI: f64 = 96.0;

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static ORDERS: Mutex<Vec<Order>> = Mutex::new(Vec::new());

#[derive(Clone)]
struct Shown {
    view: Rc<AppView>,
    ground: HBRUSH,
    focused: HWND,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

fn window() -> HWND {
    HWND(WINDOW.load(Ordering::Acquire) as _)
}

fn shown() -> Option<Shown> {
    SHOWN.with(|shown| shown.try_borrow().ok().and_then(|shown| shown.clone()))
}

fn knock() {
    let own = window();
    if !own.is_invalid() {
        _ = unsafe { PostMessageW(Some(own), WM_APP, WPARAM(0), LPARAM(0)) };
    }
}

pub fn order(order: Order) {
    ORDERS.lock().unwrap_or_else(PoisonError::into_inner).push(order);
    knock();
}

pub fn fence(_: &Path) -> io::Result<()> {
    let (mut token, mut is_fenced, mut size) = (HANDLE::default(), 0u32, 0u32);
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let read = GetTokenInformation(token, TokenIsAppContainer, Some((&raw mut is_fenced).cast()), size_of::<u32>() as u32, &mut size);
        _ = CloseHandle(token);
        read?;
    }
    if is_fenced == 0 { Err(io::Error::other("not in an app container")) } else { Ok(()) }
}

fn set_cloaked(own: HWND, cloaked: bool) {
    let cloaked = BOOL::from(cloaked);
    unsafe {
        _ = DwmSetWindowAttribute(own, DWMWA_CLOAK, (&raw const cloaked).cast(), size_of::<BOOL>() as u32);
    }
}

fn reveal(own: HWND, child: Option<HWND>, ready: impl FnOnce()) {
    set_cloaked(own, true);
    unsafe {
        _ = ShowWindow(own, SW_SHOW);
        if let Some(child) = child {
            _ = InvalidateRect(Some(child), None, false);
            _ = UpdateWindow(child);
        }
    }
    set_cloaked(own, false);
    unsafe {
        _ = SetForegroundWindow(own);
    }
    ready();
}

fn obey(order: Order, own: HWND) {
    unsafe {
        match order {
            Order::Show if crate::failed() || IsWindowVisible(own).as_bool() => {}
            Order::Show => reveal(own, shown().map(|shown| shown.view.hwnd()), || say(&Said::Ready(()))),
            Order::Front if IsWindowVisible(own).as_bool() => {
                if IsIconic(own).as_bool() {
                    _ = ShowWindow(own, SW_RESTORE);
                }
                _ = SetForegroundWindow(own);
            }
            Order::Front => {}
            Order::Look(look) => {
                if let Some(shown) = shown() {
                    dress(own, &shown.view, &look);
                    _ = InvalidateRect(Some(own), None, true);
                }
            }
            Order::Title(title) => _ = SetWindowTextW(own, &HSTRING::from(title)),
            Order::Frame([left, top, width, height]) => set_frame(own, Some([left, top]), f64::from(width), f64::from(height)),
            Order::Close => _ = PostMessageW(Some(own), WM_CLOSE, WPARAM(0), LPARAM(0)),
        }
    }
}

fn placed(own: HWND) {
    let (mut inner, mut outer) = (RECT::default(), RECT::default());
    unsafe {
        _ = GetClientRect(own, &mut inner);
        _ = GetWindowRect(own, &mut outer);
        if let Some(shown) = shown() {
            _ = MoveWindow(shown.view.hwnd(), 0, 0, inner.right, inner.bottom, true);
        }
        if IsWindowVisible(own).as_bool() && !IsIconic(own).as_bool() {
            let side = |length: i32| (f64::from(length) / scale(own)).round() as i32;
            say(&Said::Frame([outer.left, outer.top, side(outer.right - outer.left), side(outer.bottom - outer.top)]));
        }
    }
}

fn activated(on: bool) {
    unsafe {
        if on {
            if let Some(shown) = shown() {
                let to = if shown.focused.is_invalid() { shown.view.hwnd() } else { shown.focused };
                _ = SetFocus(Some(to));
            }
        } else {
            let focused = GetFocus();
            SHOWN.with(|shown| {
                if let Ok(mut shown) = shown.try_borrow_mut() && let Some(shown) = shown.as_mut() {
                    shown.focused = focused;
                }
            });
        }
    }
}

unsafe extern "system" fn hear(own: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_APP => {
            let orders = std::mem::take(&mut *ORDERS.lock().unwrap_or_else(PoisonError::into_inner));
            orders.into_iter().for_each(|order| obey(order, own));
        }
        WM_ERASEBKGND => {
            if let Some(shown) = shown() {
                let mut inner = RECT::default();
                unsafe {
                    _ = GetClientRect(own, &mut inner);
                    FillRect(HDC(w.0 as _), &inner, shown.ground);
                }
            }
            return LRESULT(1);
        }
        WM_WINDOWPOSCHANGED => placed(own),
        WM_ACTIVATE => activated(w.0 & 0xffff != 0),
        WM_DPICHANGED => unsafe {
            let to = &*(l.0 as *const RECT);
            _ = SetWindowPos(own, None, to.left, to.top, to.right - to.left, to.bottom - to.top, SWP_NOZORDER | SWP_NOACTIVATE);
        },
        WM_CLOSE => leave(),
        _ => return unsafe { DefWindowProcW(own, message, w, l) },
    }
    LRESULT(0)
}

unsafe extern "system" fn find_popup(found: HWND, seen: LPARAM) -> BOOL {
    unsafe {
        let is_popup = found != window() && IsWindowVisible(found).as_bool() && GetWindow(found, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
        if is_popup {
            *(seen.0 as *mut bool) = true;
        }
        (!is_popup).into()
    }
}

fn has_popup() -> bool {
    let mut seen = false;
    _ = unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(find_popup), LPARAM(&raw mut seen as isize)) };
    seen
}

fn closes(message: &MSG) -> bool {
    let held = |key: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(key.0)) } < 0;
    let is_repeat = message.lParam.0 >> 30 & 1 == 1;
    let key = message.wParam.0 as u16;
    let asks = key == VK_ESCAPE.0 || (key == VK_W.0 && held(VK_CONTROL) && !held(VK_MENU) && !held(VK_SHIFT));
    message.message == WM_KEYDOWN && !is_repeat && asks && !has_popup()
}

fn dress(own: HWND, view: &AppView, look: &Look) {
    view.set_appearance(if look.dark { Appearance::Dark } else { Appearance::Light });
    if let Err(error) = view.set_theme_overrides(Some(&look.theme.to_string())) {
        log::warn!("the colours were not taken: {error}");
    }
    let dark = BOOL::from(look.dark);
    let [red, green, blue] = look.base.map(u32::from);
    unsafe {
        _ = DwmSetWindowAttribute(own, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), size_of::<BOOL>() as u32);
        let ground = CreateSolidBrush(COLORREF(red | green << 8 | blue << 16));
        let old = SHOWN.with_borrow_mut(|shown| shown.as_mut().map(|shown| std::mem::replace(&mut shown.ground, ground)));
        if let Some(old) = old {
            _ = DeleteObject(old.into());
        }
    }
}

fn scale(own: HWND) -> f64 {
    f64::from(unsafe { GetDpiForWindow(own) }) / USUAL_DPI
}

fn set_frame(own: HWND, place: Option<[i32; 2]>, width: f64, height: f64) {
    unsafe {
        let mut near = place.map_or_else(POINT::default, |[x, y]| POINT { x, y });
        if place.is_none() {
            _ = GetCursorPos(&mut near);
        }
        let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        _ = GetMonitorInfoW(MonitorFromPoint(near, if place.is_some() { MONITOR_DEFAULTTONEAREST } else { MONITOR_DEFAULTTOPRIMARY }), &mut screen);
        let room = screen.rcWork;
        if !IsWindowVisible(own).as_bool() {
            _ = SetWindowPos(own, None, room.left, room.top, 0, 0, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        let side = |wanted: f64, most: i32| ((wanted * scale(own)).round() as i32).min(most);
        let (width, height) = (side(width, room.right - room.left), side(height, room.bottom - room.top));
        let inside = |at: i32, length: i32, from: i32, to: i32| at.min(to - length).max(from);
        let (left, top) = match place {
            Some([left, top]) => (inside(left, width, room.left, room.right), inside(top, height, room.top, room.bottom)),
            None => (room.left + (room.right - room.left - width) / 2, room.top + (room.bottom - room.top - height) / 2),
        };
        _ = SetWindowPos(own, None, left, top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

fn show(start: Start, bundle: Bundle, host: HostChannel) -> windows::core::Result<()> {
    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        _ = OleInitialize(None);
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW { lpfnWndProc: Some(hear), hInstance: instance, lpszClassName: w!("FuyuPage"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&class);
        let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
        let own = CreateWindowExW(WINDOW_EX_STYLE(0), w!("FuyuPage"), &HSTRING::from(&start.title), style, 0, 0, 0, 0, None, None, Some(instance), None)?;
        nsh_platform_windows::set_ui_sets(vec![nsh_base::registry()]);
        let mut options = AppOptions {
            asset_base: Some(AssetBase::Directory(start.folder.into())),
            app_id: "com.tixxin.fuyu-page".into(),
            title: start.title,
            host,
            storage: Some(crate::forgetful()),
            ..Default::default()
        };
        options.limits.memory_bytes = crate::SCRIPT_BYTES;
        let view = AppView::new(Some(own), options)?;
        SHOWN.replace(Some(Shown { view: view.clone(), ground: HBRUSH::default(), focused: HWND::default() }));
        dress(own, &view, &start.look);
        set_frame(own, start.place, start.width, start.height);
        WINDOW.store(own.0 as isize, Ordering::Release);
        view.load(App::Js(bundle));
        knock();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if closes(&message) {
                _ = PostMessageW(Some(own), WM_CLOSE, WPARAM(0), LPARAM(0));
                continue;
            }
            _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

struct Job(Start, Bundle, HostChannel);

unsafe impl Send for Job {}

pub fn run(start: Start, bundle: Bundle, host: HostChannel) -> ExitCode {
    let job = Job(start, bundle, host);
    let ui = std::thread::Builder::new().name("page".into()).stack_size(STACK_BYTES).spawn(move || {
        let job = job;
        show(job.0, job.1, job.2)
    });
    match ui.map(std::thread::JoinHandle::join) {
        Ok(Ok(Ok(()))) => ExitCode::SUCCESS,
        Ok(Ok(Err(error))) => {
            log::error!("the window did not open: {error}");
            ExitCode::FAILURE
        }
        _ => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use windows::Win32::{
        Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT},
        UI::WindowsAndMessaging::{DestroyWindow, WM_PAINT, WS_CHILD, WS_VISIBLE},
    };

    use super::*;

    static CHILD_PAINTS: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "system" fn default_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, message, w, l) }
    }

    unsafe extern "system" fn count_paint(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if message == WM_PAINT {
            let mut paint = PAINTSTRUCT::default();
            unsafe {
                _ = BeginPaint(hwnd, &mut paint);
                CHILD_PAINTS.fetch_add(1, Ordering::AcqRel);
                _ = EndPaint(hwnd, &paint);
            }
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(hwnd, message, w, l) }
    }

    #[test]
    fn reveal_paints_the_child_before_signalling_ready() {
        CHILD_PAINTS.store(0, Ordering::Release);
        unsafe {
            let instance = GetModuleHandleW(None).unwrap().into();
            let parent_class = w!("FuyuPageRevealTestParent");
            let child_class = w!("FuyuPageRevealTestChild");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(default_proc), hInstance: instance, lpszClassName: parent_class, ..Default::default() });
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(count_paint), hInstance: instance, lpszClassName: child_class, ..Default::default() });
            let own = CreateWindowExW(WINDOW_EX_STYLE(0), parent_class, w!(""), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, 0, 0, 240, 160, None, None, Some(instance), None).unwrap();
            let child = CreateWindowExW(WINDOW_EX_STYLE(0), child_class, w!(""), WS_CHILD | WS_VISIBLE, 0, 0, 200, 120, Some(own), None, Some(instance), None).unwrap();
            assert_eq!(CHILD_PAINTS.load(Ordering::Acquire), 0);

            let mut painted_at_ready = 0;
            let mut visible_at_ready = false;
            reveal(own, Some(child), || {
                painted_at_ready = CHILD_PAINTS.load(Ordering::Acquire);
                visible_at_ready = IsWindowVisible(own).as_bool();
            });
            _ = DestroyWindow(own);

            assert!(visible_at_ready);
            assert!(painted_at_ready >= 1);
        }
    }
}
