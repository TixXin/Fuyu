use fuyu_contracts_ai::codes;
use serde_json::Value;

use crate::refusal::said;
use crate::trouble::Trouble;

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Text(String),
    Nothing,
    Over,
}

#[derive(Debug, Default)]
pub struct Answer {
    text: String,
    complete: bool,
}

impl Answer {
    pub fn is_complete(&self) -> bool {
        self.complete
    }

    pub fn line(&mut self, line: &str) -> Result<Step, Trouble> {
        let line = line.trim();
        let Some(data) = line.strip_prefix("data:").or_else(|| line.starts_with('{').then_some(line)) else {
            return Ok(Step::Nothing);
        };
        let data = data.trim();
        if data == "[DONE]" {
            self.complete = true;
            return Ok(Step::Over);
        }
        let Ok(value) = serde_json::from_str::<Value>(data) else { return Ok(Step::Nothing) };
        if value.get("error").is_some_and(|error| !error.is_null()) {
            return said(&value).map_or(Ok(Step::Nothing), Err);
        }
        let choice = &value["choices"][0];
        match choice["finish_reason"].as_str() {
            Some("length") => return Err(Trouble::new(codes::CUT_OFF)),
            Some("stop") => self.complete = true,
            Some(reason) if !reason.is_empty() => return Err(Trouble::new(codes::UNFINISHED)),
            _ => {}
        }
        let text = choice["delta"]["content"].as_str().unwrap_or_default();
        if text.is_empty() {
            return Ok(Step::Nothing);
        }
        self.text.push_str(text);
        Ok(Step::Text(text.to_owned()))
    }

    pub fn finish(&self) -> Result<String, Trouble> {
        let text = self.text.trim();
        if text.is_empty() {
            Err(Trouble::new(codes::NO_RESULT))
        } else if self.complete {
            Ok(text.to_owned())
        } else {
            Err(Trouble::new(codes::CUT_OFF))
        }
    }
}

pub fn whole(body: &str) -> Result<String, Trouble> {
    let value: Value = serde_json::from_str(body).map_err(|_| Trouble::new(codes::UNREADABLE))?;
    if let Some(trouble) = said(&value) {
        return Err(trouble);
    }
    let choice = &value["choices"][0];
    if !choice.is_object() {
        return Err(Trouble::new(codes::NO_RESULT));
    }
    match choice["finish_reason"].as_str() {
        None | Some("stop") => {}
        Some("length") => return Err(Trouble::new(codes::CUT_OFF)),
        Some(_) => return Err(Trouble::new(codes::UNFINISHED)),
    }
    let text = choice["message"]["content"].as_str().unwrap_or_default().trim();
    if text.is_empty() { Err(Trouble::new(codes::NO_RESULT)) } else { Ok(text.to_owned()) }
}
