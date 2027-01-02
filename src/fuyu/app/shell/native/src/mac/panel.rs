use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSApplication, NSApplicationDidChangeScreenParametersNotification, NSEvent, NSView, NSWindow, NSWindowSharingType, NSWindowDidBecomeKeyNotification,
    NSWindowDidChangeBackingPropertiesNotification, NSWindowDidResignKeyNotification, NSWindowDidResizeNotification, NSWindowWillCloseNotification,
    NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceDidWakeNotification,
};
use objc2_foundation::{NSNotificationCenter, NSOperationQueue, NSPoint, NSProcessInfo};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::{
    beneath, front as program_in_front, fullscreen,
    glass::{Glass, reduce_transparency},
    keyboard::Keyboard,
    order,
    screens::{cursor, from_system, ground, left_button_down, point_from_system, screens, screens_with_ground},
    signals::{Ears, Watch, moved_to},
    space::TopSpace,
    taskbar,
};
use crate::{
    panel::{Glazing, Kind, Moment, Told},
    rules::{
        focus::{Borrowed, Reason},
        front::FrontApp,
        fullscreen::{Fullscreen, SceneSample},
        mac::{Catch, LeftButton, Sight, back_over_its_screen, plan_topmost, wants_pointer_ears},
        topmost::Note,
    },
    screen::{Pixels, Point},
    shape::Outline,
};

const FAR_AWAY: NSPoint = NSPoint::new(-100_000.0, -100_000.0);

struct Inner {
    me: Weak<Inner>,
    window: Retained<NSWindow>,
    view: Retained<NSView>,
    marker: MainThreadMarker,
    kind: Kind,
    level: isize,
    told: Told,
    alive: Cell<bool>,
    in_dock: Cell<bool>,
    on_top: Cell<bool>,
    placed: Cell<Option<Pixels>>,
    through: Cell<bool>,
    catch: Cell<Catch>,
    outlines: RefCell<Option<Vec<Outline>>>,
    brink: Cell<Option<Outline>>,
    on_brink: Cell<bool>,
    ears: RefCell<Option<Ears>>,
    glass: RefCell<Option<Glass>>,
    glazed: Cell<(Option<Outline>, f32)>,
    borrowed: RefCell<Borrowed>,
    keyboard: Rc<Keyboard>,
    space: RefCell<Option<TopSpace>>,
}

#[derive(Clone)]
pub struct Panel(Rc<Held>);

#[must_use]
pub fn keeps_out_of_pictures() -> bool {
    NSProcessInfo::processInfo().operatingSystemVersion().majorVersion < 15
}

struct Held {
    inner: Rc<Inner>,
    _watches: Vec<Watch>,
}

impl Inner {
    fn frame(&self) -> Pixels {
        from_system(self.window.frame(), ground(self.marker))
    }

    fn sync_glass(&self) {
        if let Some(glass) = self.glass.borrow().as_ref() {
            let (outline, opacity) = self.glazed.get();
            glass.follow(outline.as_ref(), opacity);
        }
    }

    fn pin_to_top_space(&self) {
        if self.alive.get() && self.kind == Kind::Island && self.on_top.get() {
            let mut slot = self.space.borrow_mut();
            if slot.is_none() {
                *slot = TopSpace::make();
            }
            if let Some(space) = slot.as_ref() {
                space.hold(self.window.windowNumber());
            }
        }
    }

    fn ensure_pointer_ears(&self) {
        let has_outlines = self.outlines.borrow().is_some();
        if !wants_pointer_ears(self.alive.get(), self.window.isVisible(), has_outlines) || self.ears.borrow().is_some() {
            return;
        }
        let weak = self.me.clone();
        let moved = Rc::new(move |button: LeftButton, window: Option<isize>| {
            if let Some(inner) = weak.upgrade() {
                let mut catch = inner.catch.get();
                catch.hear(button, window == Some(inner.window.windowNumber()));
                inner.catch.set(catch);
                inner.follow_pointer_with(button != LeftButton::Up && left_button_down());
            }
        });
        self.ears.replace(Some(Ears::open_pointer(moved)));
    }

    fn follow_pointer(&self) {
        self.follow_pointer_with(left_button_down());
    }

