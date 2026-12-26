use std::time::Duration;
#[cfg(windows)]
use std::thread;

const SETTLE: Duration = Duration::from_millis(30);

fn delta(amount: i32, sideways: bool) -> i32 {
    if sideways { amount } else { amount.saturating_neg() }
}

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::scroll;

#[cfg(windows)]
pub fn scroll(at: (i32, i32), amount: i32, sideways: bool) -> bool {
    use windows::Win32::{
        Foundation::POINT,
        UI::{
            Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput},
            WindowsAndMessaging::{GetCursorPos, SetCursorPos},
        },
    };

    let mut back = POINT::default();
    let had = unsafe { GetCursorPos(&mut back) }.is_ok();
    if unsafe { SetCursorPos(at.0, at.1) }.is_err() {
        return true;
    }
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: delta(amount, sideways) as u32,
                dwFlags: if sideways { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
    thread::sleep(SETTLE);
    if had {
        drop(unsafe { SetCursorPos(back.x, back.y) });
    }
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn further_along_is_down_or_to_the_right() {
        assert_eq!(super::delta(360, false), -360);
        assert_eq!(super::delta(360, true), 360);
        assert_eq!(super::delta(-180, false), 180);
    }
}
