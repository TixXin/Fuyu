use std::sync::{Mutex, PoisonError};

static OVERRIDE: Mutex<Option<(Vec<String>, Vec<String>)>> = Mutex::new(None);

pub(super) fn get() -> Option<(Vec<String>, Vec<String>)> {
    OVERRIDE.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub(super) fn set(value: Option<(Vec<String>, Vec<String>)>) {
    *OVERRIDE.lock().unwrap_or_else(PoisonError::into_inner) = value;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_device_use_override_sets_and_clears() {
        set(Some((vec!["FaceTime".into()], vec!["Discord".into()])));
        assert_eq!(get(), Some((vec!["FaceTime".into()], vec!["Discord".into()])));
        set(None);
        assert_eq!(get(), None);
    }
}