    fn follow_pointer_with(&self, left_down: bool) {
        if !self.alive.get() || !self.window.isVisible() {
            self.reset_catch();
            self.on_brink.set(false);
            return;
        }
        let outlines = self.outlines.borrow();
        let (frame, at) = if outlines.is_some() {
            let ground = ground(self.marker);
            let frame = from_system(self.window.frame(), ground);
            let at = if ground > 0.0 { Some(point_from_system(NSEvent::mouseLocation(), ground)) } else { cursor() };
            (frame, at)
        } else {
            (Pixels::default(), None)
        };
        let mut catch = self.catch.get();
        let caught = catch.look(Sight {
            visible: self.window.isVisible(),
            through: self.through.get(),
            outlines: outlines.as_deref(),
            frame,
            cursor: at,
            left_down,
        });
        self.catch.set(catch);
        if let Some(ignore) = caught.ignore {
            self.window.setIgnoresMouseEvents(ignore);
        }
        let local = |at: Point| Point { x: at.x.saturating_sub(frame.left), y: at.y.saturating_sub(frame.top) };
        let near = catch.lets_go() && !self.through.get() && !left_down
            && self.brink.get().zip(at).is_some_and(|(brink, at)| crate::shape::covers(&[brink], local(at)));
        let left_brink = self.on_brink.replace(near) && !near;
        if caught.turned || near || left_brink {
            self.tell_the_view();
        }
    }

    fn tell_the_view(&self) {
        let me = self.me.clone();
        let block = RcBlock::new(move || {
            if let Some(inner) = me.upgrade()
                && inner.alive.get()
            {
                let at = if inner.catch.get().lets_go() && !inner.on_brink.get() { FAR_AWAY } else { inner.window.mouseLocationOutsideOfEventStream() };
                if let Some(event) = moved_to(at, inner.window.windowNumber()) {
                    inner.view.mouseMoved(&event);
                }
            }
        });
        unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
    }

    fn catch_afresh(&self) {
        let mut catch = self.catch.get();
        catch.forget();
        self.catch.set(catch);
    }

    fn reset_catch(&self) {
        let mut catch = self.catch.get();
        catch.reset();
        self.catch.set(catch);
    }

    fn let_go(&self) {
        if self.alive.replace(false) {
            if self.in_dock.replace(false) {
                super::window::normal_in_dock(false);
            }
            self.ears.replace(None);
            self.space.replace(None);
            self.glass.replace(None);
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.inner.let_go();
    }
}

impl Panel {
    pub fn adopt(window: &impl HasWindowHandle, kind: Kind, told: Told) -> std::io::Result<Self> {
        let marker = MainThreadMarker::new().ok_or_else(|| std::io::Error::other("not on the main thread"))?;
        let handle = window.window_handle().map_err(|error| std::io::Error::other(error.to_string()))?;
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return Err(std::io::Error::other("not a Mac window"));
        };
        let view = unsafe { Retained::retain(handle.ns_view.cast::<NSView>().as_ptr()) }
            .ok_or_else(|| std::io::Error::other("the view is gone"))?;
        let window = view.window().ok_or_else(|| std::io::Error::other("the view is in no window"))?;
        let level = order::level_of(kind);
        order::dress(&window, &view, kind);
        order::draw_in_srgb(&view);
        let outlines = (kind == Kind::Island).then(Vec::new);
        let space = (kind == Kind::Island).then(TopSpace::make).flatten();
        if let Some(space) = &space {
            space.hold(window.windowNumber());
        }
        let inner = Rc::new_cyclic(|me| Inner {
            me: me.clone(),
            window,
            view,
            marker,
            kind,
            level,
            told,
            alive: Cell::new(true),
            in_dock: Cell::new(false),
            on_top: Cell::new(kind != Kind::Normal),
            placed: Cell::new(None),
            through: Cell::new(false),
            catch: Cell::default(),
            outlines: RefCell::new(outlines),
            brink: Cell::new(None),
            on_brink: Cell::new(false),
            ears: RefCell::default(),
            glass: RefCell::default(),
            glazed: Cell::default(),
            borrowed: RefCell::default(),
            keyboard: Keyboard::follow(marker),
            space: RefCell::new(space),
        });
        let watches = watch(&inner);
        if inner.outlines.borrow().is_some() {
            inner.ensure_pointer_ears();
        }
        inner.follow_pointer();
        let panel = Self(Rc::new(Held { inner, _watches: watches }));
        panel.soon(Self::reach_the_top_edge);
        Ok(panel)
    }

    fn reach_the_top_edge(&self) {
        if self.0.inner.kind == Kind::Normal {
            return;
        }
        order::take_off_the_title_bar(&self.0.inner.window, &self.0.inner.view);
        if self.0.inner.kind != Kind::Popup || !self.visible() {
            return;
        }
        let areas = screens().into_iter().map(|screen| screen.area).collect::<Vec<_>>();
        if let Some(area) = back_over_its_screen(self.frame(), &areas) {
            self.place(area);
        }
    }

