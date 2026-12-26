use crate::words::Word;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum InputKind {
    #[default]
    Text,
    Password,
    Number,
    Time,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Self { min: f64::NEG_INFINITY, max: f64::INFINITY, step: 1.0 }
    }
}

pub fn number_text(value: f64) -> String {
    let rounded = (value * 1e6).round() / 1e6;
    if rounded == 0.0 { "0".to_owned() } else { rounded.to_string() }
}

pub(crate) fn minutes(text: &str) -> Option<u32> {
    let text = text.trim().replace('：', ":");
    let (hour, minute) = match text.split_once(':') {
        Some((hour, minute)) if minute.len() == 2 => (hour.to_owned(), minute.to_owned()),
        None if (3..=4).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit()) => (text[..text.len() - 2].to_owned(), text[text.len() - 2..].to_owned()),
        _ => return None,
    };
    if hour.is_empty() || hour.len() > 2 || !hour.bytes().chain(minute.bytes()).all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let (hour, minute) = (hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

pub(crate) fn time_text(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

fn number(text: &str) -> Option<f64> {
    let plain: String = text.trim().chars().map(|letter| match letter {
        '０'..='９' => char::from_digit(letter as u32 - '０' as u32, 10).unwrap_or(letter),
        '．' | '。' => '.',
        '－' => '-',
        _ => letter,
    }).collect();
    plain.parse::<f64>().ok().filter(|value| value.is_finite())
}

impl InputKind {
    pub(crate) fn tidy(self, text: &str, limits: &Limits) -> Result<String, Word> {
        if text.trim().is_empty() && self != Self::Text && self != Self::Password {
            return Ok(String::new());
        }
        match self {
            Self::Text | Self::Password => Ok(text.to_owned()),
            Self::Number => {
                let value = number(text).ok_or(Word::NotNumber)?;
                if value < limits.min {
                    Err(Word::TooSmall)
                } else if value > limits.max {
                    Err(Word::TooBig)
                } else {
                    Ok(number_text(value))
                }
            }
            Self::Time => minutes(text).map(time_text).ok_or(Word::NotTime),
        }
    }

    pub(crate) fn stepped(self, text: &str, limits: &Limits, by: f64) -> Option<String> {
        match self {
            Self::Number => {
                let step = if limits.step > 0.0 { limits.step } else { 1.0 };
                let start = number(text).unwrap_or(if limits.min.is_finite() { limits.min } else { 0.0 });
                Some(number_text((start + by * step).clamp(limits.min, limits.max.max(limits.min))))
            }
            Self::Time => {
                let day = 24 * 60;
                let now = i64::from(minutes(text).unwrap_or(0));
                Some(time_text(u32::try_from((now + by as i64).rem_euclid(day)).unwrap_or(0)))
            }
            Self::Text | Self::Password => None,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Past {
    lines: Vec<String>,
    at: Option<usize>,
    draft: String,
}

const KEPT: usize = 50;

impl Past {
    pub fn add(&mut self, line: &str) {
        self.at = None;
        if line.trim().is_empty() || self.lines.last().is_some_and(|last| last == line) {
            return;
        }
        self.lines.push(line.to_owned());
        if self.lines.len() > KEPT {
            self.lines.remove(0);
        }
    }

    pub fn walking(&self) -> bool {
        self.at.is_some()
    }

    pub fn stay(&mut self) {
        self.at = None;
    }

    pub fn older(&mut self, now: &str) -> Option<String> {
        let at = match self.at {
            None => {
                self.draft = now.to_owned();
                self.lines.len().checked_sub(1)?
            }
            Some(at) => at.checked_sub(1)?,
        };
        self.at = Some(at);
        self.lines.get(at).cloned()
    }

    pub fn newer(&mut self) -> Option<String> {
        let at = self.at? + 1;
        if at < self.lines.len() {
            self.at = Some(at);
            return self.lines.get(at).cloned();
        }
        self.at = None;
        Some(std::mem::take(&mut self.draft))
    }
}
