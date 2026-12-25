use app_system_base::{Error, Result};

pub(super) trait Reach {
    fn trusted(&mut self) -> bool;
    fn raise(&mut self) -> Option<bool>;
    fn activate(&mut self) -> bool;
    fn reopen(&mut self) -> bool;
}

pub(super) fn bring_forward(in_sight: bool, reach: &mut impl Reach) -> Result<()> {
    if !reach.trusted() {
        let activated = reach.activate();
        let reopened = !in_sight && reach.reopen();
        return if activated || reopened {
            Ok(())
        } else {
            Err(Error::os_permission(
                "accessibility",
                "macOS needs it to switch windows",
            ))
        };
    }
    let raised = reach.raise();
    let activated = reach.activate();
    let reopened = !in_sight && raised.is_none() && reach.reopen();
    if activated || reopened || raised == Some(true) {
        Ok(())
    } else {
        Err(Error::failed("macOS did not bring the window forward"))
    }
}

pub(super) fn may_reopen(path: &str, running: usize) -> bool {
    let path = path.trim_end_matches('/').to_ascii_lowercase();
    running == 1 && path.ends_with(".app")
}
