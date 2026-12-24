use std::sync::Arc;

use app_kernel::{Kernel, Listed};
#[cfg(target_os = "macos")]
use app_system_base::main_thread::MainThread;
use app_system_base::{poll::Poller, reply::owner};
use app_system_input::hotkey::{
    HotkeyService, Hotkeys, Keyboard, OnShortcut, Shortcut, Shortcuts, System,
};
use fuyu_system_input::hotkey::HotkeyV1;

pub fn shortcuts(commands: Vec<Listed>) -> Vec<Shortcut> {
    let held = commands.into_iter().filter(|listed| listed.holds_key);
    held.filter_map(|listed| {
        Some(Shortcut {
            plugin: listed.plugin.to_string(),
            command: listed.command.id,
            key: listed.key?,
        })
    })
    .collect()
}

#[cfg(windows)]
pub fn input(kernel: &Kernel, pressed: OnShortcut) -> Result<Shortcuts, String> {
    let poller = Poller::default();
    let system = System::new(Default::default(), poller.clone());
    register(kernel, Arc::new(system), poller, pressed)
}

#[cfg(target_os = "macos")]
pub fn input(kernel: &Kernel, main: MainThread, pressed: OnShortcut) -> Result<Shortcuts, String> {
    let keyboard = Arc::new(System::new(main));
    register(kernel, keyboard, Poller::default(), pressed)
}

fn register(
    kernel: &Kernel,
    keyboard: Arc<dyn Keyboard>,
    poller: Poller,
    pressed: OnShortcut,
) -> Result<Shortcuts, String> {
    let hotkeys = Arc::new(Hotkeys::new(keyboard, poller));
    let released = Arc::clone(&hotkeys);
    let shortcuts = Shortcuts::new(Arc::clone(&hotkeys), pressed);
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
