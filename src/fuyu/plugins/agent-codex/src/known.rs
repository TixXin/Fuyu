use std::sync::Arc;

use fuyu_libs_agents::{Known, TAIL, lines, tail, timestamp};
use fuyu_system_data::fs::Fs;
use serde_json::Value;

const PACED: usize = 5;

pub fn model_name(model: &str) -> String {
    let name = model.rsplit('/').next().unwrap_or(model);
    let Some(rest) = name.strip_prefix("gpt-") else { return name.to_owned() };
    let mut parts = rest.split('-');
    let version = parts.next().unwrap_or_default();
    parts.filter(|part| !part.is_empty()).fold(format!("GPT-{version}"), |name, part| {
        let (first, rest) = part.split_at(part.chars().next().map_or(0, char::len_utf8));
        format!("{name} {}{rest}", first.to_uppercase())
    })
}

#[derive(Default)]
struct Pace {
    asked_ms: Option<u64>,
    answers: Vec<(u64, u64)>,
}

impl Pace {
    fn answered(&mut self, at: u64, tokens: u64) {
        if let Some(ms) = self.asked_ms.and_then(|from| at.checked_sub(from)).filter(|ms| *ms > 0 && tokens > 0) {
            self.answers.push((ms, tokens));
        }
        self.asked_ms = Some(at);
    }

    fn speed(&self) -> u32 {
        let (ms, tokens) = self.answers.iter().rev().take(PACED).fold((0, 0), |(ms, tokens), one| (ms + one.0, tokens + one.1));
        (tokens * 1_000 + ms / 2).checked_div(ms).and_then(|speed| u32::try_from(speed).ok()).unwrap_or(0)
    }
}

pub fn parse(text: &str) -> Known {
    let mut known = Known::default();
    let mut pace = Pace::default();
    let (mut model, mut effort) = (String::new(), String::new());
    for line in lines(text) {
        let body = &line["payload"];
        let at = timestamp(&line["timestamp"]);
        let kind = body["type"].as_str().filter(|_| line["type"] == "event_msg").or(line["type"].as_str()).unwrap_or_default();
        let (named, tried) = match kind {
            "turn_context" => (&body["model"], &body["effort"]),
            "thread_settings_applied" => (&body["thread_settings"]["model"], &body["thread_settings"]["reasoning_effort"]),
            "token_usage_record" => (&body["model"], &Value::Null),
            _ => (&Value::Null, &Value::Null),
        };
        if let Some(named) = named.as_str().filter(|named| !named.is_empty() && *named != model) {
            named.clone_into(&mut model);
            effort.clear();
        }
        if let Some(tried) = tried.as_str() {
            tried.clone_into(&mut effort);
        }
        match kind {
            "task_started" => pace.asked_ms = at,
            "compacted" => known.context_used = 0,
            "token_usage_record" => {
                let usage = &body["usage"];
                known.context_used = usage["input_tokens"].as_u64().unwrap_or(known.context_used);
                if let Some(at) = at {
                    pace.answered(at, usage["output_tokens"].as_u64().unwrap_or(0));
                }
            }
            "token_count" if body["info"].is_object() => {
                let info = &body["info"];
                known.context_window = info["model_context_window"].as_u64().unwrap_or(known.context_window);
                if let Some(used) = info["last_token_usage"]["input_tokens"].as_u64().filter(|used| *used > 0) {
                    known.context_used = used;
                }
                pace.asked_ms = at;
            }
            _ => {}
        }
    }
    if !model.is_empty() {
        known.model = if effort.is_empty() { model_name(&model) } else { format!("{} · {effort}", model_name(&model)) };
    }
    known.speed = pace.speed();
    known
}

pub async fn read(fs: Arc<dyn Fs>, record: String) -> Known {
    tail(&*fs, &record, TAIL).await.map(|text| parse(&text)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn line(second: u32, kind: &str, payload: Value) -> String {
        json!({ "timestamp": format!("2027-01-02T07:42:{second:02}.000Z"), "type": kind, "payload": payload }).to_string()
    }

    fn answer(second: u32, input: u64, output: u64) -> String {
        line(second, "token_usage_record", json!({ "model": "gpt-6.3-astra", "usage": { "input_tokens": input, "output_tokens": output } }))
    }

    fn count(second: u32, input: u64) -> String {
        line(second, "event_msg", json!({ "type": "token_count", "info": { "last_token_usage": { "input_tokens": input }, "model_context_window": 800_000 } }))
    }

    #[test]
    fn a_model_is_called_what_people_call_it() {
        for (model, name) in [("gpt-6.3-astra", "GPT-6.3 Astra"), ("openai/gpt-5.4-codex", "GPT-5.4 Codex"), ("gpt-5", "GPT-5"), ("o3", "o3")] {
            assert_eq!(model_name(model), name);
        }
    }

    #[test]
    fn the_pace_leaves_out_what_the_tools_took() {
        let text = [
            line(0, "event_msg", json!({ "type": "task_started" })),
            line(0, "turn_context", json!({ "model": "gpt-6.3-astra", "effort": "high" })),
            answer(10, 90_000, 400),
            line(39, "event_msg", json!({ "type": "token_count", "info": null })),
            count(40, 90_000),
            answer(50, 120_000, 200),
            count(50, 120_000),
        ];
        let known = parse(&text.join("\n"));
        assert_eq!((known.model.as_str(), known.speed), ("GPT-6.3 Astra · high", 30));
        assert_eq!((known.context_used, known.context_window), (120_000, 800_000));
    }

    #[test]
    fn what_the_record_does_not_say_is_left_out() {
        assert_eq!(parse("not json"), Known::default());
        let known = parse(&[count(1, 5_000), line(2, "compacted", json!({}))].join("\n"));
        assert_eq!((known.model.as_str(), known.speed, known.context_used), ("", 0, 0));
        let known = parse(&answer(3, 7_000, 90));
        assert_eq!((known.model.as_str(), known.speed, known.context_used), ("GPT-6.3 Astra", 0, 7_000));
    }
}
