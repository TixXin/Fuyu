mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use app_system_base::Result;
use fuyu_system_desktop::accessibility::Focused;

pub use service::AccessibilityService;

pub trait Focus: Send + Sync {
    fn focused(&self) -> Result<Focused>;
}

#[cfg(test)]
mod tests;
