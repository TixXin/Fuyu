use std::{collections::BTreeMap, mem};

use app_kit::form::{Form, FormTyped, RecordEdit, Value};
use fuyu_api::SettingKind;
use gpui::{Context, Entity, SharedString, Window};

use super::{Edits, Issue, Json, Patch, SettingsWindow, editable, records, spec};
use crate::Entry;

pub(super) enum Input {
    Field(SharedString, Value),
    Row(SharedString, RecordEdit),
    Clear(SharedString),
    Reset(SharedString),
}

impl Input {
    fn key(&self) -> &SharedString {
        match self {
            Self::Field(key, _) | Self::Row(key, _) | Self::Clear(key) | Self::Reset(key) => key,
        }
    }

    fn draft(&self) -> Option<Json> {
        match self {
            Self::Field(_, value) | Self::Row(_, RecordEdit::Cell { value, .. }) => Some(match value {
                Value::Text(t) => Json::from(t.to_string()),
                Value::Number(n) => Json::from(*n),
                Value::Flag(b) => Json::from(*b),
                Value::Many(items) => Json::from(items.iter().map(ToString::to_string).collect::<Vec<_>>()),
            }),
            _ => None,
        }
    }

    fn supersedes(&self, old: &Self) -> bool {
        if self.key() != old.key() { return false; }
        match (self, old) {
            (Self::Row(_, RecordEdit::Reset), _) => true,
            (Self::Row(_, RecordEdit::Remove(id)), Self::Row(_, RecordEdit::Cell { id: was, .. })) => id == was,
            (Self::Row(_, RecordEdit::Cell { id, column, .. }), Self::Row(_, RecordEdit::Cell { id: was, column: col, .. })) => {
                id == was && column == col
            }
            (Self::Row(..), _) => false,
            _ => true,
        }
    }
}

pub(super) fn apply(entry: &mut Entry, inputs: &[Input]) -> Result<Edits, Issue> {
    let mut tables = Edits::new();
    let mut edits = Edits::new();
    let row = |input: &&Input| matches!(input, Input::Row(..));
    for input in inputs.iter().filter(row).chain(inputs.iter().filter(|input| !row(input))) {
        stage(entry, input, &mut edits, &mut tables)?;
    }
    records::finish(entry, tables, &mut edits)?;
    Ok(edits)
}

fn stage(entry: &mut Entry, input: &Input, edits: &mut Edits, tables: &mut Edits) -> Result<(), Issue> {
    let (plugin, name) = spec::parts(input.key()).ok_or(Issue::Invalid)?;
    if plugin != entry.plugin { return Err(Issue::Invalid); }
    let field = editable(entry, name).ok_or(Issue::Invalid)?;
    let path = matches!(field.kind, SettingKind::File | SettingKind::Folder);
    let edit = match input {
        Input::Clear(_) if path => None,
        Input::Reset(_) if super::reset::resettable(field) => None,
        Input::Clear(_) | Input::Reset(_) => return Err(Issue::Invalid),
        Input::Field(_, Value::Text(text)) if path && text.is_empty()
            && field.details().is_ok_and(|details| !details.multiple) => None,
        Input::Field(_, value) if field.kind == SettingKind::Multi && field.extra.contains_key("options_from") => {
            let Some(value) = spec::checked_value(entry, field, value) else { return Ok(()) };
            Some(value)
        }
        Input::Field(_, value) => Some(spec::stored(field, value).ok_or(Issue::Invalid)?),
        Input::Row(_, edit) => return records::stage(entry, field, edit, tables),
    };
    let value = edit.as_ref().unwrap_or(&field.default).clone();
    entry.values.drafts.remove(name);
    entry.values.insert(name.to_owned(), value);
    edits.insert(name.to_owned(), edit);
    Ok(())
}

impl SettingsWindow {
    pub(in crate::window) fn show_review(&mut self, why: SharedString) {
        let mut message = why.to_string();
        if !self.review.is_empty() {
            message.push_str(&spec::text(self.lang, " 未保存的草稿：", " Unsaved drafts: "));
            for (key, draft) in &self.review {
                if key.starts_with("record ") || draft.as_ref().and_then(Json::as_array)
                    .is_some_and(|rows| rows.iter().any(Json::is_object)) {
                    message.push_str(&spec::text(self.lang, " 列表", " List"));
                    continue;
                }
                let text = match draft {
                    Some(value) => value.to_string(),
                    None => spec::text(self.lang, "恢复默认", "Reset to default").to_string(),
                };
                message.push_str(&format!(" {key} = {}", text.chars().take(160).collect::<String>()));
                if text.chars().count() > 160 { message.push('…'); }
            }
        }
        self.problem = Some(message.into());
    }

    pub(super) fn retire_inputs(&mut self) {
        let mut found = false;
        for (key, input) in mem::take(&mut self.forms.typing) {
            self.half_typed.remove(key.as_str());
            if let Some(value) = input.draft() {
                self.review.insert(key, Some(value));
                found = true;
            }
        }
        for entry in &self.facts.entries {
            for (name, value) in &entry.values.drafts {
                self.review.insert(format!("{} {name}", entry.plugin), Some(value.clone()));
                found = true;
            }
        }
        if found {
            self.show_review(spec::text(self.lang, "这一页刚刷新了，看一眼你写到一半的内容", "Form refreshed. Review your drafts."));
        }
    }

