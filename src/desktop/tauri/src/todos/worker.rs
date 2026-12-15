use std::collections::BTreeSet;

pub(crate) fn start() {
    super::service::start_worker();
}

pub(crate) fn stop() {
    super::service::stop_worker();
}

pub(crate) fn is_running() -> bool {
    super::service::worker_running()
}

pub(crate) fn settings_changed(keys: &BTreeSet<&'static str>) {
    super::service::settings_changed(keys);
}
