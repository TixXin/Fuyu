use app_kit::{
    Lang, Opt, Tone,
    form::{Control, Field, Section},
};
use fuyu_api::Words;
use gpui::SharedString;

use crate::Word;

pub const KEY: &str = "deputy";
pub const OFF: &str = "deputy-off";
pub const HOOKS: &str = "hooks:";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deputy {
    pub chosen: Option<String>,
    pub able: Vec<(String, Words)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hook {
    pub agent: String,
    pub taker: Option<String>,
    pub able: Vec<(String, Words)>,
}

fn choices(able: &[(String, Words)], lang: Lang) -> impl Iterator<Item = Opt> {
    able.iter().map(move |(id, title)| {
        let shown = match lang {
            Lang::Zh => &title.zh,
            Lang::En => &title.en,
        };
        Opt::new(id.clone(), shown.clone())
    })
}

fn answering(deputy: &Deputy, lang: Lang) -> Vec<Field> {
    if deputy.able.is_empty() && deputy.chosen.is_none() {
        return Vec::new();
    }
    let nobody = Opt::new("", Word::Nobody.shared(lang));
    let options = Control::Select {
        options: std::iter::once(nobody)
            .chain(choices(&deputy.able, lang))
            .collect(),
        value: deputy.chosen.clone().unwrap_or_default().into(),
        search: false,
    };
    let mut fields = vec![
        Field::new(KEY, Word::DeputyAsk.shared(lang), options).help(Word::DeputyHelp.shared(lang)),
    ];
    if deputy.chosen.is_some() {
        let off = Control::Button {
            label: Word::DeputyOff.shared(lang),
            tone: Tone::Warn,
            confirm: None,
        };
        fields.push(Field::new(OFF, Word::DeputyStop.shared(lang), off));
    }
    fields
}

fn taking(hook: &Hook, lang: Lang) -> Field {
    let options = Control::Select {
        options: choices(&hook.able, lang).collect(),
        value: hook.taker.clone().unwrap_or_default().into(),
        search: false,
    };
    Field::new(
        format!("{HOOKS}{}", hook.agent),
        format!("{} {}", hook.agent, Word::HookAsk.text(lang)),
        options,
    )
}

pub fn section(deputy: &Deputy, hooks: &[Hook], lang: Lang) -> Option<Section> {
    let shared = hooks.iter().filter(|hook| hook.able.len() > 1);
    let mut fields = answering(deputy, lang);
    fields.extend(shared.map(|hook| taking(hook, lang)));
    if fields.is_empty() {
        return None;
    }
    Some(Section {
        title: Word::Approvals.shared(lang),
        hint: SharedString::default(),
        fields,
    })
}