    pub fn soon(&self, work: impl FnOnce(&Self) + 'static) {
        if !self.alive() {
            return;
        }
        let waiting = Cell::new(Some((Rc::downgrade(&self.0), work)));
        let block = RcBlock::new(move || {
            if let Some((held, work)) = waiting.take()
                && let Some(panel) = held.upgrade().map(Self)
                && panel.alive()
            {
                work(&panel);
            }
        });
        unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
    }

    #[must_use]
    pub fn alive(&self) -> bool {
        self.0.inner.alive.get()
    }

    #[must_use]
    pub fn scale(&self) -> f32 {
        1.0
    }

    #[must_use]
    pub fn frame(&self) -> Pixels {
        self.0.inner.frame()
    }

    #[must_use]
    pub fn visible(&self) -> bool {
        self.0.inner.window.isVisible()
    }

    #[must_use]
    pub fn in_front(&self) -> bool {
        self.0.inner.window.isKeyWindow()
    }

    pub fn sit_on(&self, bar: Option<isize>) {
        taskbar::sit_on(bar);
    }

    pub fn keep_out_of_pictures(&self, on: bool) -> bool {
        if !self.alive() {
            return false;
        }
        self.0.inner.window.setSharingType(if on { NSWindowSharingType::None } else { NSWindowSharingType::ReadOnly });
        !on || keeps_out_of_pictures()
    }

    pub fn settle(&self) -> bool {
        let Inner { window, level, kind, .. } = &*self.0.inner;
        if *kind == Kind::Normal {
            return false;
        }
        let spaces = order::spaces_of(*kind);
        if !self.alive() || (window.level() == *level && window.collectionBehavior() == spaces) {
            return false;
        }
        window.setLevel(*level);
        window.setCollectionBehavior(spaces);
        true
    }

    pub fn show(&self, on: bool) {
        if !self.alive() {
            return;
        }
        if on {
            if self.0.inner.kind == Kind::Normal {
                if !self.0.inner.in_dock.replace(true) {
                    super::window::normal_in_dock(true);
                }
                if self.0.inner.window.isMiniaturized() {
                    self.0.inner.window.deminiaturize(None);
                }
            }
            self.0.inner.catch_afresh();
            self.0.inner.window.orderFrontRegardless();
            self.0.inner.pin_to_top_space();
            self.0.inner.ensure_pointer_ears();
            self.0.inner.follow_pointer();
        } else {
            self.0.inner.ears.replace(None);
            self.0.inner.on_brink.set(false);
            self.0.inner.keyboard.passing_it_on(|| self.0.inner.window.orderOut(None));
            if self.0.inner.kind == Kind::Normal {
                self.0.inner.keyboard.forget(&self.0.inner.window);
                if self.0.inner.in_dock.replace(false) {
                    super::window::normal_in_dock(false);
                }
            }
            self.0.inner.reset_catch();
            self.give_back_canvases();
        }
    }

    pub fn give_back_canvases(&self) {
        if self.alive() {
            order::give_back_canvases(&self.0.inner.view);
        }
    }

    pub fn cloak(&self, on: bool) {
        if !self.alive() {
            return;
        }
        self.0.inner.window.setAlphaValue(if on { 0.0 } else { 1.0 });
    }

    pub fn place(&self, area: Pixels) {
        if !self.alive() {
            return;
        }
        self.0.inner.placed.set(Some(area));
        order::place_frame(&self.0.inner.window, area, ground(self.0.inner.marker));
        self.0.inner.follow_pointer();
    }

    #[must_use]
    pub fn inside(&self) -> Pixels {
        self.frame()
    }

    pub fn fit(&self, area: Pixels) {
        self.place(area);
    }

    pub fn move_to(&self, at: Point) {
        if !self.alive() {
            return;
        }
        let current = self.frame();
        self.0.inner.placed.set(Some(Pixels::new(at.x, at.y, current.width(), current.height())));
        self.0.inner.window.setFrameTopLeftPoint(NSPoint::new(f64::from(at.x), ground(self.0.inner.marker) - f64::from(at.y)));
        self.0.inner.follow_pointer();
    }

    pub fn outline(&self, outlines: &[Outline]) {
        if !self.alive() {
            return;
        }
        self.0.inner.outlines.replace(Some(outlines.to_vec()));
        self.0.inner.ensure_pointer_ears();
        self.0.inner.sync_glass();
        self.0.inner.follow_pointer();
    }

