mod comfort;
mod desktop;
mod glide;
mod panel;
mod rules;
mod screen;
mod shape;
mod taskbar;
mod toast;
mod toast_gone;
mod tray;
pub mod wallpaper;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

#[cfg(target_os = "macos")]
use mac as system;
#[cfg(windows)]
use win as system;

pub use comfort::{Comfort, low_power};
pub use desktop::{Desk, Seen};
pub use glide::{Edges, Pace, Still};
#[cfg(windows)]
pub use glide::Glider;
#[cfg(target_os = "macos")]
pub use mac::{Glider, haptic, menu, space};
pub use panel::{Glazing, Kind, Moment, Press, Told};
pub use rules::{focus::Reason, front::{Front, FrontApp, FrontKind, OpenApp}, fullscreen::Fullscreen, topmost::Note};
pub use rules::fullscreen::SceneSample;
pub use screen::{Pixels, Point, Screen, Spot, nearest};
pub use shape::Outline;
pub use system::{Panel, Signals, comfort, covered, cursor, desks, front, front_spot, give_back_canvases, in_dock, keeps_out_of_pictures, left_button_down, open_apps, screens, screens_with_backing, shift_down, taskbars, to_front, window_at};
#[cfg(windows)]
pub use win::taskbar_at_top;
pub use taskbar::{Taskbar, TaskbarPart};
pub use toast::{Toast, ToastButton, ToastIdentity, ToastPermission, ToastTold, Toasts, shows_words_when_locked, toast_permission};
pub use toast_gone::forget as forget_toast_identity;
pub use tray::{Icon, Row, Tray, TrayTold, context_menu};
#[cfg(target_os = "macos")]
pub use tray::StatusItem;
