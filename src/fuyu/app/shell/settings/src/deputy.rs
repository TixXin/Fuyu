use app_kit::{
    Lang, Opt, Tone,
    form::{Control, Field, Section},
};
use fuyu_api::Words;
use gpui::SharedString;

use crate::Word;

pub const KEY: &str = "deputy";
pub const OFF: &str = "deputy-off";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deputy {
    pub chosen: Option<String>,
    pub able: Vec<(String, Words)>,
}

pub fn section(deputy: &Deputy, lang: Lang) -> Option<Section> {
    if deputy.able.is_empty() && deputy.chosen.is_none() {
        return None;
    }
    let nobody = Opt::new("", Word::Nobody.shared(lang));
    let able = deputy.able.iter().map(|(id, title)| {
        let shown = match lang {
            Lang::Zh => &title.zh,
            Lang::En => &title.en,
        };
        Opt::new(id.clone(), shown.clone())
    });
    let choice = Control::Select {
        options: std::iter::once(nobody).chain(able).collect(),
        value: deputy.chosen.clone().unwrap_or_default().into(),
        search: false,
    };
    let mut fields = vec![
        Field::new(KEY, Word::DeputyAsk.shared(lang), choice).help(Word::DeputyHelp.shared(lang)),
    ];
    if deputy.chosen.is_some() {
        let off = Control::Button {
            label: Word::DeputyOff.shared(lang),
            tone: Tone::Warn,
            confirm: None,
        };
        fields.push(Field::new(OFF, Word::DeputyStop.shared(lang), off));
    }
    Some(Section {
        title: Word::Approvals.shared(lang),
        hint: SharedString::default(),
        fields,
    })
}
