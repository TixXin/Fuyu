use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    time::Duration,
};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{ClientToScreen, DeleteObject, ExtCreateRegion, RDH_RECTANGLES, RGNDATA, RGNDATAHEADER, SetWindowRgn},
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::SetFocus,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

use super::{beneath, desktop, front, fullscreen, glass::Glass, order, screens::PLAIN_DPI, taskbar};
use crate::{
    panel::{Kind, Moment, Glazing, Told},
    rules::{
        focus::{Borrowed, Reason},
        front::FrontApp,
        fullscreen::Fullscreen,
        topmost::{Guard, Note, Now},
    },
    screen::{Pixels, Point},
    shape::{Outline, rows},
};

const SUBCLASS: usize = 1;
const FITS: usize = 2;
const SOON: u32 = WM_APP + 0x46;

type Work = Box<dyn FnOnce()>;

struct Inner {
    window: HWND,
    kind: Kind,
    told: Told,
    alive: Cell<bool>,
    typing: Cell<bool>,
    active: Cell<bool>,
    outlines: RefCell<Option<Vec<Outline>>>,
    brink: Cell<Option<Outline>>,
    cut: RefCell<Option<Vec<Pixels>>>,
    glass: RefCell<Option<Glass>>,
    glazed: Cell<(Option<Outline>, f32)>,
    borrowed: RefCell<Borrowed>,
    guard: RefCell<Guard>,
    waiting: RefCell<VecDeque<Work>>,
}

#[must_use]
pub const fn keeps_out_of_pictures() -> bool {
    true
}

struct Held(Rc<Inner>);

#[derive(Clone)]
pub struct Panel(Rc<Held>);

