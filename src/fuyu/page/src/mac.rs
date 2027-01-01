use std::{cell::RefCell, process::ExitCode, ptr::NonNull, rc::Rc};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use nsh_engine::{App, Bundle, HostChannel};
use nsh_platform_macos::{AppOptions, AppView, Appearance, AssetBase};
use objc2::{MainThreadMarker, MainThreadOnly, msg_send, rc::Retained, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEvent, NSEventMask,
    NSMenu, NSMenuItem, NSScreen, NSWindow, NSWindowDidMoveNotification, NSWindowDidResizeNotification, NSWindowStyleMask, NSWindowWillCloseNotification,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSPoint, NSRect, NSSize, NSString};

use crate::talk::{Look, Order, Said, Start, say};

const ESCAPE: u16 = 53;

thread_local! {
    static WINDOW: RefCell<Option<Retained<NSWindow>>> = const { RefCell::new(None) };
}

pub fn order(order: Order) {
    DispatchQueue::main().exec_async(move || obey(&order));
}

fn come_up(window: &NSWindow, mtm: MainThreadMarker) {
    if window.isMiniaturized() {
        window.deminiaturize(None);
    }
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    window.makeKeyAndOrderFront(None);
}

fn obey(order: &Order) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some(window) = WINDOW.with_borrow(Clone::clone) else { return };
    match order {
        Order::Show if window.isVisible() => {}
        Order::Show => {
            come_up(&window, mtm);
            report(&window, mtm);
            say(&Said::Ready(()));
        }
        Order::Front => come_up(&window, mtm),
        Order::Close => window.performClose(None),
    }
}

fn report(window: &NSWindow, mtm: MainThreadMarker) {
    let frame = window.frame();
    let Some(main) = NSScreen::screens(mtm).firstObject() else { return };
    let top = main.frame().size.height - frame.origin.y - frame.size.height;
    say(&Said::Frame([frame.origin.x, top, frame.size.width, frame.size.height].map(|side| side.round() as i32)));
}

fn menus(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let edit = NSMenu::new(mtm);
    for (name, action, key) in [
        ("Undo", sel!(undo:), "z"),
        ("Redo", sel!(redo:), "Z"),
        ("Cut", sel!(cut:), "x"),
        ("Copy", sel!(copy:), "c"),
        ("Paste", sel!(paste:), "v"),
        ("Select All", sel!(selectAll:), "a"),
        ("Close", sel!(performClose:), "w"),
    ] {
        unsafe { edit.addItemWithTitle_action_keyEquivalent(&NSString::from_str(name), Some(action), &NSString::from_str(key)) };
    }
    let bar = NSMenu::new(mtm);
    for menu in [NSMenu::new(mtm), edit] {
        let item = NSMenuItem::new(mtm);
        item.setSubmenu(Some(&menu));
        bar.addItem(&item);
    }
    bar
}

fn is_composing(window: &NSWindow) -> bool {
    window.firstResponder().is_some_and(|first| unsafe {
        let asks: bool = msg_send![&*first, respondsToSelector: sel!(hasMarkedText)];
        asks && msg_send![&*first, hasMarkedText]
    })
}

fn closes(event: &NSEvent, window: &NSWindow, mtm: MainThreadMarker) -> bool {
    let has_popup = || window.childWindows().is_some_and(|open| open.iter().any(|one| one.isVisible()));
    event.keyCode() == ESCAPE && !event.isARepeat() && event.window(mtm).is_some_and(|own| &*own == window) && !has_popup() && !is_composing(window)
}

fn dress(window: &NSWindow, view: &AppView, look: &Look) {
    view.set_appearance(if look.dark { Appearance::Dark } else { Appearance::Light });
    if let Err(error) = view.set_theme_overrides(Some(&look.theme.to_string())) {
        log::warn!("the colours were not taken: {error}");
    }
    let name = unsafe { if look.dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
    window.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
    let [red, green, blue] = look.base.map(|part| f64::from(part) / 255.0);
    window.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, 1.0)));
}

pub fn run(start: Start, bundle: Bundle, host: HostChannel) -> ExitCode {
    let Some(mtm) = MainThreadMarker::new() else { return ExitCode::FAILURE };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.setMainMenu(Some(&menus(mtm)));
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable;
    let size = NSRect::new(NSPoint::ZERO, NSSize::new(start.width, start.height));
    let window = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), size, style, NSBackingStoreType::Buffered, false) };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str(&start.title));
    window.setFrame_display(size, false);
    window.center();
    nsh_platform_macos::set_ui_sets(vec![nsh_base::registry()]);
    let mut options = AppOptions {
        asset_base: Some(AssetBase::Directory(start.folder.into())),
        app_id: "com.tixxin.fuyu-page".into(),
        title: start.title,
        host,
        storage: Some(crate::forgetful()),
        ..Default::default()
    };
    options.limits.memory_bytes = crate::SCRIPT_BYTES;
    let view: Rc<AppView> = AppView::new(mtm, options);
    let Some(content) = window.contentView() else { return ExitCode::FAILURE };
    let inside = view.view();
    inside.setFrame(content.bounds());
    content.addSubview(&inside);
    dress(&window, &view, &start.look);
    WINDOW.replace(Some(window.clone()));

    let center = NSNotificationCenter::defaultCenter();
    let own = window.clone();
    let moved = RcBlock::new(move |_: NonNull<NSNotification>| if own.isVisible() { report(&own, mtm) });
    let gone = RcBlock::new(|_: NonNull<NSNotification>| std::process::exit(0));
    let _watching = unsafe {
        [
            center.addObserverForName_object_queue_usingBlock(Some(NSWindowDidMoveNotification), Some(&window), None, &moved),
            center.addObserverForName_object_queue_usingBlock(Some(NSWindowDidResizeNotification), Some(&window), None, &moved),
            center.addObserverForName_object_queue_usingBlock(Some(NSWindowWillCloseNotification), Some(&window), None, &gone),
        ]
    };
    let own = window.clone();
    let keys = RcBlock::new(move |event: NonNull<NSEvent>| {
        if closes(unsafe { event.as_ref() }, &own, mtm) {
            own.performClose(None);
            return std::ptr::null_mut();
        }
        event.as_ptr()
    });
    let _keys = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &keys) };
    view.load(App::Js(bundle));
    window.makeFirstResponder(Some(&inside));
    app.run();
    ExitCode::SUCCESS
}
