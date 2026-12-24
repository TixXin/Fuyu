use app_kit::{
    Lang,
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
    pub key: String,
    pub usual: String,
    pub held_by: Option<Words>,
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
    let trouble = command.held_by.as_ref().map(|holder| {
        let holder = said(holder, lang);
        format!("{}{holder}", Word::HeldBy.text(lang)).into()
    });
    let control = Control::Shortcut {
        value: command.key.clone().into(),
        trouble: trouble.unwrap_or_default(),
    };
    Field::new(
        key(&command.plugin, &command.id),
        said(&command.title, lang),
        control,
    )
    .default(Value::Text(command.usual.clone().into()))
}
