use super::failures::Service;
use super::request::Pieces;
use fuyu_base::user_error::UserError;

#[derive(Debug, PartialEq)]
pub enum Event {
    Text(String),
    Last(String),
    Done,
    CutOff,
    Unfinished,
    Failed(serde_json::Value),
    Nothing,
}

pub fn parse_line(line: &str) -> Event {
    let line = line.trim();
    let Some(data) = line.strip_prefix("data:").or_else(|| line.starts_with('{').then_some(line)) else { return Event::Nothing };
    let data = data.trim();
    if data == "[DONE]" {
        return Event::Done;
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(data) else { return Event::Nothing };
    if value.get("error").is_some_and(|error| !error.is_null()) {
        return Event::Failed(value);
    }
    let choice = &value["choices"][0];
    let text = choice["delta"]["content"].as_str().unwrap_or_default().to_string();
    match choice["finish_reason"].as_str() {
        Some("length") => Event::CutOff,
        Some("stop") => Event::Last(text),
        Some(reason) if !reason.is_empty() => Event::Unfinished,
        _ if text.is_empty() => Event::Nothing,
        _ => Event::Text(text),
    }
}

pub struct Answer<'a> {
    service: Service<'a>,
    on_chunk: Pieces<'a>,
    pending: Vec<u8>,
    text: String,
    complete: bool,
}

impl<'a> Answer<'a> {
    pub fn new(service: Service<'a>, on_chunk: Pieces<'a>) -> Self {
        Self { service, on_chunk, pending: Vec::new(), text: String::new(), complete: false }
    }

    pub fn feed(&mut self, chunk: &[u8]) -> Result<bool, UserError> {
        self.pending.extend_from_slice(chunk);
        while let Some(end) = self.pending.iter().position(|&byte| byte == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=end).collect();
            if !self.take(&line)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn take(&mut self, line: &[u8]) -> Result<bool, UserError> {
        match parse_line(&String::from_utf8_lossy(line)) {
            Event::Text(text) => Ok(self.push(text)),
            Event::Last(text) => {
                self.complete = true;
                Ok(text.is_empty() || self.push(text))
            }
            Event::Done => {
                self.complete = true;
                Ok(false)
            }
            Event::CutOff => Err(self.cut_off()),
            Event::Unfinished => {
                let name = self.service.name;
                Err(UserError::new("translation.unfinished", format!("{name} did not finish the translation.")).arg("service", name))
            }
            Event::Failed(answer) => self.service.said(&answer).map_or(Ok(true), Err),
            Event::Nothing => Ok(true),
        }
    }

    fn push(&mut self, text: String) -> bool {
        self.text.push_str(&text);
        let wanted = (self.on_chunk)(text);
        self.complete |= !wanted;
        wanted
    }

    fn cut_off(&self) -> UserError {
        let name = self.service.name;
        UserError::new("translation.cutOff", format!("{name} did not finish the translation; try again or shorten the text.")).arg("service", name)
    }

    pub fn finish(mut self) -> Result<String, UserError> {
        if !self.complete {
            let rest = std::mem::take(&mut self.pending);
            self.take(&rest)?;
        }
        let name = self.service.name;
        let text = self.text.trim().to_string();
        if text.is_empty() {
            return Err(UserError::new("translation.noResult", format!("{name} returned no translation.")).arg("service", name));
        }
        if self.complete { Ok(text) } else { Err(self.cut_off()) }
    }
}

pub async fn read(mut response: reqwest::Response, service: Service<'_>, on_chunk: Pieces<'_>) -> Result<String, UserError> {
    let mut answer = Answer::new(service, on_chunk);
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                if !answer.feed(&chunk)? {
                    break;
                }
            }
            Ok(None) => break,
            Err(_) if answer.complete => break,
            Err(error) => return Err(service.unread(error)),
        }
    }
    answer.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGINE: Service<'_> = Service { name: "Engine", secret: None };

    fn answer(body: &str) -> Result<String, &'static str> {
        let keep = |_: String| true;
        let mut answer = Answer::new(ENGINE, &keep);
        for chunk in body.as_bytes().chunks(7) {
            match answer.feed(chunk) {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) => return Err(error.code()),
            }
        }
        answer.finish().map_err(|error| error.code())
    }

    const HALF: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"你好\"},\"finish_reason\":null}]}\n\n";

    #[test]
    fn event_lines_give_their_text_and_the_end() {
        assert_eq!(parse_line(r#"data: {"choices":[{"delta":{"content":"你好"}}]}"#), Event::Text("你好".into()));
        assert_eq!(parse_line(r#"data: {"choices":[{"delta":{"role":"assistant"}}]}"#), Event::Nothing);
        assert_eq!(parse_line(r#"data: {"choices":[{"delta":{},"finish_reason":"length"}]}"#), Event::CutOff);
        assert_eq!(parse_line(r#"data: {"error":null,"choices":[{"delta":{"content":"好"},"finish_reason":""}]}"#), Event::Text("好".into()));
        assert_eq!(parse_line("data: [DONE]"), Event::Done);
        assert_eq!(parse_line(": keep-alive"), Event::Nothing);
    }

    #[test]
    fn an_answer_is_whole_once_the_engine_says_it_stopped() {
        assert_eq!(answer(&format!("{HALF}data: [DONE]\n\n")).as_deref(), Ok("你好"));
        assert_eq!(answer(&format!("{HALF}data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\n")).as_deref(), Ok("你好"));
    }

    #[test]
    fn a_last_line_without_a_newline_still_counts() {
        assert_eq!(answer(&format!("{HALF}data: {{\"choices\":[{{\"delta\":{{\"content\":\"吗\"}},\"finish_reason\":\"stop\"}}]}}")).as_deref(), Ok("你好吗"));
    }

    #[test]
    fn an_answer_that_ends_early_is_not_passed_off_as_whole() {
        assert_eq!(answer(HALF), Err("translation.cutOff"));
        assert_eq!(answer(&format!("{HALF}data: {{\"error\":{{\"message\":\"overloaded\"}}}}\n\n")), Err("translation.serviceDown"));
        assert_eq!(answer("{\"error\":\"no such model\"}"), Err("translation.refused"));
        assert_eq!(answer(&format!("{HALF}data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"content_filter\"}}]}}\n\ndata: [DONE]\n\n")), Err("translation.unfinished"));
        assert_eq!(answer("data: [DONE]\n\n"), Err("translation.noResult"));
    }

    #[test]
    fn a_caller_that_wants_no_more_keeps_what_it_got() {
        let first_only = |_: String| false;
        let mut answer = Answer::new(ENGINE, &first_only);
        assert!(!answer.feed(HALF.as_bytes()).unwrap());
        assert_eq!(answer.finish().unwrap(), "你好");
    }
}
