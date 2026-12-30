use app_kit::form::Control;

use super::{Context, EntityId, Error, FreshSettings, Patch, Pending, SharedString, Source, State, Ticket, Value, Window, undo};
use crate::option_load::Revision;

impl Pending {
    pub(super) fn expired(&self) -> bool {
        self.removal.as_ref().is_some_and(Revision::expired)
    }

    pub(super) fn changed(&self) -> bool {
        self.removal.as_ref().is_some_and(Revision::changed)
    }
}

impl State {
    pub(super) fn repeating_removal(&self, key: &SharedString, value: &Value, form: EntityId) -> bool {
        let Some(pending) = self.pending.get(key) else { return false };
        if pending.removal.is_none() || pending.expired() || pending.input.target.form != form {
            return false;
        }
        let Some(Control::Multi { options, values }) = self.fields.get(key).map(|row| &row.control) else {
            return false;
        };
        let ([action], Value::Many(items)) = (options.as_slice(), value) else { return false };
        !values.is_empty() && !values.contains(&action.id)
            && (items.is_empty() || matches!(items.as_slice(), [id] if id == &action.id))
    }
}

impl Patch {
    pub(super) fn apply_edit(mut self, source: &dyn Source) -> Option<Result<undo::Receipt, Error>> {
        let Some(revision) = self.condition.as_ref().ok().and_then(|check| check.revision()) else {
            return Some(self.apply(source, None));
        };
        if revision.expired() { return None; }
        if let Some(error) = self.stopped.get() { return Some(Err(*error)); }
        let stopped = std::mem::take(&mut self.stopped);
        let result = self.apply(source, None);
        if let Err(error) = result {
            if revision.expired() { return None; }
            let _ = stopped.set(error);
        }
        Some(result)
    }
}

impl FreshSettings {
    pub(super) fn expired_removal(&mut self, ticket: Ticket, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugin_edit.read != ticket.read { return; }
        let Some(Ok(owner)) = self.known.plugins.get_mut(&ticket.plugin) else { return };
        let Some(form) = owner.answer(&ticket) else { return };
        let state = &mut self.plugin_edit;
        if state.pending.get(&ticket.key).is_some_and(|pending| pending.serial == ticket.serial)
            && let Some(pending) = state.pending.remove(&ticket.key)
            && pending.input.target.form == self.form.entity_id()
            && pending.changed()
        {
            state.reselect.insert(ticket.key, ticket.read);
        }
        self.finish_plugin_notice(ticket.serial, false, None, false, cx);
        self.finish_plugin_write(&ticket.plugin, form, true, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use app_kit::Lang;
    use fuyu_api::{SettingKind, SettingsOptions};
    use gpui::{AppContext, TestAppContext};
    use serde_json::json;

    use super::{Control, Pending, Revision, State, Value};
    use super::super::{Facts, Input, PluginSnapshot, Target, drafts, spec};
    use crate::tests::{entry, setting};

    #[gpui::test]
    fn an_empty_selection_is_only_a_repeat_on_the_same_pending_removal(cx: &mut TestAppContext) {
        let form = cx.new(|_| ()).entity_id();
        let other = cx.new(|_| ()).entity_id();
        let mut field = setting("modes", SettingKind::Multi, json!([]));
        field.extra.insert("options_from".into(), json!("modes"));
        let mut screen = entry("demo", vec![field]);
        screen.values.running = true;
        screen.set_current("modes", json!(["a", "b"]));
        let query = screen.query("modes").unwrap();
        assert!(screen.receive_options(query, SettingsOptions {
            key: "modes".into(), items: vec![json!("b"), json!("c")],
        }));
        let snapshot = PluginSnapshot::demo(&screen, ["modes".into()].into()).unwrap();
        let mut facts = Facts { entries: vec![screen], ..Facts::default() };
        let key = spec::key("demo", "modes");
        let row = |facts: &Facts| spec::sections(&facts.entries, Lang::Zh).into_iter()
            .flat_map(|(_, section)| section.fields).find(|row| row.key == key).unwrap();
        let initial = row(&facts);
        let Control::Multi { options, .. } = &initial.control else { panic!() };
        let action = Value::Many(vec![options[0].id.clone()]);
        let reset = initial.default.clone().unwrap();
        let target = Target {
            source: drafts::Origin::capture(&facts, &snapshot).unwrap(), page: "plugin:demo".into(),
            form, read: 0, row: initial, field: facts.entries[0].settings[0].clone(),
            session: snapshot.edits(), snapshot, issued: 0,
        };
        let mut state = State::default();
        state.fields.insert(key.clone(), row(&facts));
        let empty = Value::Many(Vec::new());
        assert!(!state.repeating_removal(&key, &empty, form));
        state.pending.insert(key.clone(), Pending {
            removal: Some(Revision::default()), serial: 1, stored: Ok(Some(json!(["b"]))),
            input: Input { target, value: action.clone().into() },
        });
        assert!(state.repeating_removal(&key, &empty, form));
        assert!(state.repeating_removal(&key, &action, form));
        assert!(!state.repeating_removal(&key, &reset, form));
        assert!(!state.repeating_removal(&key, &empty, other));
        facts.entries[0].set_current("modes", json!(["b"]));
        state.fields.insert(key.clone(), row(&facts));
        assert!(!state.repeating_removal(&key, &empty, form));
    }
}
