use std::sync::OnceLock;

use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::Threading::SetProcessShutdownParameters,
    UI::WindowsAndMessaging::{WM_ENDSESSION, WM_QUERYENDSESSION},
};

use super::message_window::{self, WindowMessages};

const SHUTDOWN_LEVEL: u32 = 0x380;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionEnd {
    Asked,
    Confirmed,
    Cancelled,
}

static ON_CHANGE: OnceLock<fn(SessionEnd)> = OnceLock::new();

fn session_change(message: u32, wparam: usize) -> Option<SessionEnd> {
    match message {
        WM_QUERYENDSESSION => Some(SessionEnd::Asked),
        WM_ENDSESSION if wparam != 0 => Some(SessionEnd::Confirmed),
        WM_ENDSESSION => Some(SessionEnd::Cancelled),
        _ => None,
    }
}

struct SessionEndWindow;

impl WindowMessages for SessionEndWindow {
    fn handle(_window: HWND, message: u32, wparam: WPARAM, _lparam: LPARAM) -> Option<LRESULT> {
        if let (Some(change), Some(on_change)) = (session_change(message, wparam.0), ON_CHANGE.get()) {
            on_change(change);
        }
        None
    }
}

pub fn watch(on_change: fn(SessionEnd)) -> Result<(), String> {
    ON_CHANGE.set(on_change).map_err(|_| "Session end is already watched.".to_string())?;
    if let Err(error) = unsafe { SetProcessShutdownParameters(SHUTDOWN_LEVEL, 0) } {
        eprintln!("could not raise the shutdown level: {error}");
    }
    std::thread::Builder::new()
        .name("session-end-watch".into())
        .spawn(|| {
            const CLASS_NAME: &str = "FuyuSessionEndWatch";
            let Ok(instance) = message_window::module_instance() else {
                return;
            };
            if message_window::register_class::<SessionEndWindow>(instance, CLASS_NAME).is_err() {
                return;
            }
            if message_window::create_tool_popup_window(instance, CLASS_NAME, "").is_ok() {
                message_window::run_message_loop();
            }
        })
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{WM_CLOSE, WM_ENDSESSION, WM_QUERYENDSESSION};

    use super::{session_change, SessionEnd};

    #[test]
    fn the_query_a_confirmed_end_and_a_cancelled_end_are_told_apart() {
        assert_eq!(session_change(WM_QUERYENDSESSION, 0), Some(SessionEnd::Asked));
        assert_eq!(session_change(WM_ENDSESSION, 1), Some(SessionEnd::Confirmed));
        assert_eq!(session_change(WM_ENDSESSION, 0), Some(SessionEnd::Cancelled));
        assert_eq!(session_change(WM_CLOSE, 1), None);
    }
}