unsafe extern "system" fn watch(window: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, about: usize) -> LRESULT {
    let about = about as *const Inner;
    let inner = unsafe {
        Rc::increment_strong_count(about);
        Rc::from_raw(about)
    };
    if message == WM_MOUSEACTIVATE && inner.kind == Kind::Pin {
        return LRESULT(MA_ACTIVATE as isize);
    }
    if message == WM_MOUSEACTIVATE && inner.kind.is_quiet() && !inner.typing.get() {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if message == SOON {
        inner.catch_up();
        return LRESULT(0);
    }
    if inner.kind == Kind::Desktop {
        if message == WM_WINDOWPOSCHANGING && l.0 != 0 {
            desktop::hold(window, unsafe { &mut *(l.0 as *mut WINDOWPOS) });
        }
        if message == WM_SYSCOMMAND && w.0 & 0xfff0 == SC_MINIMIZE as usize {
            return LRESULT(0);
        }
    }
    let answer = unsafe { DefSubclassProc(window, message, w, l) };
    match message {
        WM_ACTIVATE => inner.activated(w.0 & 0xffff != 0),
        WM_DPICHANGED => {
            inner.cut();
            (inner.told)(Moment::Rescaled(inner.scale()));
        }
        WM_WINDOWPOSCHANGED => inner.glass_follows(),
        WM_NCDESTROY => {
            desktop::forget(window);
            inner.let_go();
        }
        _ => {}
    }
    answer
}

impl Inner {
    fn scale(&self) -> f32 {
        match unsafe { GetDpiForWindow(self.window) } {
            0 => 1.0,
            dpi => dpi as f32 / PLAIN_DPI,
        }
    }

    fn client(&self) -> Pixels {
        let (mut area, mut origin) = (RECT::default(), POINT::default());
        unsafe {
            drop(GetClientRect(self.window, &mut area));
            _ = ClientToScreen(self.window, &mut origin);
        }
        Pixels::new(origin.x, origin.y, area.right, area.bottom)
    }

    fn visible(&self) -> bool {
        unsafe { IsWindowVisible(self.window) }.as_bool()
    }

    fn let_go(&self) {
        if self.alive.replace(false) {
            drop(self.waiting.take());
            self.glass.replace(None);
            unsafe {
                _ = RemoveWindowSubclass(self.window, Some(watch), SUBCLASS);
                Rc::decrement_strong_count(std::ptr::from_ref(self));
            }
        }
    }

    fn catch_up(&self) {
        loop {
            let work = self.waiting.borrow_mut().pop_front();
            let Some(work) = work else { return };
            work();
        }
    }

    fn activated(&self, on: bool) {
        if !on {
            self.stop_typing();
        }
        if self.active.replace(on) != on {
            (self.told)(if on { Moment::Activated } else { Moment::Deactivated });
        }
    }

    fn stop_typing(&self) {
        if self.typing.replace(false) && self.kind.is_quiet() {
            order::restyle(self.window, WS_EX_NOACTIVATE, WINDOW_EX_STYLE(0));
        }
    }

    fn prepare_to_type(&self) {
        if self.kind == Kind::Normal && unsafe { IsIconic(self.window) }.as_bool() {
            _ = unsafe { ShowWindow(self.window, SW_RESTORE) };
        }
        self.typing.set(true);
        order::restyle(self.window, WINDOW_EX_STYLE(0), WS_EX_NOACTIVATE);
    }

    fn transfer_keyboard(
        &self,
        before: &Self,
        why: Reason,
        current: Option<HWND>,
        bring_forward: impl FnOnce(HWND) -> bool,
    ) -> bool {
        self.prepare_to_type();
        if !bring_forward(self.window) {
            self.stop_typing();
            return false;
        }
        let inherited = before.borrowed.borrow_mut().take(why);
        before.stop_typing();
        self.borrowed
            .borrow_mut()
            .note(why, current.map(|front| front.0 as isize).or(inherited));
        true
    }

    fn cut(&self) {
        self.cut_for(self.scale());
    }

    fn cut_for(&self, scale: f32) {
        let Some(scaled) = self.outlines.borrow().as_ref().map(|outlines| outlines.iter().chain(self.brink.get().as_ref()).map(|outline| outline.scaled(scale)).collect::<Vec<_>>()) else { return };
        let (client, outer) = (self.client(), order::frame(self.window).unwrap_or_default());
        let (right, down) = (client.left - outer.left, client.top - outer.top);
        let rows = rows(&scaled).iter().map(|row| Pixels { left: row.left + right, top: row.top + down, right: row.right + right, bottom: row.bottom + down }).collect::<Vec<_>>();
        if self.cut.borrow().as_ref() != Some(&rows) {
            set_region(self.window, &rows);
            self.cut.replace(Some(rows));
        }
    }

    fn glass_follows(&self) {
        if let Ok(glass) = self.glass.try_borrow()
            && let Some(glass) = glass.as_ref()
        {
            let (glazed, opacity) = self.glazed.get();
            if let Some(outline) = glazed {
                drop(glass.fit(outline.scaled(self.scale()), opacity));
            }
            drop(glass.follow(self.window, self.client(), glazed.is_some() && self.visible()));
        }
    }
}

fn set_region(window: HWND, rows: &[Pixels]) {
    let head = size_of::<RGNDATAHEADER>();
    let bytes = head + size_of_val(rows).max(size_of::<RECT>());
    let mut data = vec![0u32; bytes.div_ceil(size_of::<u32>())];
    let bound = rows.iter().fold(RECT { left: i32::MAX, top: i32::MAX, right: i32::MIN, bottom: i32::MIN }, |all, row| RECT {
        left: all.left.min(row.left),
        top: all.top.min(row.top),
        right: all.right.max(row.right),
        bottom: all.bottom.max(row.bottom),
    });
    let header = RGNDATAHEADER {
        dwSize: head as u32,
        iType: RDH_RECTANGLES,
        nCount: rows.len() as u32,
        nRgnSize: 0,
        rcBound: if rows.is_empty() { RECT::default() } else { bound },
    };
    unsafe {
        data.as_mut_ptr().cast::<RGNDATAHEADER>().write(header);
        let first = data.as_mut_ptr().cast::<u8>().add(head).cast::<RECT>();
        for (at, row) in rows.iter().enumerate() {
            first.add(at).write(RECT { left: row.left, top: row.top, right: row.right, bottom: row.bottom });
        }
        let region = ExtCreateRegion(None, bytes as u32, data.as_ptr().cast::<RGNDATA>());
        if !region.is_invalid() && SetWindowRgn(window, Some(region), true) == 0 {
            _ = DeleteObject(region.into());
        }
    }
}

impl Panel {
    pub fn adopt(window: &impl HasWindowHandle, kind: Kind, told: Told) -> std::io::Result<Self> {
        let handle = window.window_handle().map_err(|error| std::io::Error::other(error.to_string()))?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return Err(std::io::Error::other("not a Windows window"));
        };
        Self::adopt_raw(HWND(handle.hwnd.get() as *mut _), kind, told)
    }

    pub(super) fn adopt_raw(window: HWND, kind: Kind, told: Told) -> std::io::Result<Self> {
        let inner = Rc::new(Inner {
            window,
            kind,
            told,
            alive: Cell::new(true),
            typing: Cell::new(false),
            active: Cell::new(false),
            outlines: RefCell::default(),
            brink: Cell::new(None),
            cut: RefCell::default(),
            glass: RefCell::default(),
            glazed: Cell::default(),
            borrowed: RefCell::default(),
            guard: RefCell::default(),
            waiting: RefCell::default(),
        });
        match kind {
            Kind::Normal => order::restyle(window, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE),
            Kind::Pin => {
                order::restyle(window, WS_EX_TOOLWINDOW, WS_EX_APPWINDOW | WS_EX_NOACTIVATE);
                order::without_frame(window);
            }
            _ => order::restyle(window, WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_EX_APPWINDOW),
        }
        let about = Rc::into_raw(Rc::clone(&inner));
        if !unsafe { SetWindowSubclass(window, Some(watch), SUBCLASS, about as usize) }.as_bool() {
            unsafe { Rc::decrement_strong_count(about) };
            inner.alive.set(false);
            return Err(std::io::Error::last_os_error());
        }
        let panel = Self(Rc::new(Held(inner)));
        panel.soon(move |_| {
            drop(unsafe { SetWindowPos(window, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED) });
            match kind {
                Kind::Desktop => desktop::sit(window),
                Kind::Label | Kind::Normal => order::never_topmost(window),
                _ => _ = order::set_topmost(window, true, false),
            }
        });
        Ok(panel)
    }

    pub fn soon(&self, work: impl FnOnce(&Self) + 'static) {
        if !self.alive() {
            return;
        }
        let me = Rc::downgrade(&self.0);
        self.0.0.waiting.borrow_mut().push_back(Box::new(move || {
            if let Some(held) = me.upgrade() {
                work(&Self(held));
            }
        }));
        drop(unsafe { PostMessageW(Some(self.0.0.window), SOON, WPARAM(0), LPARAM(0)) });
    }

    #[must_use]
    pub fn alive(&self) -> bool {
        self.0.0.alive.get()
    }

    #[must_use]
    pub fn scale(&self) -> f32 {
        self.0.0.scale()
    }

    #[must_use]
    pub fn frame(&self) -> Pixels {
        order::frame(self.0.0.window).unwrap_or_default()
    }

    #[must_use]
    pub fn visible(&self) -> bool {
        self.0.0.visible()
    }

    #[must_use]
    pub fn in_front(&self) -> bool {
        order::is_front(self.0.0.window)
    }

    pub fn sit_on(&self, bar: Option<isize>) {
        taskbar::sit_on(self.0.0.window, bar);
    }

    pub fn settle(&self) -> bool {
        self.alive() && desktop::settle(self.0.0.window)
    }

    pub fn show(&self, on: bool) {
        _ = unsafe { ShowWindow(self.0.0.window, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
    }

    pub fn cloak(&self, on: bool) {
        order::cloak(self.0.0.window, on);
    }

    pub fn place(&self, area: Pixels) {
        drop(unsafe { SetWindowPos(self.0.0.window, None, area.left, area.top, area.width(), area.height(), SWP_NOZORDER | SWP_NOACTIVATE) });
    }

    #[must_use]
    pub fn inside(&self) -> Pixels {
        self.0.0.client()
    }

    pub fn fit(&self, area: Pixels) {
        for _ in 0..FITS {
            let (outer, inner) = (self.frame(), self.inside());
            if inner == area {
                return;
            }
            self.place(Pixels {
                left: area.left - (inner.left - outer.left),
                top: area.top - (inner.top - outer.top),
                right: area.right + (outer.right - inner.right),
                bottom: area.bottom + (outer.bottom - inner.bottom),
            });
        }
    }

    pub fn move_to(&self, at: Point) {
        drop(unsafe { SetWindowPos(self.0.0.window, None, at.x, at.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) });
    }

    pub fn outline(&self, outlines: &[Outline]) {
        self.0.0.outlines.replace(Some(outlines.to_vec()));
        self.0.0.cut();
    }

    pub fn sit_over(&self, window: u64) {
        if self.alive() {
            beneath::sit_over(self.0.0.window, window);
        }
    }

    pub fn nearby(&self, area: Option<Outline>) {
        self.0.0.brink.set(area);
        self.0.0.cut();
    }

    pub fn keep_out_of_pictures(&self, on: bool) -> bool {
        let affinity = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        self.alive() && unsafe { SetWindowDisplayAffinity(self.0.0.window, affinity) }.is_ok()
    }

    pub fn pass_through(&self, on: bool) {
        let through = WS_EX_TRANSPARENT | WS_EX_LAYERED;
        if on { order::restyle(self.0.0.window, through, WINDOW_EX_STYLE(0)) } else { order::restyle(self.0.0.window, WINDOW_EX_STYLE(0), through) }
    }

    pub fn topmost(&self, on: bool) -> bool {
        self.0.0.guard.replace(Guard::default());
        let done = order::set_topmost(self.0.0.window, on, self.0.0.kind == Kind::Island);
        self.0.0.glass_follows();
        done
    }

    #[must_use]
    pub fn fullscreen(&self, never: &[String], before: Fullscreen) -> Fullscreen {
        if self.alive() { fullscreen::look(self.0.0.window, never, before) } else { before }
    }

    #[must_use]
    pub fn front_app(&self, before: Option<FrontApp>) -> Option<FrontApp> {
        if self.alive() { front::app(self.0.0.window, before) } else { before }
    }

    #[must_use]
    pub fn scene(&self, never: &[String], before: Fullscreen, previous: Option<FrontApp>) -> crate::SceneSample {
        crate::SceneSample {
            fullscreen: self.fullscreen(never, before),
            front: self.front_app(previous),
            front_full: None,
        }
    }

    pub fn hold_top(&self, rest: bool, over_top_bar: bool, at: Duration) -> Option<Note> {
        let rest = rest || self.0.0.kind != Kind::Island || !self.alive() || !self.visible();
        let (now, cover) = if rest {
            (Now::Rest, None)
        } else {
            match order::look(self.0.0.window, over_top_bar) {
                order::Place::Lost => (Now::Lost, None),
                order::Place::Kept(cover) => (Now::Kept, cover),
            }
        };
        let step = self.0.0.guard.borrow_mut().step(now, cover, at);
        if step.raise {
            order::set_topmost(self.0.0.window, true, false);
            self.0.0.glass_follows();
        }
        step.note
    }

    pub fn glass(&self, wanted: Option<Glazing>) -> bool {
        if wanted.is_none() {
            self.0.0.glass.replace(None);
            return true;
        }
        if self.0.0.glass.borrow().is_some() {
            return true;
        }
        let Ok(glass) = Glass::under() else { return false };
        self.0.0.glass.replace(Some(glass));
        self.0.0.glass_follows();
        true
    }

    pub fn glaze(&self, outline: Option<Outline>, opacity: f32) {
        self.0.0.glazed.set((outline, opacity));
        self.0.0.glass_follows();
    }

    pub fn take_keyboard(&self, why: Reason) -> bool {
        let window = self.0.0.window;
        if why == Reason::Hover && super::left_button_down() {
            return false;
        }
        let previous = order::front().filter(|front| *front != window);
        self.0.0.prepare_to_type();
        if !order::bring_forward(window) {
            self.0.0.stop_typing();
            return false;
        }
        self.0.0.borrowed.borrow_mut().note(why, previous.map(|front| front.0 as isize));
        drop(unsafe { SetFocus(Some(window)) });
        true
    }

    pub fn take_keyboard_from(&self, before: &Self, why: Reason) -> bool {
        let window = self.0.0.window;
        if window == before.0.0.window {
            return self.take_keyboard(why);
        }
        if !self.alive() || (why == Reason::Hover && super::left_button_down()) {
            return false;
        }
        let current = order::front().filter(|&front| front != window && front != before.0.0.window);
        if !self.0.0.transfer_keyboard(&before.0.0, why, current, order::bring_forward) {
            return false;
        }
        drop(unsafe { SetFocus(Some(window)) });
        true
    }

    #[must_use]
    pub fn lender(&self) -> Option<isize> {
        self.0.0.borrowed.borrow().lender()
    }

    #[must_use]
    pub fn came_back(&self, lender: isize) -> bool {
        order::front() == Some(HWND(lender as *mut _))
    }

    pub fn give_back_keyboard(&self, why: Reason) {
        let previous = self.0.0.borrowed.borrow_mut().take(why);
        if why == Reason::Hover && self.0.0.borrowed.borrow().holds() {
            return;
        }
        if self.in_front() {
            if let Some(previous) = previous {
                order::give_front_to(HWND(previous as *mut _));
            }
            if self.in_front() {
                order::yield_front(self.0.0.window);
            }
        }
        self.0.0.stop_typing();
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.0.let_go();
    }
}

#[cfg(test)]
mod tests;
