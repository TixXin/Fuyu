use std::io::Write;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PROTOCOL: u32 = 1;
const MESSAGE_BYTES: usize = 256 * 1024;

#[derive(Debug, PartialEq, Deserialize)]
pub struct Look {
    pub dark: bool,
    pub base: [u8; 3],
    pub theme: Value,
    pub seen: Value,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct Start {
    pub folder: String,
    pub file: String,
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub place: Option<[i32; 2]>,
    pub look: Look,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Told {
    Start(Box<Start>),
    Data(Value),
    Look(Box<Look>),
    Frame([i32; 4]),
    Title(String),
    Front(()),
    Quit(()),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Said {
    Hello { version: &'static str, protocol: u32 },
    Ready(()),
    Send(Value),
    Frame([i32; 4]),
    Log(String),
    Closed(()),
}

#[derive(Debug)]
pub enum Order {
    Show,
    Front,
    Look(Box<Look>),
    Frame([i32; 4]),
    Title(String),
    Close,
}

pub fn read(line: &str) -> Option<Told> {
    serde_json::from_str(line).ok()
}

fn line(said: &Said) -> Option<String> {
    let text = serde_json::to_string(said).ok()?;
    (text.len() <= MESSAGE_BYTES + 64).then_some(text)
}

pub fn leave() -> ! {
    say(&Said::Closed(()));
    std::process::exit(0)
}

pub fn say(said: &Said) {
    let Some(text) = line(said) else {
        return say(&Said::Log("a message over 256 KB was not sent".to_owned()));
    };
    let mut out = std::io::stdout().lock();
    if writeln!(out, "{text}").and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn fuyu_says_one_known_thing_a_line() {
        let start = json!({ "start": {
            "folder": "/p", "file": "main.js", "title": "t", "width": 760.0, "height": 540.0, "place": [-40, 30],
            "look": { "dark": true, "base": [1, 2, 3], "theme": {}, "seen": { "dark": true } },
        } });
        assert!(matches!(read(&start.to_string()), Some(Told::Start(start)) if start.look.base == [1, 2, 3] && start.place == Some([-40, 30])));
        assert_eq!(read(r#"{"data":{"a":1}}"#), Some(Told::Data(json!({ "a": 1 }))));
        assert_eq!(read(r#"{"quit":null}"#), Some(Told::Quit(())));
        assert_eq!(read(r#"{"frame":[1,2,300,400]}"#), Some(Told::Frame([1, 2, 300, 400])));
        for wrong in ["", "{}", "quit", r#"{"open":"x"}"#] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn what_the_page_says_stays_on_one_line_and_under_the_limit() {
        assert_eq!(line(&Said::Hello { version: "1.0.0", protocol: 1 }).unwrap(), r#"{"hello":{"version":"1.0.0","protocol":1}}"#);
        assert_eq!(line(&Said::Ready(())).unwrap(), r#"{"ready":null}"#);
        assert!(!line(&Said::Send(json!("a\nb"))).unwrap().contains('\n'));
        assert!(line(&Said::Send(json!("a".repeat(MESSAGE_BYTES - 2)))).is_some());
        assert!(line(&Said::Send(json!("a".repeat(MESSAGE_BYTES + 64)))).is_none());
    }
}
