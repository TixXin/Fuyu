use std::ops::RangeInclusive;

use serde_json::{Map, Value};

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    Invalid(String),
    Failed(String),
}

pub type Answer = Result<String, Refused>;

pub fn invalid(why: impl Into<String>) -> Refused {
    Refused::Invalid(why.into())
}

#[derive(Debug, Default, Clone)]
pub struct Args(pub Map<String, Value>);

fn is_date(text: &str) -> bool {
    text.len() == 10 && text.bytes().enumerate().all(|(at, one)| if at == 4 || at == 7 { one == b'-' } else { one.is_ascii_digit() })
}

impl Args {
    pub fn given(&self, name: &str) -> Option<&Value> {
        self.0.get(name).filter(|value| !value.is_null())
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub fn text(&self, name: &str, longest: usize) -> Result<Option<String>, Refused> {
        let Some(value) = self.given(name) else { return Ok(None) };
        let text = value.as_str().ok_or_else(|| not_a_text(name))?.trim();
        if text.chars().count() > longest {
            return Err(invalid(format!("{name} is longer than {longest} characters")));
        }
        Ok(Some(text.to_owned()).filter(|text| !text.is_empty()))
    }

    pub fn needed_text(&self, name: &str, longest: usize) -> Result<String, Refused> {
        self.text(name, longest)?.ok_or_else(|| not_a_text(name))
    }

    pub fn whole(&self, name: &str, range: RangeInclusive<u64>) -> Result<Option<u64>, Refused> {
        let Some(value) = self.given(name) else { return Ok(None) };
        let whole = value.as_u64().filter(|whole| range.contains(whole));
        whole.map(Some).ok_or_else(|| invalid(format!("{name} must be a whole number from {} to {}", range.start(), range.end())))
    }

    pub fn date(&self, name: &str) -> Result<Option<String>, Refused> {
        let Some(value) = self.given(name) else { return Ok(None) };
        let date = value.as_str().filter(|text| is_date(text));
        date.map(|date| Some(date.to_owned())).ok_or_else(|| invalid(format!("{name} must look like YYYY-MM-DD")))
    }

    pub fn text_or_null(&self, name: &str, fits: impl Fn(&str) -> bool, why: impl Fn() -> String) -> Result<Option<Value>, Refused> {
        match self.0.get(name) {
            None => Ok(None),
            Some(Value::Null) => Ok(Some(Value::Null)),
            Some(Value::String(text)) if fits(text) => Ok(Some(Value::String(text.clone()))),
            Some(_) => Err(invalid(why())),
        }
    }
}

pub fn date_or_blank(text: &str) -> bool {
    text.trim().is_empty() || is_date(text)
}

fn not_a_text(name: &str) -> Refused {
    invalid(format!("{name} must be a non-empty string"))
}