    pub fn sit_over(&self, window: u64) {
        if self.alive() {
            beneath::sit_over(&self.0.inner.window, window);
        }
    }

    pub fn nearby(&self, area: Option<Outline>) {
        self.0.inner.brink.set(area);
        if self.alive() {
            self.0.inner.follow_pointer();
        }
    }

    pub fn pass_through(&self, on: bool) {
        if !self.alive() {
            return;
        }
        self.0.inner.through.set(on);
        self.0.inner.follow_pointer();
    }

    pub fn topmost(&self, on: bool) -> bool {
        if !self.alive() {
            return false;
        }
        self.0.inner.on_top.set(on);
        let plan = plan_topmost(on, self.visible(), self.0.inner.kind == Kind::Island, self.0.inner.level, self.0.inner.placed.get());
        if !plan.pin_space {
            self.0.inner.space.replace(None);
        }
        self.0.inner.window.setLevel(plan.level);
        if let Some(area) = plan.restore_frame {
            order::place_frame(&self.0.inner.window, area, ground(self.0.inner.marker));
            self.0.inner.sync_glass();
        }
        if plan.pin_space {
            self.0.inner.pin_to_top_space();
        }
        if plan.order_front {
            self.0.inner.window.orderFrontRegardless();
            self.0.inner.pin_to_top_space();
        } else if plan.order_back {
            self.0.inner.window.orderBack(None);
        }
        self.0.inner.catch_afresh();
        self.0.inner.follow_pointer();
        true
    }

    #[must_use]
    pub fn fullscreen(&self, never: &[String], before: Fullscreen) -> Fullscreen {
        if self.alive() { fullscreen::look(self.frame(), never, before) } else { before }
    }

    #[must_use]
    pub fn front_app(&self, before: Option<FrontApp>) -> Option<FrontApp> {
        if self.alive() { program_in_front::app(self.frame(), before) } else { before }
    }

    #[must_use]
    pub fn scene(&self, never: &[String], before: Fullscreen, previous: Option<FrontApp>) -> SceneSample {
        if !self.alive() {
            return SceneSample { fullscreen: before, front: previous, front_full: None };
        }
        let inner = &self.0.inner;
        let (screens, ground) = screens_with_ground(inner.marker);
        let island = from_system(inner.window.frame(), ground);
        fullscreen::scene(island, &screens, never, before, previous)
    }

    pub fn hold_top(&self, rest: bool, _over_top_bar: bool, _at: Duration) -> Option<Note> {
        if self.0.inner.kind == Kind::Island {
            self.0.inner.follow_pointer();
        }
        if !rest && self.0.inner.kind == Kind::Island && self.alive() && self.visible() && self.0.inner.on_top.get() {
            if self.0.inner.window.level() != self.0.inner.level {
                self.0.inner.window.setLevel(self.0.inner.level);
            }
            self.0.inner.pin_to_top_space();
        }
        None
    }

    pub fn glass(&self, wanted: Option<Glazing>) -> bool {
        let inner = &self.0.inner;
        let Some(wanted) = wanted.filter(|_| self.alive() && !reduce_transparency()) else {
            inner.glass.replace(None);
            return wanted.is_none();
        };
        if inner.glass.borrow().as_ref().is_some_and(|glass| glass.is(wanted)) {
            return true;
        }
        inner.glass.replace(None);
        inner.glass.replace(Glass::under(&inner.window, wanted, inner.marker));
        inner.sync_glass();
        inner.glass.borrow().is_some()
    }

    pub fn glaze(&self, outline: Option<Outline>, opacity: f32) {
        self.0.inner.glazed.set((outline, opacity));
        self.0.inner.sync_glass();
    }

    fn make_key_window(&self) {
        order::ensure_first_responder(&self.0.inner.window, &self.0.inner.view);
        if self.0.inner.kind == Kind::Normal {
            let app = NSApplication::sharedApplication(self.0.inner.marker);
            if app.isHidden() {
                app.unhide(None);
            }
            if self.0.inner.window.isMiniaturized() {
                self.0.inner.window.deminiaturize(None);
            }
            super::window::activate_self(&app);
            self.0.inner.window.makeKeyAndOrderFront(None);
            self.0.inner.window.orderFrontRegardless();
        } else {
            self.0.inner.window.makeKeyAndOrderFront(None);
        }
    }

