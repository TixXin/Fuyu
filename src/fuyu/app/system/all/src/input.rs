use std::sync::Arc;

use app_kernel::{Kernel, Listed};
#[cfg(target_os = "macos")]
use app_system_base::main_thread::MainThread;
use app_system_base::{poll::Poller, reply::owner};
use app_system_desktop::apps::{self, Programs};
use app_system_input::{
    clipboard::Clipboard,
    hotkey::{
        HotkeyService, Hotkeys, Keyboard, OnCommandPress, OnShortcut, Shortcut, Shortcuts, System,
    },
    selection::{self, Selections, SelectionsService},
};
use fuyu_system_input::{hotkey::HotkeyV1, selection::SelectionV1};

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
) -> Result<Shortcuts, String> {
    let poller = Poller::default();
    let system = System::new(Default::default(), poller.clone());
    register(kernel, Arc::new(system), poller, pressed, clipboard)
}

#[cfg(target_os = "macos")]
pub fn input(
    kernel: &Kernel,
    main: MainThread,
    pressed: OnShortcut,
    clipboard: Option<Clipboard>,
) -> Result<Shortcuts, String> {
    let keyboard = Arc::new(System::new(main));
    register(kernel, keyboard, Poller::default(), pressed, clipboard)
}

fn register(
    kernel: &Kernel,
    keyboard: Arc<dyn Keyboard>,
    poller: Poller,
    pressed: OnShortcut,
    clipboard: Option<Clipboard>,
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
    kernel.system(
        "selection",
        |_| {},
        move |ctx| {
            ctx.provide::<SelectionV1>(Arc::new(SelectionsService(selections)));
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
