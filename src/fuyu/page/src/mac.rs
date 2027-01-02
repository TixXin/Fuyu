use std::{cell::RefCell, ffi::{CStr, CString, c_char, c_int}, io, path::Path, process::ExitCode, ptr::{NonNull, null_mut}, rc::Rc};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use nsh_engine::{App, Bundle, HostChannel};
use nsh_platform_macos::{AppOptions, AppView, Appearance, AssetBase};
use objc2::{MainThreadMarker, MainThreadOnly, msg_send, rc::Retained, runtime::AnyClass, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEvent, NSEventMask,
    NSMenu, NSMenuItem, NSScreen, NSWindow, NSWindowDidMoveNotification, NSWindowDidResizeNotification, NSWindowStyleMask, NSWindowWillCloseNotification,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSPoint, NSRect, NSSize, NSString};

use crate::talk::{Look, Order, Said, Start, leave, say};

const ESCAPE: u16 = 53;

unsafe extern "C" {
    fn sandbox_init(profile: *const c_char, flags: u64, error: *mut *mut c_char) -> c_int;
    fn sandbox_free_error(error: *mut c_char);
}

#[derive(Clone)]
struct Shown {
    window: Retained<NSWindow>,
    view: Rc<AppView>,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

fn rules(folder: &Path) -> io::Result<String> {
    let home = std::env::var("HOME").map_err(io::Error::other)?;
    let own = std::env::current_exe()?.canonicalize()?;
    let own = own.parent().ok_or_else(|| io::Error::other("the program is in no folder"))?;
    let (folder, temp) = (folder.canonicalize()?, std::env::temp_dir().canonicalize()?);
    Ok(format!(r#"(version 1)
(allow default)
(deny network*)
(deny process-fork)
(deny process-exec*)
(deny appleevent-send)
(deny file-write*)
(allow file-write* (subpath {temp:?}) (literal "/dev/null"))
(deny file-read* (subpath "/Users") (subpath {home:?}) (subpath "/Volumes"))
(allow file-read-metadata (subpath "/Users") (subpath {home:?}))
(allow file-read* (subpath {folder:?}) (subpath {own:?}) (subpath "{home}/Library/Fonts") (subpath "{home}/Library/Input Methods") (subpath "{home}/Library/Keyboard Layouts"))
"#))
}

pub fn fence(folder: &Path) -> io::Result<()> {
    let rules = CString::new(rules(folder)?)?;
    let mut error = null_mut();
    if unsafe { sandbox_init(rules.as_ptr(), 0, &mut error) } == 0 {
        return Ok(());
    }
    if error.is_null() {
        return Err(io::Error::last_os_error());
    }
    let why = unsafe { CStr::from_ptr(error) }.to_string_lossy().into_owned();
    unsafe { sandbox_free_error(error) };
    Err(io::Error::other(why))
}

pub fn order(order: Order) {
    DispatchQueue::main().exec_async(move || obey(order));
}

fn come_up(window: &NSWindow, mtm: MainThreadMarker) {
    if window.isMiniaturized() {
        window.deminiaturize(None);
    }
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    window.makeKeyAndOrderFront(None);
}

fn flush_layers() {
    if let Some(transaction) = AnyClass::get(c"CATransaction") {
        let _: () = unsafe { msg_send![transaction, flush] };
    }
}

fn obey(order: Order) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some(Shown { window, view }) = SHOWN.with_borrow(Clone::clone) else { return };
    match order {
        Order::Show if crate::ignores_show(crate::failed(), window.isVisible(), window.isMiniaturized()) => {}
        Order::Show => {
            window.displayIfNeeded();
            flush_layers();
            come_up(&window, mtm);
            window.displayIfNeeded();
            flush_layers();
            report(&window, mtm);
            say(&Said::Ready(()));
        }
        Order::Front if window.isVisible() || window.isMiniaturized() => come_up(&window, mtm),
        Order::Front => {}
        Order::Look(look) => dress(&window, &view, &look),
        Order::Title(title) => window.setTitle(&NSString::from_str(&title)),
        Order::Frame([left, top, width, height]) => {
            if let Some(frame) = frame((f64::from(left), f64::from(top)), NSSize::new(f64::from(width), f64::from(height)), mtm) {
                window.setFrame_display(frame, true);
            }
        }
        Order::Close if window.isVisible() => window.performClose(None),
        Order::Close => leave(),
    }
}

fn frame((left, top): (f64, f64), size: NSSize, mtm: MainThreadMarker) -> Option<NSRect> {
    let screens = NSScreen::screens(mtm);
    let main = screens.firstObject()?.frame().size.height;
    let wanted = NSRect::new(NSPoint::new(left, main - top - size.height), size);
    let away = |screen: &NSScreen| {
        let work = screen.visibleFrame();
        let gap = |at: f64, from: f64, to: f64| (from - at).max(at - to).max(0.0);
        gap(left, work.origin.x, work.max().x).hypot(gap(main - top, work.origin.y, work.max().y))
    };
    let screen = screens.iter().min_by(|a, b| away(a).total_cmp(&away(b)))?;
    let work = screen.visibleFrame();
    let inside = |at: f64, length: f64, from: f64, room: f64| at.min(from + room - length).max(from);
    let size = NSSize::new(size.width.min(work.size.width), size.height.min(work.size.height));
    let origin = NSPoint::new(inside(wanted.origin.x, size.width, work.origin.x, work.size.width), inside(wanted.origin.y, size.height, work.origin.y, work.size.height));
    Some(NSRect::new(origin, size))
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
    match start.place.and_then(|[left, top]| frame((f64::from(left), f64::from(top)), size.size, mtm)) {
        Some(frame) => window.setFrame_display(frame, false),
        None => window.center(),
    }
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
    SHOWN.replace(Some(Shown { window: window.clone(), view: view.clone() }));

    let center = NSNotificationCenter::defaultCenter();
    let own = window.clone();
    let moved = RcBlock::new(move |_: NonNull<NSNotification>| if own.isVisible() { report(&own, mtm) });
    let gone = RcBlock::new(|_: NonNull<NSNotification>| leave());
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
