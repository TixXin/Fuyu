use fuyu_contracts_media::lyrics::{Line, Word};
use serde_json::{Map, Value};

use super::without_mark;
use crate::found::{Found, worded};
use crate::markup::{Markup, Piece, attribute};

const INTERLUDE_GAP_MS: u64 = 4_000;
const MAX_DEPTH: usize = 64;

#[derive(Default)]
struct Heard {
    key: Option<String>,
    begin: Option<u64>,
    end: Option<u64>,
    plain: String,
    words: Vec<Word>,
    translation: String,
}

impl Heard {
    fn start(&self) -> Option<u64> {
        self.begin.or_else(|| self.words.first().map(|word| word.from_ms))
    }

    fn finish(&self) -> Option<u64> {
        self.words.iter().map(|word| word.until_ms).max().max(self.end)
    }

    fn line(&self, from_ms: u64) -> Line {
        let words = self.words.iter().map(|word| word.clone().with_text(collapsed(&word.text))).collect();
        let mut line = worded(from_ms, &collapsed(&self.plain), words);
        line.until_ms = self.finish().filter(|until| *until > from_ms);
        line
    }
}

#[derive(Clone, PartialEq)]
enum Frame {
    Line,
    Word(usize),
    Plain,
    Hidden,
    Translation,
    Table,
    Entry(String),
    Other,
}

fn collapsed(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        if !letter.is_whitespace() {
            out.push(letter);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out
}

pub fn time_ms(value: &str) -> Option<u64> {
    let value = value.trim();
    let sound = |number: &f64| number.is_finite() && *number >= 0.0;
    if let Some(ms) = value.strip_suffix("ms") {
        return ms.trim().parse::<f64>().ok().filter(sound).map(|ms| ms.round() as u64);
    }
    let mut parts = value.strip_suffix('s').unwrap_or(value).rsplit(':');
    let mut total = parts.next()?.parse::<f64>().ok().filter(sound)? * 1_000.0;
    let mut scales = [60_000.0, 3_600_000.0].into_iter();
    for part in parts {
        total += f64::from(part.parse::<u32>().ok()?) * scales.next()?;
    }
    Some(total.round() as u64)
}

#[derive(Default)]
struct Reader {
    lines: Vec<Heard>,
    table: Map<String, Value>,
    stack: Vec<Frame>,
}

impl Reader {
    fn open(&mut self, name: &str, attributes: &str) -> Frame {
        let time = |name: &str| attribute(attributes, name).and_then(|value| time_ms(&value));
        let parent = self.stack.last().cloned().unwrap_or(Frame::Other);
        match (name, &parent) {
            (_, Frame::Hidden | Frame::Translation) => parent,
            ("p", _) => {
                self.lines.push(Heard { key: attribute(attributes, "key"), begin: time("begin"), end: time("end"), ..Heard::default() });
                Frame::Line
            }
            ("translations", _) | ("translation", Frame::Table) => Frame::Table,
            ("text", Frame::Table) => match attribute(attributes, "for").filter(|key| !self.table.contains_key(key)) {
                Some(key) => {
                    self.table.insert(key.clone(), Value::String(String::new()));
                    Frame::Entry(key)
                }
                None => Frame::Hidden,
            },
            ("span", Frame::Line | Frame::Word(_) | Frame::Plain) => match attribute(attributes, "role").as_deref() {
                Some("x-translation") => Frame::Translation,
                Some(_) => Frame::Hidden,
                None => match (time("begin"), self.lines.last_mut()) {
                    (Some(from_ms), Some(line)) => {
                        let until_ms = time("end").unwrap_or(from_ms).max(from_ms);
                        line.words.push(Word::new().with_from_ms(from_ms).with_until_ms(until_ms).with_text(String::new()));
                        Frame::Word(line.words.len() - 1)
                    }
                    _ if matches!(parent, Frame::Word(_)) => parent,
                    _ => Frame::Plain,
                },
            },
            (_, Frame::Entry(_)) => parent,
            _ => Frame::Other,
        }
    }

    fn text(&mut self, text: &str) {
        let layout = text.trim().is_empty() && text.contains('\n');
        let line = self.lines.last_mut();
        match (self.stack.last(), line) {
            (Some(Frame::Entry(key)), _) => {
                if let Some(Value::String(listed)) = self.table.get_mut(key) {
                    listed.push_str(text);
                }
            }
            (Some(Frame::Translation), Some(line)) => line.translation.push_str(text),
            (Some(Frame::Word(index)), Some(line)) => {
                if let Some(word) = line.words.get_mut(*index) {
                    word.text.push_str(text);
                }
            }
            (Some(Frame::Line | Frame::Plain), Some(line)) if !layout => match line.words.last_mut() {
                Some(word) => word.text.push_str(text),
                None => line.plain.push_str(text),
            },
            _ => {}
        }
    }
}

fn heard(ttml: &str) -> Reader {
    let mut reader = Reader::default();
    for piece in Markup::new(ttml) {
        match piece {
            Piece::Open { name, attributes, closed } => {
                let frame = reader.open(name, attributes);
                if !closed {
                    if reader.stack.len() >= MAX_DEPTH {
                        break;
                    }
                    reader.stack.push(frame);
                }
            }
            Piece::Close => drop(reader.stack.pop()),
            Piece::Text(text) => reader.text(&text),
        }
    }
    reader
}

pub fn read(ttml: &str) -> Option<Found> {
    let Reader { lines, table, .. } = heard(without_mark(ttml));
    let mut timed: Vec<(u64, &Heard)> = Vec::with_capacity(lines.len());
    for line in &lines {
        if let Some(start) = line.start() {
            timed.insert(timed.partition_point(|(other, _)| *other <= start), (start, line));
        }
    }
    let mut out = Vec::with_capacity(timed.len());
    for (index, (start, heard)) in timed.iter().enumerate() {
        let mut line = heard.line(*start);
        if line.text.is_empty() {
            continue;
        }
        let listed = heard.key.as_ref().and_then(|key| table.get(key)?.as_str()).map(|text| collapsed(text).trim().to_owned());
        let inline = collapsed(&heard.translation).trim().to_owned();
        line.translation = Some(inline).filter(|text| !text.is_empty()).or(listed).unwrap_or_default();
        out.push(line);
        let next = timed.get(index + 1).map(|(next, _)| *next);
        if let Some(end) = heard.finish().filter(|end| end > start && next.is_none_or(|next| next > end + INTERLUDE_GAP_MS)) {
            out.push(Line::new().with_from_ms(end));
        }
    }
    Found::of(out)
}
