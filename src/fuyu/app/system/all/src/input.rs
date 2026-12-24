use std::sync::Arc;

use app_kernel::Kernel;
#[cfg(target_os = "macos")]
use app_system_base::main_thread::MainThread;
use app_system_base::{poll::Poller, reply::owner};
use app_system_input::hotkey::{HotkeyService, Hotkeys, Keyboard, System};
use fuyu_system_input::hotkey::HotkeyV1;

#[cfg(windows)]
pub fn input(kernel: &Kernel) -> Result<(), String> {
    let poller = Poller::default();
    let system = System::new(Default::default(), poller.clone());
    register(kernel, Arc::new(system), poller)
}

#[cfg(target_os = "macos")]
pub fn input(kernel: &Kernel, main: MainThread) -> Result<(), String> {
    register(kernel, Arc::new(System::new(main)), Poller::default())
}

fn register(kernel: &Kernel, keyboard: Arc<dyn Keyboard>, poller: Poller) -> Result<(), String> {
    let hotkeys = Arc::new(Hotkeys::new(keyboard, poller));
    let released = Arc::clone(&hotkeys);
    kernel.system(
        "hotkey",
        move |plugin| released.release(plugin),
        move |ctx| {
            let (pressed, let_go, recorded) = (hotkeys.clone(), hotkeys.clone(), hotkeys.clone());
            ctx.provide::<HotkeyV1>(Arc::new(HotkeyService(hotkeys)))
                .own(HotkeyV1::pressed(), move |caller, (), out| {
                    pressed.pressed(owner(&caller), out)
                })
                .own(HotkeyV1::released(), move |caller, (), out| {
                    let_go.released(owner(&caller), out)
                })
                .own(HotkeyV1::recorded(), move |caller, (), out| {
                    recorded.recorded(owner(&caller), out)
                });
            Ok(())
        },
    )
}
