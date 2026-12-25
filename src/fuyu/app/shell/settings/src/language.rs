use app_kit::{
    Lang, Opt,
    form::{Control, Field, Section, Value},
};
use app_shell_core::settings::Language;
use gpui::SharedString;

use crate::row::{Choice, say};

pub const KEY: &str = "language";
const SYSTEM: &str = "system";

const LANGUAGES: [(Language, Choice); 3] = [
    (Language::System, (SYSTEM, "跟随系统", "Follow the system")),
    (Language::Chinese, ("zh", "中文", "中文")),
    (Language::English, ("en", "English", "English")),
];

pub fn section(now: Language, lang: Lang) -> Section {
    let named = |(_, (id, zh, en)): &(Language, Choice)| Opt::new(*id, say((zh, en), lang));
    let picked = LANGUAGES.iter().find(|(one, _)| *one == now);
    let control = Control::Choice {
        options: LANGUAGES.iter().map(named).collect(),
        value: picked.map_or(SYSTEM, |(_, (id, ..))| *id).into(),
        cards: false,
    };
    let help = (
        "插件跟着换，手上的事做完就重开一下",
        "Plugins switch too, each restarting once it is done with its work",
    );
    let field = Field::new(KEY, say(("语言", "Language"), lang), control)
        .help(say(help, lang))
        .default(Value::Text(SYSTEM.into()));
    Section {
        title: SharedString::default(),
        hint: SharedString::default(),
        fields: vec![field],
    }
}

pub fn read(value: &Value) -> Option<Language> {
    let Value::Text(id) = value else { return None };
    let picked = LANGUAGES.iter().find(|(_, (one, ..))| *one == id.as_ref());
    picked.map(|(language, _)| *language)
}
