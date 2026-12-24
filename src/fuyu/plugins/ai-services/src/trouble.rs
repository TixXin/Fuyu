use std::collections::BTreeMap;

use fuyu_contracts_ai::translator::{self, Name};
use fuyu_contracts_ai::{ai, codes};
use fuyu_plugin::api::Failure;
use fuyu_plugin::{Texts, parse_texts};

use crate::providers::Provider;
use crate::redact::reason;

pub const KEY: &str = "translation.key";
pub const KEY_STORE: &str = "translation.keyStore";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trouble {
    pub code: &'static str,
    pub status: Option<u16>,
    pub origin: String,
    pub said: String,
    pub raw: String,
}

impl Trouble {
    pub fn new(code: &'static str) -> Self {
        Self { code, ..Self::default() }
    }

    pub fn told(mut self, secret: Option<&str>) -> Self {
        self.said = reason(&std::mem::take(&mut self.raw), secret);
        self
    }

    pub fn untold(mut self) -> Self {
        self.raw.clear();
        self
    }

    pub fn about_an_answer(mut self) -> Self {
        self.code = match self.code {
            codes::NO_RESULT => codes::NO_ANSWER,
            codes::CUT_OFF | codes::UNFINISHED => codes::ASK_CUT_OFF,
            other => other,
        };
        self
    }
}

#[derive(Clone, Default)]
pub struct Words {
    texts: BTreeMap<String, String>,
    chinese: bool,
}

impl Words {
    pub fn of(texts: Texts, locale: &str) -> Self {
        let chinese = locale.starts_with("zh");
        let source = if chinese { texts.zh } else { texts.en };
        Self { texts: parse_texts(source).unwrap_or_default(), chinese }
    }

    fn get(&self, key: &str) -> String {
        self.texts.get(key).cloned().unwrap_or_else(|| key.to_owned())
    }

    pub fn of_two(&self, name: &Name) -> String {
        if self.chinese { name.zh.clone() } else { name.en.clone() }
    }

    pub fn provider(&self, provider: &Provider) -> String {
        self.get(&format!("provider.{}", provider.id))
    }

    pub fn failure(&self, trouble: &Trouble, service: &str) -> Failure {
        let max = match trouble.code {
            codes::ASK_TOO_LONG => ai::MAX_CHARS,
            codes::ASK_PICTURE => ai::MAX_IMAGES,
            _ => translator::MAX_CHARS,
        };
        let status = trouble.status.map(|status| status.to_string()).unwrap_or_default();
        let message = self
            .get(trouble.code)
            .replace("{max}", &max.to_string())
            .replace("{status}", &status)
            .replace("{origin}", &trouble.origin)
            .replace("{service}", service);
        let message = if trouble.said.is_empty() {
            message
        } else {
            self.get("failure.said").replace("{message}", &message).replace("{said}", &trouble.said)
        };
        Failure::new(trouble.code, message)
    }
}
