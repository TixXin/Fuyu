use app_kernel::Kernel;

use super::{AUDIO, App, Arc, Bindings, Bridge, Key, LiveOrigin, LiveValue, SCREEN};

const CHANNEL_LIMIT: usize = 256;

impl Bindings {
    fn clear_readings(&mut self, plugin: &Arc<str>, cx: &mut App) {
        self.reading_runs.remove(plugin);
        self.channels.retain(|(owner, name), source| {
            if owner != plugin { return true; }
            source.seq = None;
            source.now = None;
            source.show(name, cx);
            !source.watchers.is_empty()
        });
    }

    pub(super) fn expire(&mut self, plugin: &Arc<str>, kernel: Option<&Kernel>, cx: &mut App) {
        if self.reading_runs.get(plugin).is_some_and(|origin| !origin.is_current(kernel, plugin)) {
            self.clear_readings(plugin, cx);
        }
    }

    fn full(&self, plugin: &Arc<str>) -> bool {
        self.channels.range((plugin.clone(), String::new())..)
            .take_while(|((owner, _), _)| owner == plugin)
            .filter(|(_, source)| source.seq.is_some())
            .nth(CHANNEL_LIMIT - 1).is_some()
    }

    fn put(&mut self, channel: &Key, seq: u64, value: LiveValue) -> bool {
        let (plugin, name) = channel;
        if name.is_empty() || name.len() > 256 || matches!(name.as_str(), AUDIO | SCREEN) {
            return false;
        }
        if let Some(source) = self.channels.get_mut(channel) && source.seq.is_some() {
            return source.put(seq, value);
        }
        if self.full(plugin) { return false; }
        let Some(live) = super::reading(value) else { return false };
        let source = self.channels.entry(channel.clone()).or_default();
        source.seq = Some(seq);
        source.now = Some(live);
        true
    }
}

impl Bridge {
    pub(in crate::plugins) fn readings_ready(&self, kernel: &Kernel, cx: &mut App) {
        let mut bindings = self.bindings.borrow_mut();
        let plugins: Vec<_> = bindings.reading_runs.keys().cloned().collect();
        for plugin in plugins {
            bindings.expire(&plugin, Some(kernel), cx);
        }
    }

    pub(in crate::plugins) fn expire_readings(&self, plugin: &Arc<str>, cx: &mut App) {
        self.bindings.borrow_mut().expire(plugin, self.kernel().as_deref(), cx);
    }

    pub(in crate::plugins) fn live_reading(
        &self, plugin: Arc<str>, origin: LiveOrigin, name: String, seq: u64, value: LiveValue, cx: &mut App,
    ) {
        let current = origin.is_current(self.kernel().as_deref(), &plugin);
        let mut bindings = self.bindings.borrow_mut();
        let prior = bindings.reading_runs.get(&plugin);
        if !current {
            if prior.is_some_and(|prior| prior.same_run(&origin)) {
                bindings.clear_readings(&plugin, cx);
            }
            return;
        }
        if prior.is_some_and(|prior| !prior.same_run(&origin)) {
            bindings.clear_readings(&plugin, cx);
        }
        let channel = (plugin, name);
        if bindings.put(&channel, seq, value) {
            bindings.reading_runs.entry(channel.0.clone()).or_insert(origin);
            bindings.changed(&channel, false, cx);
        }
    }

    #[cfg(test)]
    pub(in crate::plugins) fn live_put(&self, plugin: Arc<str>, name: String, seq: u64, value: LiveValue, cx: &mut App) {
        let mut bindings = self.bindings.borrow_mut();
        let channel = (plugin, name);
        if bindings.put(&channel, seq, value) {
            bindings.changed(&channel, false, cx);
        }
    }
}
