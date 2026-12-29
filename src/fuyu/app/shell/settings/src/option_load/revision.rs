use std::{
    cell::RefCell,
    sync::{Arc, OnceLock, Weak},
    time::Instant,
};

use app_kernel::{Kernel, PluginRecord, PluginState, Status};
use fuyu_api::{Setting, SettingsQuery};

use super::{Entry, OptionLoad, Source};
use crate::store::ReadOwner;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Decision {
    Changed,
    Cancelled,
    Writing,
}

#[derive(Clone, Default)]
pub(crate) struct Revision {
    decision: Arc<OnceLock<Decision>>,
    kernel: Weak<Kernel>,
}

fn available(state: &PluginState) -> bool {
    state.saved_on() && !state.paused && !state.runtime_blocked && !state.update_pending
        && matches!(state.status, Some(Status::Running | Status::Idle | Status::Starting))
}

impl Revision {
    pub(crate) fn installed(&self, plugin: &str, source: &PluginState) -> bool {
        let Some(kernel) = self.kernel.upgrade() else { return false };
        let Some(PluginRecord::Installed(active)) = kernel.plugin_states().remove(plugin) else { return false };
        available(source) && available(&active) && source.same_package(&active) == Some(true)
    }

    pub(crate) fn admit(&self) -> bool {
        self.decision.set(Decision::Writing).is_ok()
    }

    pub(crate) fn changed(&self) -> bool {
        self.decision.get() == Some(&Decision::Changed)
    }

    pub(crate) fn expired(&self) -> bool {
        matches!(self.decision.get(), Some(Decision::Changed | Decision::Cancelled))
    }
}

struct Watch {
    plugin: String,
    read: Option<Instant>,
    installation: ReadOwner,
    query: SettingsQuery,
    field: Setting,
    decision: Weak<OnceLock<Decision>>,
}

#[derive(Default)]
pub(super) struct Watches(RefCell<Vec<Watch>>);

impl Watches {
    pub(super) fn is_empty(&self) -> bool {
        self.0.borrow().is_empty()
    }

    fn watch(&self, entry: &Entry, field: &Setting, kernel: Weak<Kernel>) -> Revision {
        let revision = Revision { kernel, ..Revision::default() };
        let Some(query) = entry.values.queried.get(&field.key).filter(|_| entry.ready(field)) else {
            let _ = revision.decision.set(Decision::Cancelled);
            return revision;
        };
        let mut watches = self.0.borrow_mut();
        watches.retain(|watch| watch.decision.strong_count() != 0);
        watches.push(Watch {
            plugin: entry.plugin.clone(),
            read: entry.values.read_at,
            installation: entry.values.read_owner.clone(),
            query: query.clone(),
            field: field.clone(),
            decision: Arc::downgrade(&revision.decision),
        });
        revision
    }

    pub(super) fn review(&self, entry: Option<&Entry>) {
        self.0.borrow_mut().retain(|watch| {
            let Some(decision) = watch.decision.upgrade() else { return false };
            if decision.get().is_some() { return false; }
            let current = entry.filter(|entry| {
                entry.plugin == watch.plugin && entry.values.read_at == watch.read
                    && entry.values.read_owner == watch.installation
                    && entry.values.queried.get(&watch.field.key) == Some(&watch.query)
                    && entry.query(&watch.field.key).as_ref() == Some(&watch.query)
            }).and_then(|entry| entry.settings.iter().find(|s| s.key == watch.field.key));
            let reason = match current {
                Some(field) if field == &watch.field => return true,
                Some(_) => Decision::Changed,
                None => Decision::Cancelled,
            };
            let _ = decision.set(reason);
            false
        });
    }
}

impl OptionLoad {
    pub(crate) fn watch_choices(&self, entry: &Entry, field: &Setting) -> Revision {
        let kernel = match self.state.source.borrow().as_deref() {
            Some(Source::Kernel(kernel)) => Arc::downgrade(kernel),
            _ => {
                let revision = Revision::default();
                let _ = revision.decision.set(Decision::Cancelled);
                return revision;
            }
        };
        self.state.watches.watch(entry, field, kernel)
    }

    pub(crate) fn cancel_removals(&self) {
        self.state.watches.review(None);
    }
}

#[cfg(test)]
mod tests {
    use fuyu_api::{SettingKind, SettingsOptions};
    use serde_json::json;

    use super::{Entry, Watches, Weak};
    use crate::tests::{entry, setting};

    fn choices() -> Entry {
        let mut modes = setting("modes", SettingKind::Multi, json!([]));
        modes.extra.insert("options_from".into(), json!("modes"));
        modes.extra.insert("depends_on".into(), json!(["on"]));
        let mut entry = entry("demo", vec![modes, setting("on", SettingKind::Toggle, json!(true)),
            setting("note", SettingKind::Text, json!(""))]);
        entry.values.running = true;
        entry.set_current("modes", json!(["a", "b"]));
        receive(&mut entry, "b");
        entry
    }

    fn receive(entry: &mut Entry, first: &str) {
        let query = entry.query("modes").unwrap();
        assert!(entry.receive_options(query, SettingsOptions {
            key: "modes".into(), items: vec![json!(first), json!("c")],
        }));
    }

    #[test]
    fn restoring_the_original_choices_does_not_restore_permission_to_remove() {
        let mut entry = choices();
        let window = Watches::default();
        let removal = window.watch(&entry, &entry.settings[0], Weak::new());
        receive(&mut entry, "a");
        window.review(Some(&entry));
        receive(&mut entry, "b");
        window.review(Some(&entry));
        assert!(!removal.admit());
        assert!(removal.changed());
        let next = window.watch(&entry, &entry.settings[0], Weak::new());
        assert!(next.admit());
    }

    #[test]
    fn only_a_replacement_in_this_window_can_preempt_a_waiting_removal() {
        let mut entry = choices();
        let first = Watches::default();
        let other = Watches::default();
        let writing = first.watch(&entry, &entry.settings[0], Weak::new());
        let waiting = other.watch(&entry, &entry.settings[0], Weak::new());
        entry.set_current("note", json!("changed"));
        receive(&mut entry, "b");
        first.review(Some(&entry));
        receive(&mut entry, "a");
        other.review(Some(&entry));
        assert!(!waiting.admit());
        assert!(writing.admit());
        first.review(Some(&entry));
        assert!(!writing.expired());
    }

    #[test]
    fn leaving_or_replacing_the_read_cancels_even_an_identical_list() {
        let mut entry = choices();
        let window = Watches::default();
        let first = window.watch(&entry, &entry.settings[0], Weak::new());
        window.review(None);
        assert!(!first.admit());
        let second = window.watch(&entry, &entry.settings[0], Weak::new());
        entry.values.read_at = Some(std::time::Instant::now());
        window.review(Some(&entry));
        assert!(!second.admit());
    }
}
