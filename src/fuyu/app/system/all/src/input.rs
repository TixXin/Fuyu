use std::sync::Arc;

use app_kernel::{Kernel, Listed};
#[cfg(target_os = "macos")]
use app_system_base::main_thread::MainThread;
use app_system_base::{poll::Poller, reply::owner};
use app_system_desktop::{
    apps::{self, Programs},
    windows::Covering,
};
use app_system_input::{
    clipboard::Clipboard,
    hotkey::{
        HotkeyService, Hotkeys, Keyboard, OnCommandPress, OnShortcut, Shortcut, Shortcuts, System,
    },
    pointer::{self, Cover, Look, Pointer, PointerService, Reader},
    selection::{self, Selections, SelectionsService},
};
use app_system_machine::power;
use fuyu_system_input::{
    hotkey::HotkeyV1,
    pointer::PointerMonitorV1,
    selection::{Picked, Selection, SelectionV1, Spot},
};

pub fn shortcuts(commands: Vec<Listed>) -> Vec<Shortcut> {
    let all = commands.into_iter().flat_map(|listed| {
        let (key, on_win_v) = (listed.key.filter(|_| listed.holds_key), listed.on_win_v);
        let shortcut = Shortcut {
            plugin: listed.plugin.to_string(),
            command: listed.command.id,
            key: key.clone().unwrap_or_default(),
            only_in: listed.command.only_in,
            takes_selection: listed.command.takes_selection,
            win_v: false,
        };
        let taken = on_win_v.then(|| shortcut.clone().on_win_v());
        key.map(|_| shortcut).into_iter().chain(taken)
    });
    all.collect()
}

#[cfg(windows)]
pub fn input(
    kernel: &Kernel,
    pressed: OnShortcut,
    clipboard: Option<Clipboard>,
    covering: Option<Covering>,
) -> Result<Shortcuts, String> {
    let poller = Poller::default();
    let system = System::new(Default::default(), poller.clone());
    register(kernel, Arc::new(system), poller, pressed, clipboard, covering)
}

#[cfg(target_os = "macos")]
pub fn input(
    kernel: &Kernel,
    main: MainThread,
    pressed: OnShortcut,
    clipboard: Option<Clipboard>,
    covering: Option<Covering>,
) -> Result<Shortcuts, String> {
    let keyboard = Arc::new(System::new(main));
    register(kernel, keyboard, Poller::default(), pressed, clipboard, covering)
}

fn register(
    kernel: &Kernel,
    keyboard: Arc<dyn Keyboard>,
    poller: Poller,
    pressed: OnShortcut,
    clipboard: Option<Clipboard>,
    covering: Option<Covering>,
) -> Result<Shortcuts, String> {
    let hotkeys = Arc::new(Hotkeys::new(keyboard, poller));
    let released = Arc::clone(&hotkeys);
    let selections = Arc::new(Selections::new(selection::System::new(clipboard)));
    let taker = Arc::clone(&selections);
    let press = OnCommandPress {
        front: Arc::new(|| apps::System.front()),
        select: Arc::new(move || taker.get()),
        then: pressed,
    };
    let shortcuts = Shortcuts::new(Arc::clone(&hotkeys), press);
    let pointer = pointer_of(Arc::clone(&selections), covering);
    let (mouse, picking) = (Arc::clone(&pointer), Arc::clone(&pointer));
    kernel.system(
        "pointer",
        move |plugin| pointer.release(plugin),
        move |ctx| {
            let (crossed, moved) = (Arc::clone(&mouse), Arc::clone(&mouse));
            ctx.provide::<PointerMonitorV1>(Arc::new(PointerService(mouse)))
                .own(PointerMonitorV1::region(), move |caller, (), out| {
                    crossed.watch_regions(owner(&caller), out)
                })
                .by_user()
                .own(PointerMonitorV1::moved(), move |caller, watch, out| {
                    moved.watch_moved(owner(&caller), watch, out)
                });
            Ok(())
        },
    )?;
    kernel.system(
        "selection",
        |_| {},
        move |ctx| {
            ctx.provide::<SelectionV1>(Arc::new(SelectionsService(selections)))
                .own(SelectionV1::picked(), move |caller, (), out| {
                    picking.watch_picked(owner(&caller), out)
                })
                .by_user();
            Ok(())
        },
    )?;
    kernel.system(
        "hotkey",
        move |plugin| released.release(plugin),
        move |ctx| {
            let (pressed, let_go, recorded) = (hotkeys.clone(), hotkeys.clone(), hotkeys.clone());
            ctx.provide::<HotkeyV1>(Arc::new(HotkeyService(hotkeys)))
                .own(HotkeyV1::pressed(), move |caller, (), out| {
                    pressed.pressed(owner(&caller), out)
                })
                .by_user()
                .own(HotkeyV1::released(), move |caller, (), out| {
                    let_go.released(owner(&caller), out)
                })
                .own(HotkeyV1::recorded(), move |caller, (), out| {
                    recorded.recorded(owner(&caller), out)
                });
            Ok(())
        },
    )?;
    Ok(shortcuts)
}

fn pointer_of(
    selections: Arc<Selections<selection::System>>,
    covering: Option<Covering>,
) -> Arc<Pointer> {
    let look: Look = Arc::new(move || Cover {
        locked: power::is_locked().unwrap_or(false),
        screens: covering.as_ref().map(|covering| covering()).unwrap_or_default(),
    });
    let reader: Reader = Arc::new(move |gesture| {
        let (text, bounds) = selections.highlighted()?;
        let at = Spot::new(gesture.to.0, gesture.to.1).with_bounds(bounds);
        Some(Picked::new(Selection::text(text), at).with_app(apps::System.front()))
    });
    Pointer::new(Arc::new(pointer::System), look, reader, Poller::default())
}
