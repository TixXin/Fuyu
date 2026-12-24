use objc2_app_kit::NSWorkspace;

use crate::rules::front::{Front, FrontKind};

#[must_use]
pub fn front() -> Option<Front> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    Some(Front { id: app.processIdentifier() as isize, kind: FrontKind::Plain })
}
