use std::{collections::BTreeMap, rc::Rc};

use app_kit::{
    Lang, Tone,
    form::{Control, Field, FormSpec, Section, Value},
    text::Text,
};
use fuyu_api::{Setting, Words};
use gpui::{Context, IntoElement, SharedString, Window};

use super::{Error, FreshSettings, Given, Input, Json, Word, drafts, ordinary, pages, secrets::is_secret, spec};

const RELOAD: &str = " reload ";

pub(super) fn message(error: Error) -> Word {
    match error {
        Error::NotInstalled => Word::PluginEditRemoved,
        Error::Busy => Word::PluginEditBusy,
        Error::Conflict => Word::PluginEditChanged,
        Error::Invalid(_) => Word::PluginEditInvalid,
        Error::InvalidPath => Word::PluginEditPath,
        Error::ReadFailed => Word::PluginEditRead,
        Error::TooLarge => Word::PluginEditLarge,
        Error::SaveFailed => Word::PluginEditFailed,
        Error::Unavailable => Word::PluginEditUnavailable,
    }
}

fn inline_error(error: Error, lang: Lang) -> SharedString {
    match error {
        Error::InvalidPath => spec::text(lang, "路径不符合要求，请检查文件类型和位置", "This path does not fit. Check its type and location."),
        _ => spec::text(lang, "格式不对，修改后再试", "That does not fit. Edit it and try again."),
    }
}

fn display(control: &mut Control, input: &Given) {
    let Given::Plain(input) = input else { return };
    match (control, input) {
        (Control::Toggle(now), Value::Flag(value)) => *now = *value,
        (Control::Number { value, .. } | Control::Slider { value, .. }, Value::Number(n)) => *value = *n,
        (Control::Choice { value, .. } | Control::Select { value, .. } | Control::Text { value, .. }
        | Control::Long { value, .. } | Control::Limited { value, .. } | Control::Shortcut { value, .. }
        | Control::Time { value } | Control::Date { value } | Control::Color { value }
        | Control::AutoColor { value } | Control::Path { value, .. }, Value::Text(text)) => *value = text.clone(),
        (Control::Files { paths, .. }, Value::Text(text)) => {
            *paths = (!text.is_empty()).then(|| text.clone()).into_iter().collect();
        }
        (Control::Multi { values, .. } | Control::SearchMulti { values, .. }
        | Control::Items { items: values, .. } | Control::Strings { items: values, .. }
        | Control::Files { paths: values, .. }, Value::Many(items)) => values.clone_from(items),
        _ => {}
    }
}

enum Content {
    Status(Word),
    Written(SharedString),
    Table(Words),
}

pub(super) struct Draft {
    pub(super) title: Words,
    content: Content,
}

impl From<Input> for Draft {
    fn from(input: Input) -> Self {
        let target = input.target;
        let content = match input.value {
            Given::Reset => Content::Status(Word::RestoreOne),
            Given::Table(table) => {
                let show = |lang| spec::table::written_out(&target.field, &table, lang).to_string();
                Content::Table(Words::new(show(Lang::Zh), show(Lang::En)))
            }
            Given::Plain(_) if target.path() => Content::Status(Word::PluginEditHidden),
            value => {
                let mut control = target.row.control;
                display(&mut control, &value);
                describe(&control)
            }
        };
        Self { title: target.field.title, content }
    }
}

fn describe(control: &Control) -> Content {
    let status = Content::Status;
    let options = match control {
        Control::Choice { options, .. } | Control::Select { options, .. }
        | Control::Multi { options, .. } | Control::SearchMulti { options, .. } => options.as_slice(),
        _ => &[],
    };
    let label = |id: SharedString| options.iter().find(|opt| opt.id == id)
        .map(|opt| opt.label.clone()).unwrap_or(id);
    let text = match control.value() {
        Some(Value::Flag(on)) => return status(if on { Word::NoticeOn } else { Word::NoticeOff }),
        Some(Value::Number(n)) => n.to_string().into(),
        Some(Value::Text(text)) if text.is_empty() => return status(Word::PluginEditEmpty),
        Some(Value::Many(items)) if items.is_empty() => return status(Word::PluginEditEmpty),
        _ if matches!(control, Control::Path { .. } | Control::Files { .. }) => return status(Word::PluginEditHidden),
        Some(Value::Text(text)) => label(text),
        Some(Value::Many(items)) => items.into_iter().map(label).collect::<Vec<_>>().join(" · ").into(),
        None => return status(Word::PluginEditEmpty),
    };
    Content::Written(text)
}

