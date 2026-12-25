use crate::taskbar::Taskbar;

pub(super) fn sit_on(_: Option<isize>) {}

#[must_use]
pub fn taskbars() -> Vec<Taskbar> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_has_no_windows_taskbars_to_host_a_strip() {
        sit_on(Some(1));
        sit_on(None);
        assert!(taskbars().is_empty());
    }
}