    fn can_take_keyboard(&self, why: Reason) -> bool {
        if !self.alive() || (why == Reason::Hover && left_button_down()) {
            return false;
        }
        if self.visible() {
            return true;
        }
        why != Reason::Hover
            && self.0.inner.kind == Kind::Normal
            && self.0.inner.in_dock.get()
            && (self.0.inner.window.isMiniaturized()
                || NSApplication::sharedApplication(self.0.inner.marker).isHidden())
    }

    pub fn take_keyboard(&self, why: Reason) -> bool {
        if !self.can_take_keyboard(why) {
            return false;
        }
        let previous = (!self.in_front()).then(order::external_front).flatten();
        self.make_key_window();
        let taken = self.in_front();
        if taken {
            self.0.inner.keyboard.taken_by(&self.0.inner.window);
            self.0.inner.borrowed.borrow_mut().note(why, previous);
        }
        taken
    }

    pub fn take_keyboard_from(&self, before: &Self, why: Reason) -> bool {
        if std::ptr::eq(&*self.0, &*before.0) {
            return self.take_keyboard(why);
        }
        if !self.can_take_keyboard(why) {
            return false;
        }
        let current = (!self.in_front() && !before.in_front()).then(order::external_front).flatten();
        self.make_key_window();
        let taken = self.in_front();
        if taken {
            let inherited = before.0.inner.borrowed.borrow_mut().take(why);
            self.0.inner.keyboard.taken_by(&self.0.inner.window);
            self.0.inner.borrowed.borrow_mut().note(why, current.or(inherited));
        }
        taken
    }

    #[must_use]
    pub fn lender(&self) -> Option<isize> {
        self.0.inner.borrowed.borrow().lender()
    }

    #[must_use]
    pub fn came_back(&self, lender: isize) -> bool {
        !self.in_front() && order::external_front() == Some(lender)
    }

    pub fn give_back_keyboard(&self, why: Reason) {
        let mut process = self.0.inner.borrowed.borrow_mut().take(why);
        if self.0.inner.kind == Kind::Normal {
            process = super::window::outside_process().or(process);
        }
        let holds_asked = self.0.inner.borrowed.borrow().holds();
        order::give_back(&self.0.inner.window, self.0.inner.marker, holds_asked, why, process);
    }
}

fn watch(inner: &Rc<Inner>) -> Vec<Watch> {
    let center = NSNotificationCenter::defaultCenter();
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    let window: &AnyObject = inner.window.as_ref();
    let on_window = |name, heard: fn(&Inner)| {
        let weak: Weak<Inner> = Rc::downgrade(inner);
        Watch::on(&center, name, Some(window), move || {
            if let Some(inner) = weak.upgrade() {
                heard(&inner);
            }
        })
    };
    let on_workspace = |name, heard: fn(&Inner)| {
        let weak: Weak<Inner> = Rc::downgrade(inner);
        Watch::on(&workspace, name, None, move || {
            if let Some(inner) = weak.upgrade() {
                heard(&inner);
            }
        })
    };
    unsafe {
        vec![
            on_window(NSWindowDidBecomeKeyNotification, |inner| (inner.told)(Moment::Activated)),
            on_window(NSWindowDidResignKeyNotification, |inner| (inner.told)(Moment::Deactivated)),
            on_window(NSWindowDidChangeBackingPropertiesNotification, |inner| {
                order::draw_in_srgb(&inner.view);
                inner.sync_glass();
                inner.catch_afresh();
                inner.follow_pointer();
                (inner.told)(Moment::Rescaled(1.0));
            }),
            on_window(NSWindowDidResizeNotification, |inner| {
                inner.sync_glass();
                inner.follow_pointer();
            }),
            on_window(NSWindowWillCloseNotification, Inner::let_go),
            Watch::on(&center, NSApplicationDidChangeScreenParametersNotification, None, {
                let weak: Weak<Inner> = Rc::downgrade(inner);
                move || {
                    if let Some(inner) = weak.upgrade()
                        && inner.alive.get()
                        && inner.window.isVisible()
                    {
                        inner.pin_to_top_space();
                        inner.catch_afresh();
                        inner.follow_pointer();
                    }
                }
            }),
            on_workspace(NSWorkspaceDidWakeNotification, |inner| {
                if inner.alive.get() && inner.window.isVisible() {
                    inner.pin_to_top_space();
                    inner.catch_afresh();
                    inner.follow_pointer();
                }
            }),
            on_workspace(NSWorkspaceActiveSpaceDidChangeNotification, |inner| {
                if inner.alive.get() && inner.window.isVisible() {
                    inner.pin_to_top_space();
                    inner.catch_afresh();
                    inner.follow_pointer();
                }
            }),
        ]
    }
}