fn written(text: SharedString, tone: Tone) -> Control {
    Control::Custom(Rc::new(move |_, _| {
        Text::plain("review", text.clone()).paint(tone).selectable(true).into_any_element()
    }))
}

fn table_read_only(field: &Setting, table: &Json, lang: Lang, tone: Tone) -> Control {
    let text = spec::table::written_out(field, table, lang);
    if text.is_empty() { Control::Status { text: Word::PluginEditEmpty.shared(lang), tone } } else { written(text, tone) }
}

impl Content {
    fn text(&self, lang: Lang) -> SharedString {
        match self {
            Self::Status(word) => word.shared(lang),
            Self::Written(text) => text.clone(),
            Self::Table(words) => {
                let text = spec::said(words, lang);
                if text.is_empty() { Word::PluginEditEmpty.shared(lang) } else { text }
            }
        }
    }
}

impl Draft {
    pub(super) fn value(&self, lang: Lang) -> SharedString {
        self.content.text(lang)
    }

    fn row(&self, key: &str, lang: Lang) -> Field {
        Field::new(format!(" draft {key}"), spec::said(&self.title, lang), written(self.value(lang), Tone::Warn))
    }
}

impl FreshSettings {
    fn plugin_errors(&self) -> BTreeMap<String, Word> {
        let mut errors = BTreeMap::new();
        let Some(page) = pages::plugin_of(&self.at).filter(|_| self.loaded) else { return errors };
        if let Some(failure) = self.plugin_edit.failed.get(page) {
            errors.insert(page.to_owned(), failure.reason);
        }
        if let Some(Err(error)) = self.known.plugins.get(page) {
            let reason = match error {
                Error::NotInstalled => Word::PluginEditMissing,
                Error::Conflict => Word::PluginEditUnavailable,
                _ => message(*error),
            };
            errors.entry(page.to_owned()).or_insert(reason);
        } else if !self.known.plugins.contains_key(page) {
            if self.known.facts.entries.iter().any(|entry| entry.plugin == page) {
                errors.entry(page.to_owned()).or_insert(Word::PluginEditUnavailable);
            } else if page != crate::deputy::KEY && self.known.facts.card(page).is_none() {
                errors.entry(page.to_owned()).or_insert(Word::PluginEditMissing);
            }
        }
        errors
    }

    pub(in crate::fresh) fn plugin_feedback(&self, lang: Lang, _: &Context<Self>) -> Option<Text> {
        if self.at == pages::PLUGIN_LIST { return None; }
        if let Some(id) = pages::plugin_of(&self.at)
            && let Some(failure) = self.plugin_edit.failed.get(id)
            && !failure.source.current(self, id)
        {
            return Some(Text::plain("draft-unverified", spec::text(lang,
                "无法核实原安装，设置只读。请到插件列表查看草稿。",
                "Original installation unverified. Settings are read-only. Review drafts in Plugins.")));
        }
        self.plugin_errors().values().next().copied().or(self.plugin_edit.picker)
            .map(|why| Text::plain("plugin-problem", why.shared(lang)))
    }

