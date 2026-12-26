use app_kit::{
    Lang,
    form::{Control, Field, Value},
};

use crate::Word;

pub const PREFIX: &str = "phone-allows:";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Phone {
    pub public: String,
    pub name: String,
    pub fingerprint: String,
    pub since: String,
    pub may_allow: bool,
}

pub trait Phones: Send + Sync + 'static {
    fn list(&self) -> Vec<Phone>;

    fn let_allow(&self, public: &str, may: bool) -> Result<(), String>;
}

pub fn fields(phones: &[Phone], lang: Lang) -> Vec<Field> {
    let field = |phone: &Phone| {
        let same = phones.iter().filter(|other| other.name == phone.name);
        let name = if same.count() > 1 {
            let short: String = phone.fingerprint.chars().take(4).collect();
            Word::PhoneSameName
                .text(lang)
                .replace("{name}", &phone.name)
                .replace("{print}", &short)
        } else {
            phone.name.clone()
        };
        let help = Word::PhoneHelp
            .text(lang)
            .replace("{print}", &phone.fingerprint)
            .replace("{since}", &phone.since);
        let title = Word::PhoneAsk.text(lang).replace("{}", &name);
        Field::new(
            format!("{PREFIX}{}", phone.public),
            title,
            Control::Toggle(phone.may_allow),
        )
        .help(help)
        .default(Value::Flag(false))
    };
    phones.iter().map(field).collect()
}
