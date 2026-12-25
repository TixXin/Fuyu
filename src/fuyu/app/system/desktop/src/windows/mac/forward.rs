use app_system_base::{Error, Result};

pub(super) trait Reach {
    fn trusted(&mut self) -> bool;
    fn raise(&mut self) -> Option<bool>;
    fn activate(&mut self) -> bool;
}

pub(super) fn bring_forward(reach: &mut impl Reach) -> Result<()> {
    if !reach.trusted() {
        return if reach.activate() {
            Ok(())
        } else {
            Err(Error::os_permission(
                "accessibility",
                "macOS needs it to switch windows",
            ))
        };
    }
    let raised = reach.raise() == Some(true);
    if reach.activate() || raised {
        Ok(())
    } else {
        Err(Error::failed("macOS did not bring the window forward"))
    }
}
