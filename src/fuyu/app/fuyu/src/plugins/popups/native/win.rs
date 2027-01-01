use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

pub fn lets_come_up(process: u32) {
    if let Err(error) = unsafe { AllowSetForegroundWindow(process) } {
        log::info!("plugins: a page may open behind other windows: {error}");
    }
}
