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

pub(super) trait WindowStep {
    fn is_minimized(&self) -> bool;
    fn unminimize(&self) -> bool;
    fn make_main(&self) -> bool;
    fn raise(&self) -> bool;
}

pub(super) fn lift_window(window: &impl WindowStep) -> bool {
    if window.is_minimized() {
        window.unminimize();
    }
    let main = window.make_main();
    let raised = window.raise();
    main || raised
}

pub(super) fn activate_window(
    window: Option<&impl WindowStep>,
    raised: bool,
    activate: impl FnOnce(bool) -> bool,
) -> bool {
    let activated = activate(raised);
    if activated && raised && let Some(window) = window {
        let _ = window.raise();
    }
    activated
}

pub(super) fn may_reopen(path: &str, running: usize) -> bool {
    let path = path.trim_end_matches('/').to_ascii_lowercase();
    running == 1 && path.ends_with(".app")
}