    pub(in crate::fresh) fn plugin_fields(&mut self, made: &mut FormSpec, lang: Lang) {
        let mut errors = self.plugin_errors();
        let blocked = self.option_blocks(lang, &mut errors);
        if !blocked.is_empty() && pages::plugin_of(&self.at).is_some_and(|plugin| errors.contains_key(plugin)) {
            self.forget_topic();
        }
        let verified = pages::plugin_of(&self.at).filter(|id| self.plugin_edit.failed.get(*id)
            .is_some_and(|failure| failure.source.current(self, id)));
        let state = &mut self.plugin_edit;
        state.lang = lang;
        state.fields.clear();
        for section in &mut made.sections {
            let mut last_known = false;
            section.fields.retain_mut(|row| {
                let Some((plugin, key)) = spec::parts(&row.key) else { return true };
                if let Some(reason) = blocked.get(&row.key) {
                    row.default = None;
                    row.blocked = reason.clone();
                    if matches!(row.control, Control::Refresh { .. }) {
                        return true;
                    }
                }
                if key == spec::RETRY && errors.contains_key(plugin) {
                    return false;
                }
                let Some(entry) = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin) else {
                    return true;
                };
                let Some(field) = entry.settings.iter().find(|s| s.key == key) else { return true };
                let (table, secret) = (matches!(row.control, Control::Records { .. }), is_secret(field));
                if !secret && !table && row.control.value().is_none() { return true; }
                if !secret && !ordinary(field) {
                    row.blocked = Word::PluginEditLocked.shared(lang);
                    return true;
                }
                let source = self.known.plugins.get(plugin);
                let problem = match source {
                    Some(Ok(owner)) if secret || owner.confirmed.values().contains_key(key) => None,
                    Some(Err(error)) => Some(*error),
                    _ => Some(Error::Unavailable),
                };
                if let Some(reason) = problem {
                    errors.entry(plugin.to_owned()).or_insert(message(reason));
                }
                let is_off = state.failed.contains_key(plugin) || problem.is_some();
                if secret && is_off {
                    row.control = Control::Status { text: Word::PluginEditLocked.shared(lang), tone: Tone::Dim };
                } else if secret {
                    state.show_secret(row, lang);
                } else if table && (is_off || !row.blocked.is_empty()) {
                    last_known |= state.failed.contains_key(plugin);
                    row.wrong = SharedString::default();
                    row.control = table_read_only(field, entry.now(field), lang, Tone::Plain);
                    if problem.is_some() { row.blocked = Word::PluginEditLocked.shared(lang); }
                } else if state.failed.contains_key(plugin) {
                    last_known = true;
                    row.default = None;
                    row.control = written(describe(&row.control).text(lang), Tone::Plain);
                } else if problem.is_some() {
                    row.blocked = Word::PluginEditLocked.shared(lang);
                } else if row.blocked.is_empty() && entry.editable(field) {
                    state.fields.insert(row.key.clone(), row.clone());
                    let pending = state.pending.get(&row.key);
                    if state.reselect.get(&row.key) == Some(&state.read)
                        || pending.is_some_and(|item| item.input.target.form == self.form.entity_id() && item.changed()) {
                        row.help = Word::choices_changed(lang);
                    } else if let Some(pending) = pending.filter(|item| !item.expired()) {
                        if pending.removal.is_some() {
                            row.help = if pending.input.target.field.options == field.options {
                                Word::SavingSetting.shared(lang)
                            } else {
                                Word::saving_previous_choices(lang)
                            };
                            return true;
                        }
                        if !super::options::dynamic(field) {
                            display(&mut row.control, &pending.input.value);
                        }
                        row.help = if row.help.is_empty() { Word::SavingSetting.shared(lang) }
                            else { format!("{} · {}", Word::SavingSetting.text(lang), row.help).into() };
                    } else if let Some(invalid) = state.invalid.get(&row.key) {
                        if !state.typing.contains_key(&row.key) {
                            display(&mut row.control, &Given::Plain(invalid.value.clone()));
                        }
                        row.wrong = inline_error(invalid.error, lang);
                    }
                }
                true
            });
            if last_known {
                section.title = if verified.is_some() { Word::PluginEditPrevious } else { Word::PluginEditLocked }.shared(lang);
            }
        }
        made.sections.retain(|section| !section.fields.is_empty());
        for (plugin, error) in errors.into_iter().rev() {
            let failure = state.failed.get(&plugin).filter(|_| verified == Some(plugin.as_str()));
            let mut action = match failure {
                Some(issue) => drafts::discard_field(&self.form, &plugin, issue, lang),
                None => Field::new(format!("{RELOAD}{plugin}"), Word::PluginSettings.shared(lang),
                    Control::Button { label: Word::ReadAgain.shared(lang), tone: Tone::Plain, confirm: None }),
            };
            if !state.failed.contains_key(&plugin) && self.known.plugins.get(&plugin).is_some_and(Result::is_ok) {
                action.help = error.shared(lang);
            }
            let mut fields = vec![action];
            if let Some(issue) = failure {
                fields.extend(issue.drafts.iter().map(|(key, draft)| draft.row(key, lang)));
            }
            made.sections.insert(0, Section { fields, ..Section::default() });
        }
    }

    pub(super) fn discard_plugin(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if !self.rows.contains(key) { return; }
        let Some(plugin) = pages::plugin_of(&self.at) else { return };
        if let Some(revision) = drafts::discard_revision(key) {
            let Some(issue) = self.plugin_edit.failed.get(plugin) else { return };
            if issue.revision != revision || issue.discard || !issue.source.current(self, plugin) {
                return;
            }
            self.plugin_edit.clear_invalid(plugin);
            self.discard_revision(plugin.to_owned(), revision, window, cx);
        } else if key.strip_prefix(RELOAD) == Some(plugin) {
            self.plugin_edit.clear_invalid(plugin);
            self.problem = None;
            self.fill(window, cx);
            self.reload(cx);
        }
    }
}
