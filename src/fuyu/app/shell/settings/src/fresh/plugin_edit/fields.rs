use std::{collections::BTreeMap, rc::Rc};

use app_kit::{
    Lang, Tone,
    form::{Control, Field, FormSpec, Section, Value},
    text::{Span, Text},
};
use fuyu_api::Words;
use gpui::{Context, IntoElement, SharedString, Window};

use super::{Error, FreshSettings, Input, Word, ordinary, pages, spec};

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

fn display(control: &mut Control, input: &Value) {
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

pub(super) struct Draft {
    page: SharedString,
    title: Words,
    control: Option<Control>,
}

impl From<Input> for Draft {
    fn from(input: Input) -> Self {
        let target = input.target;
        let control = (!target.path()).then(|| {
            let mut control = target.row.control;
            display(&mut control, &input.value);
            control
        });
        Self { page: target.page, title: target.field.title, control }
    }
}

fn read_only(control: Option<&Control>, lang: Lang, tone: Tone) -> Control {
    let status = |word: Word| Control::Status { text: word.shared(lang), tone };
    let Some(control) = control else { return status(Word::PluginEditHidden) };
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
    Control::Custom(Rc::new(move |_, _| {
        Text::plain("review", text.clone()).paint(tone).selectable(true).into_any_element()
    }))
}

impl Draft {
    fn row(&self, key: &str, lang: Lang) -> Field {
        Field::new(format!(" draft {key}"), spec::said(&self.title, lang), read_only(self.control.as_ref(), lang, Tone::Warn))
    }
}

impl FreshSettings {
    fn plugin_errors(&self) -> BTreeMap<String, Word> {
        let mut errors = BTreeMap::new();
        let Some(page) = pages::plugin_of(&self.at).filter(|_| self.loaded) else { return errors };
        for (plugin, failure) in &self.plugin_edit.failed {
            if plugin == page || failure.drafts.values().any(|draft| draft.page == self.at) {
                errors.insert(plugin.clone(), failure.reason);
            }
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

    pub(in crate::fresh) fn plugin_feedback(&self, lang: Lang, cx: &Context<Self>) -> Option<Text> {
        if matches!(self.at.as_ref(), pages::CORE | pages::OTHER) {
            let (plugin, _) = self.plugin_edit.failed.first_key_value()?;
            let this = cx.weak_entity();
            let action = Span::new(Word::PluginEditReturn.shared(lang)).link(plugin.clone());
            let owner = Span::new(format!(" · {plugin}"));
            return Some(Text::new("plugin-draft", [action, owner]).on_link(move |plugin, window, cx| {
                let _ = this.update(cx, |view, cx| {
                    if let Some(issue) = view.plugin_edit.failed.get(plugin.as_ref())
                        && let Some(draft) = issue.drafts.values().next() {
                        view.enter(draft.page.clone(), window, cx);
                    }
                });
            }));
        }
        self.plugin_errors().values().next().copied().or(self.plugin_edit.picker)
            .map(|why| Text::plain("plugin-problem", why.shared(lang)))
    }

    pub(in crate::fresh) fn plugin_fields(&mut self, made: &mut FormSpec, lang: Lang) {
        let mut errors = self.plugin_errors();
        let state = &mut self.plugin_edit;
        state.fields.clear();
        for section in &mut made.sections {
            let mut last_known = false;
            section.fields.retain_mut(|row| {
                let Some((plugin, key)) = spec::parts(&row.key) else { return true };
                if key == spec::RETRY && errors.contains_key(plugin) {
                    return false;
                }
                if row.control.value().is_none() { return true; }
                let Some(entry) = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin) else {
                    return true;
                };
                let Some(field) = entry.settings.iter().find(|s| s.key == key) else { return true };
                if !ordinary(field) {
                    row.blocked = Word::PluginEditLocked.shared(lang);
                    return true;
                }
                let source = self.known.plugins.get(plugin);
                let problem = match source {
                    Some(Ok(owner)) if owner.confirmed.values().contains_key(key) => None,
                    Some(Err(error)) => Some(*error),
                    _ => Some(Error::Unavailable),
                };
                if let Some(reason) = problem {
                    errors.entry(plugin.to_owned()).or_insert(message(reason));
                }
                if state.failed.contains_key(plugin) {
                    last_known = true;
                    row.default = None;
                    row.control = read_only(Some(&row.control), lang, Tone::Plain);
                } else if problem.is_some() {
                    row.blocked = Word::PluginEditLocked.shared(lang);
                } else if row.blocked.is_empty() && entry.editable(field) {
                    state.fields.insert(row.key.clone(), row.clone());
                    if let Some(pending) = state.pending.get(&row.key) {
                        display(&mut row.control, &pending.input.value);
                        row.help = if row.help.is_empty() { Word::SavingSetting.shared(lang) }
                            else { format!("{} · {}", Word::SavingSetting.text(lang), row.help).into() };
                    }
                }
                true
            });
            if last_known {
                section.title = Word::PluginEditPrevious.shared(lang);
            }
        }
        made.sections.retain(|section| !section.fields.is_empty());
        for (plugin, error) in errors.into_iter().rev() {
            let failure = state.failed.get(&plugin);
            let label = match failure {
                Some(issue) if issue.discard => Word::ReadingSetting,
                Some(_) => Word::PluginEditDiscard,
                None => Word::ReadAgain,
            };
            let heading = if failure.is_some() { Word::PluginEditDraft } else { Word::PluginSettings };
            let mut action = Field::new(format!("{RELOAD}{plugin}"), heading.shared(lang),
                Control::Button { label: label.shared(lang), tone: Tone::Plain, confirm: None });
            if failure.is_some_and(|issue| issue.discard) {
                action.blocked = Word::ReadingSetting.shared(lang);
            }
            if pages::plugin_of(&self.at) != Some(plugin.as_str()) {
                action.help = format!("{plugin} · {}", error.text(lang)).into();
            } else if self.known.plugins.get(&plugin).is_some_and(Result::is_ok) && failure.is_none() {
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
        let Some(plugin) = key.strip_prefix(RELOAD) else { return };
        if !self.rows.contains(key) { return; }
        if let Some(issue) = self.plugin_edit.failed.get_mut(plugin) {
            if issue.discard { return; }
            issue.discard = true;
        }
        self.problem = None;
        self.fill(window, cx);
        self.reload(cx);
    }
}
