use app_kit::{
    Lang,
    badge::Keys,
    form::{Control, Field, Section, Value},
};
use fuyu_api::Words;
use gpui::SharedString;

use crate::{Word, spec::said};

const PREFIX: &str = "command/";

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub plugin: String,
    pub plugin_title: Words,
    pub id: String,
    pub title: Words,
    pub hint: Words,
    pub key: String,
    pub usual: String,
    pub held_by: Option<Words>,
    pub not_free: Option<NoKeys>,
}

impl Command {
    pub(crate) fn from_parts(
        plugin: &str,
        plugin_title: Words,
        command: &fuyu_api::Command,
        key: Option<&str>,
        usual: Option<&str>,
        held_by: Option<&Words>,
        refused: &[NotFree],
    ) -> Self {
        Self {
            plugin: plugin.to_owned(),
            plugin_title,
            id: command.id.clone(),
            title: command.title.clone(),
            hint: crate::island_keys::hint(plugin, &command.id),
            key: key.unwrap_or_default().to_owned(),
            usual: usual.unwrap_or_default().to_owned(),
            held_by: held_by.cloned(),
            not_free: key.and_then(|key| not_free(refused, plugin, &command.id, key)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoKeys {
    Taken,
    NotAllowed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotFree {
    pub plugin: String,
    pub command: String,
    pub key: String,
    pub why: NoKeys,
}

pub fn not_free(all: &[NotFree], plugin: &str, command: &str, key: &str) -> Option<NoKeys> {
    let keys = Keys::system_wide(key);
    let this = all.iter().find(|one| {
        one.plugin == plugin && one.command == command && Keys::system_wide(&one.key) == keys
    });
    this.map(|one| one.why)
}

pub fn key(plugin: &str, command: &str) -> SharedString {
    format!("{PREFIX}{plugin} {command}").into()
}

pub fn parts(key: &str) -> Option<(&str, &str)> {
    key.strip_prefix(PREFIX)?.split_once(' ')
}

pub fn sections(commands: &[Command], lang: Lang) -> Vec<Section> {
    let mut sections: Vec<(&str, Section)> = Vec::new();
    for command in commands {
        let field = field(command, lang);
        match sections.last_mut() {
            Some((plugin, section)) if *plugin == command.plugin => section.fields.push(field),
            _ => sections.push((
                &command.plugin,
                Section {
                    title: said(&command.plugin_title, lang),
                    hint: SharedString::default(),
                    fields: vec![field],
                },
            )),
        }
    }
    sections.into_iter().map(|(_, section)| section).collect()
}

fn field(command: &Command, lang: Lang) -> Field {
    let trouble = match (&command.held_by, command.not_free) {
        (Some(holder), _) => {
            let holder = said(holder, lang);
            Some(format!("{}{holder}", Word::HeldBy.text(lang)).into())
        }
        (None, Some(NoKeys::Taken)) => Some(Word::KeysTaken.shared(lang)),
        (None, Some(NoKeys::NotAllowed)) => Some(Word::KeysNotAllowed.shared(lang)),
        (None, None) => None,
    };
    let control = Control::Shortcut {
        value: command.key.clone().into(),
        trouble: trouble.unwrap_or_default(),
    };
    Field::new(
        key(&command.plugin, &command.id),
        said(&command.title, lang),
        control,
    )
    .help(said(&command.hint, lang))
    .default(Value::Text(command.usual.clone().into()))
}
