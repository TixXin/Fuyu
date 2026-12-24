use std::sync::Arc;

use app_system_base::{Error, oneshot};
use fuyu_api::Caller;
use fuyu_system_desktop::accessibility::{Accessibility, Kind};

use super::*;

struct Fake(Result<Focused>);

impl Focus for Fake {
    fn focused(&self) -> Result<Focused> {
        self.0.clone()
    }
}

#[test]
fn the_focused_control_is_answered_and_a_failure_keeps_its_code() {
    let password = Focused {
        kind: Kind::Edit,
        password: true,
        own: false,
    };
    let service = AccessibilityService(Arc::new(Fake(Ok(password))));
    let answer = oneshot::wait(service.focused(Caller::default(), ()));
    assert_eq!(answer.ok(), Some(password));
    let service = AccessibilityService(Arc::new(Fake(Err(Error::not_found("nothing")))));
    let answer = oneshot::wait(service.focused(Caller::default(), ()));
    assert_eq!(
        answer.err().map(|failure| failure.code),
        Some("not-found".into())
    );
}
