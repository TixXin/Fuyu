use app_kit::{
    Lang, Opt, Tone,
    form::{Control, Field, Section},
};
use fuyu_api::Words;
use gpui::SharedString;

use crate::{Phone, Word, phones};

pub const KEY: &str = "deputy";
pub const OFF: &str = "deputy-off";
pub const HOOKS: &str = "hooks:";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deputy {
    pub chosen: Option<String>,
    pub lapsed: Option<Words>,
    pub able: Vec<(String, Words)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hook {
    pub agent: String,
    pub taker: Option<String>,
    pub able: Vec<(String, Words)>,
}

fn shown(title: &Words, lang: Lang) -> &str {
    match lang {
        Lang::Zh => &title.zh,
        Lang::En => &title.en,
    }
}

fn choices(able: &[(String, Words)], lang: Lang) -> impl Iterator<Item = Opt> {
    let named = able.iter();
    named.map(move |(id, title)| Opt::new(id.clone(), shown(title, lang).to_owned()))
}

fn answering(deputy: &Deputy, lang: Lang) -> Vec<Field> {
    if deputy.able.is_empty() && deputy.chosen.is_none() && deputy.lapsed.is_none() {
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
    } else if let Some(title) = &deputy.lapsed {
        let seen = Control::Button {
            label: Word::DeputySeen.shared(lang),
            tone: Tone::Dim,
            confirm: None,
        };
        let said = Word::DeputyLapsed.text(lang).replace("{}", shown(title, lang));
        fields.push(Field::new(OFF, said, seen).help(Word::DeputyLapsedHelp.shared(lang)));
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

pub fn section(deputy: &Deputy, paired: &[Phone], hooks: &[Hook], lang: Lang) -> Option<Section> {
    let shared = hooks.iter().filter(|hook| hook.able.len() > 1);
    let mut fields = answering(deputy, lang);
    fields.extend(phones::fields(paired, lang));
    fields.extend(shared.map(|hook| taking(hook, lang)));
    if fields.is_empty() {
        return None;
    }
    Some(Section {
        title: Word::Approvals.shared(lang),
        hint: if paired.is_empty() {
            SharedString::default()
        } else {
            Word::PhonesHint.shared(lang)
        },
        fields,
    })
}
