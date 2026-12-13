use std::collections::BTreeSet;

pub(crate) fn start() {
    super::service::start_worker();
}

pub(crate) fn wake() {
    super::service::wake_worker();
}

pub(crate) fn settings_changed(keys: &BTreeSet<&'static str>) {
    super::service::settings_changed(keys);
}
