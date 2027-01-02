use std::rc::Rc;

use app_kit::{
    Lang, Tone,
    form::{Control, Field, FormSpec, Section, Value},
    text::Text,
};
use fuyu_api::{Setting, Words};
use gpui::{Context, IntoElement, SharedString, Window};

use super::{
    Error, FreshSettings, Given, Input, Json, Word, availability::Access, drafts, options, ordinary, pages,
    secrets::is_secret, spec,
};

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

fn last_value(row: &mut Field, lang: Lang) {
    let text = describe(&row.control).text(lang);
    row.default = None;
    row.blocked = SharedString::default();
    row.control = if text.chars().count() <= 24 && !text.contains(['\r', '\n']) {
        Control::Status { text, tone: Tone::Dim }
    } else {
        written(text, Tone::Plain)
    };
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
    pub(in crate::fresh) fn plugin_feedback(&self, lang: Lang, _: &Context<Self>) -> Option<Text> {
        let page = pages::plugin_of(&self.at)?;
        if self.plugin_edit.unverified_draft {
            return Some(Text::plain("draft-unverified", spec::text(lang,
                "无法核实原安装，设置只读。请到插件列表查看草稿。",
                "Original installation unverified. Settings are read-only. Review drafts in Plugins.")));
        }
        let error = match self.plugin_edit.access {
            Access::Locked(why) if self.plugin_edit.failed.contains_key(page)
                || !self.known.plugins.get(page).is_some_and(Result::is_ok) => Some(why),
            Access::Locked(_) => None,
            _ => self.plugin_edit.picker,
        };
        error.map(|why| Text::plain("plugin-problem", why.shared(lang)))
    }

    pub(in crate::fresh) fn plugin_fields(&mut self, made: &mut FormSpec, lang: Lang) {
        let at = self.at.clone();
        let Some(page) = pages::plugin_of(&at) else { return };
        let access = self.plugin_access(page);
        let blocked = self.option_blocks(lang, access);
        if let Access::Locked(why) = access {
            self.plugin_edit.keep_blocked(page, why);
            if !blocked.is_empty() { self.forget_topic(); }
        }
        self.name_refreshes(made, lang);
        let verified = self.plugin_edit.failed.get(page).is_some_and(|failure| failure.source.current(self, page));
        let entry = self.known.facts.entries.iter().find(|entry| entry.plugin == page);
        let owner = self.known.plugins.get(page).and_then(|source| source.as_ref().ok());
        let locked = matches!(access, Access::Locked(_));
        let state = &mut self.plugin_edit;
        state.access = access;
        state.unverified_draft = !verified && state.failed.contains_key(page);
        state.lang = lang;
        state.fields.clear();
        for section in &mut made.sections {
            let mut last_known = false;
            section.fields.retain_mut(|row| {
                let Some((plugin, key)) = spec::parts(&row.key) else { return true };
                if plugin != page { return true; }
                if let Some(reason) = blocked.get(&row.key) {
                    row.default = None;
                    row.blocked = reason.clone();
                    if matches!(row.control, Control::Refresh { .. }) {
                        return true;
                    }
                }
                if key == spec::RETRY && locked {
                    return false;
                }
                let Some(entry) = entry else { return true };
                if access != Access::Ready && let Some(name) = key.strip_prefix("current ")
                    && entry.settings.iter().any(|s| s.key == name && options::dynamic(s) && !entry.ready(s)) {
                    return false;
                }
                let Some(field) = entry.settings.iter().find(|s| s.key == key) else { return true };
                let (table, secret) = (matches!(row.control, Control::Records { .. }), is_secret(field));
                if !secret && !table && row.control.value().is_none() { return true; }
                if !secret && !ordinary(field) {
                    row.blocked = Word::PluginEditLocked.shared(lang);
                    return true;
                }
                let unconfirmed = !secret && owner.is_none_or(|owner| {
                    owner.confirmed.values().get(key) != Some(entry.now(field))
                });
                let is_off = locked || unconfirmed;
                let choices_off = options::dynamic(field) && matches!(access, Access::Choices(_));
                if secret && is_off {
                    row.control = Control::Status { text: Word::PluginEditLocked.shared(lang), tone: Tone::Dim };
                } else if secret {
                    state.show_secret(row, lang);
                } else if table && (is_off || !row.blocked.is_empty()) {
                    last_known |= locked;
                    row.wrong = SharedString::default();
                    row.control = table_read_only(field, entry.now(field), lang, Tone::Plain);
                } else if is_off || choices_off {
                    last_known |= locked;
                    if options::dynamic(field) {
                        row.help = field.help.as_ref().map(|help| spec::said(help, lang)).unwrap_or_default();
                    }
                    last_value(row, lang);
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
                    } else if state.submitted.contains(&row.key)
                        && let Some(input) = state.typing.get(&row.key)
                        && !super::options::dynamic(field)
                    {
                        display(&mut row.control, &input.value);
                    } else if let Some(invalid) = state.invalid.get(&row.key) {
                        if !state.typing.contains_key(&row.key) {
                            display(&mut row.control, &Given::Plain(invalid.value.clone()));
                        }
                        row.wrong = inline_error(invalid.error, lang);
                    }
                }
                if unconfirmed && !locked {
                    row.blocked = spec::text(lang, "无法核实这项设置，请重新读取", "Can’t verify this setting. Reload to try again");
                }
                true
            });
            if last_known {
                section.title = Word::PluginEditPrevious.shared(lang);
            }
        }
        made.sections.retain(|section| !section.fields.is_empty());
        if let Access::Locked(error) = access {
            let failure = state.failed.get(page).filter(|_| verified);
            let mut action = match failure {
                Some(issue) => drafts::discard_field(&self.form, page, issue, lang),
                None => Field::new(format!("{RELOAD}{page}"), Word::PluginSettings.shared(lang),
                    Control::Button { label: Word::ReadAgain.shared(lang), tone: Tone::Plain, confirm: None }),
            };
            if !state.failed.contains_key(page) && owner.is_some() {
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