    pub(in crate::window) fn note_plugin_input(
        &mut self, form: &Entity<Form>, event: &FormTyped, cx: &mut Context<Self>,
    ) -> bool {
        let Some(value) = &event.value else {
            if let Some(Input::Row(_, RecordEdit::Cell { value, .. })) = self.forms.typing.get(event.key.as_ref())
                && form.read(cx).cell_edit(&event.key, value)
                    .and_then(|(action, edit)| self.table_key(&action, &edit))
                    .is_none_or(|key| !self.table_installed(&key))
            {
                return true;
            }
            self.forms.typing.remove(event.key.as_ref());
            self.half_typed.remove(&event.key);
            return true;
        };
        if let Some((action, edit)) = form.read(cx).cell_edit(&event.key, value) {
            if let Some(key) = self.table_key(&action, &edit) && self.table_installed(&key) {
                let input = Input::Row(key, edit);
                self.forms.typing.retain(|_, old| !input.supersedes(old));
                self.forms.typing.insert(event.key.to_string(), input);
            }
            return true;
        }
        if event.key.starts_with("record ") { return true; }
        if !self.plugin_key(&event.key) { return false; }
        if self.editable_plugin_field(&event.key).is_none() {
            self.unavailable();
            cx.notify();
            return true;
        }
        self.half_typed.insert(event.key.clone(), value.clone());
        self.forms.typing.insert(event.key.to_string(), Input::Field(event.key.clone(), value.clone()));
        true
    }

    pub(in crate::window) fn unavailable(&mut self) {
        self.problem = Some(spec::text(self.lang, "没有可用的插件设置快照，未保存。请刷新。", "No plugin settings snapshot. Nothing saved. Refresh the form."));
    }

    fn batch(&mut self, plugin: &str, inputs: Vec<Input>) -> Option<Patch> {
        let Some(owner) = self.forms.owners.get_mut(plugin) else {
            self.unavailable();
            return None;
        };
        let Some(entry) = self.facts.entries.iter_mut().find(|e| e.plugin == plugin) else {
            self.unavailable();
            return None;
        };
        let mut shown = entry.clone();
        owner.project(&mut shown);
        let has_rows = inputs.iter().any(|input| matches!(input, Input::Row(..)));
        let edits = match apply(&mut shown, &inputs) {
            Ok(edits) => edits,
            Err(why) if has_rows => {
                if matches!(why, Issue::Blocked) {
                    entry.values.drafts = shown.values.drafts;
                }
                self.problem = Some(why.message(self.lang));
                return None;
            }
            Err(why) => {
                for draft in &inputs {
                    if self.editable_plugin_field(draft.key()).is_some() && let Some(value) = draft.draft() {
                        self.review.insert(draft.key().to_string(), Some(value));
                    }
                }
                self.show_review(why.message(self.lang));
                return None;
            }
        };
        entry.values.drafts = shown.values.drafts;
        if has_rows {
            let invalid = spec::text(self.lang, "检查列表的数量、格式和重复值", "Check the list size, format and duplicate values.");
            let blocked = Issue::Blocked.message(self.lang);
            if !entry.values.drafts.is_empty() {
                let held = entry.settings.iter().any(|s| entry.values.drafts.get(&s.key).is_some_and(|value| s.accepts(value)));
                self.problem = Some(if held { blocked } else { invalid });
            } else if self.problem.as_ref().is_some_and(|why| *why == invalid || *why == blocked) {
                self.problem = None;
            }
        }
        if edits.is_empty() { return None; }
        if let [Input::Row(key, RecordEdit::Reset)] = inputs.as_slice()
            && let Some((_, name)) = spec::parts(key)
            && !owner.overridden(name)
        {
            return None;
        }
        if let Some(Err(why)) = owner.tail.get() {
            let message = why.message(self.lang);
            for (name, value) in edits {
                self.review.insert(format!("{plugin} {name}"), value);
            }
            self.show_review(message);
            return None;
        }
        Some(owner.queue(edits))
    }

    pub(in crate::window) fn finish_plugins(&mut self) -> Vec<Patch> {
        let mut groups: BTreeMap<String, Vec<Input>> = BTreeMap::new();
        for (key, input) in mem::take(&mut self.forms.typing) {
            self.half_typed.remove(key.as_str());
            if let Some((plugin, _)) = spec::parts(input.key()) {
                groups.entry(plugin.to_owned()).or_default().push(input);
            }
        }
        groups.into_iter().filter_map(|(plugin, inputs)| self.batch(&plugin, inputs)).collect()
    }

    pub(super) fn submit(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) {
        let Some((plugin, _)) = spec::parts(input.key()) else { return };
        let plugin = plugin.to_owned();
        self.forms.typing.retain(|key, previous| {
            if !input.supersedes(previous) { return true; }
            self.half_typed.remove(key.as_str());
            false
        });
        if let Some(patch) = self.batch(&plugin, vec![input]) {
            self.send_patch(window, cx, patch);
        } else {
            self.rebuild(window, cx);
        }
    }

    pub(in crate::window) fn change_plugin(&mut self, key: &str, value: &Value, window: &mut Window, cx: &mut Context<Self>) {
        self.submit(Input::Field(key.to_owned().into(), value.clone()), window, cx);
    }

    pub(in crate::window) fn change_row(&mut self, key: &SharedString, edit: &RecordEdit, window: &mut Window, cx: &mut Context<Self>) {
        if !self.plugin_form_visible(window) { return; }
        let target = self.table_key(key, edit);
        let reset = matches!(edit, RecordEdit::Reset);
        if reset && !self.allow_record_reset(target.as_ref().unwrap_or(key), window, cx) { return; }
        let Some(key) = target else { return };
        if !reset && !self.table_installed(&key) { return; }
        self.submit(Input::Row(key, edit.clone()), window, cx);
    }

    pub(in crate::window) fn clear_paths(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.submit(Input::Clear(key.clone()), window, cx);
    }
}
