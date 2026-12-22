use std::ops::Range;

use serde::Serialize;
use serde_json::{ser::PrettyFormatter, Serializer, Value};

const DEFAULT_UNIT: &str = "  ";
const BOM: char = '\u{feff}';
const BLANK: [char; 4] = [' ', '\t', '\r', '\n'];

pub fn parse(text: &str) -> Result<Value, String> {
    Plain::of(text).value()
}

pub fn is_only(text: &str, value: &Value) -> bool {
    let expected = value.to_string();
    let compact: String = text.trim_start_matches('\u{feff}').split_whitespace().collect();
    compact == expected
}

pub fn rewrite(text: &str, target: &Value) -> Result<String, String> {
    let plain = Plain::of(text);
    if plain.comments.is_empty() && plain.structure.trim().is_empty() {
        return Ok(format!("{}\n", pretty(target, DEFAULT_UNIT, "", "\n")));
    }
    if plain.value()? == *target {
        return Ok(text.to_string());
    }
    let root = Scanner { text: &plain.structure, at: 0 }.node().ok_or_else(cannot_keep)?;
    let mut editor = Editor {
        text,
        plain: &plain,
        unit: unit_of(text, &root),
        newline: if text.contains("\r\n") { "\r\n" } else { "\n" },
        one_line: !text.trim().contains('\n') && !root.items().is_empty(),
        edits: Vec::new(),
    };
    editor.change(&root, target)?;
    let next = applied(text, editor.edits);
    match parse(&next) {
        Ok(value) if value == *target => Ok(next),
        _ => Err(cannot_keep()),
    }
}

fn cannot_keep() -> String {
    "it cannot be changed without losing comments or formatting, so it was left as it is".to_string()
}

struct Plain {
    structure: String,
    strict: String,
    comments: Vec<Range<usize>>,
}

impl Plain {
    fn of(text: &str) -> Self {
        let source = text.as_bytes();
        let mut structure = source.to_vec();
        let mut comments = Vec::new();
        let mut trailing = Vec::new();
        let mut comma = None;
        let mut last = b'[';
        let mut at = 0;
        if text.starts_with(BOM) {
            at = BOM.len_utf8();
            structure[..at].fill(b' ');
        }
        while at < source.len() {
            if let Some(end) = comment_end(source, at) {
                for byte in &mut structure[at..end] {
                    if !matches!(*byte, b'\r' | b'\n') {
                        *byte = b' ';
                    }
                }
                comments.push(at..end);
                at = end;
                continue;
            }
            let byte = source[at];
            match byte {
                b',' => comma = (!matches!(last, b'[' | b'{' | b',' | b':')).then_some(at),
                b'}' | b']' if last == b',' => trailing.extend(comma),
                _ => {}
            }
            if !byte.is_ascii_whitespace() {
                last = byte;
            }
            at = if byte == b'"' { string_end(source, at) } else { at + 1 };
        }
        let mut strict = structure.clone();
        for comma in trailing {
            strict[comma] = b' ';
        }
        let string = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
        Self { structure: string(structure), strict: string(strict), comments }
    }

    fn value(&self) -> Result<Value, String> {
        self.value_in(0..self.strict.len())
    }

    fn value_in(&self, range: Range<usize>) -> Result<Value, String> {
        serde_json::from_str(&self.strict[range]).map_err(|error| error.to_string())
    }

    fn comments_in(&self, range: Range<usize>) -> impl Iterator<Item = &Range<usize>> {
        self.comments.iter().filter(move |comment| comment.start >= range.start && comment.end <= range.end)
    }
}

fn comment_end(source: &[u8], at: usize) -> Option<usize> {
    let rest = &source[at..];
    if rest.starts_with(b"//") {
        return Some(rest.iter().position(|byte| matches!(byte, b'\r' | b'\n')).map_or(source.len(), |length| at + length));
    }
    if rest.starts_with(b"/*") {
        return rest[2..].windows(2).position(|pair| pair == b"*/").map(|length| at + length + 4);
    }
    None
}

fn string_end(source: &[u8], start: usize) -> usize {
    let mut at = start + 1;
    while at < source.len() {
        match source[at] {
            b'\\' => at += 2,
            b'"' => return at + 1,
            _ => at += 1,
        }
    }
    source.len()
}

struct Node {
    range: Range<usize>,
    kind: Kind,
}

enum Kind {
    Object(Vec<Item>),
    Array(Vec<Item>),
    Scalar,
}

struct Item {
    key: String,
    start: usize,
    value: Node,
    comma: Option<usize>,
}

impl Node {
    fn items(&self) -> &[Item] {
        match &self.kind {
            Kind::Object(items) | Kind::Array(items) => items,
            Kind::Scalar => &[],
        }
    }
}

impl Item {
    fn end(&self) -> usize {
        self.value.range.end
    }

    fn end_with_comma(&self) -> usize {
        self.comma.map_or(self.end(), |comma| comma + 1)
    }
}

struct Scanner<'a> {
    text: &'a str,
    at: usize,
}

impl Scanner<'_> {
    fn peek(&mut self) -> Option<u8> {
        let bytes = self.text.as_bytes();
        while bytes.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
        bytes.get(self.at).copied()
    }

    fn node(&mut self) -> Option<Node> {
        let first = self.peek()?;
        let start = self.at;
        let kind = match first {
            b'{' => Kind::Object(self.items(b'}')?),
            b'[' => Kind::Array(self.items(b']')?),
            b'"' => {
                self.at = string_end(self.text.as_bytes(), start);
                Kind::Scalar
            }
            _ => {
                let length = self.text[start..].find(|c: char| c.is_ascii_whitespace() || matches!(c, ',' | '}' | ']'));
                self.at = length.map_or(self.text.len(), |length| start + length);
                Kind::Scalar
            }
        };
        Some(Node { range: start..self.at, kind })
    }

    fn items(&mut self, close: u8) -> Option<Vec<Item>> {
        self.at += 1;
        let mut items = Vec::new();
        while self.peek()? != close {
            let start = self.at;
            let mut key = String::new();
            if close == b'}' {
                self.at = string_end(self.text.as_bytes(), start);
                key = serde_json::from_str(self.text.get(start..self.at)?).ok()?;
                if self.peek()? != b':' {
                    return None;
                }
                self.at += 1;
            }
            let value = self.node()?;
            let comma = (self.peek()? == b',').then_some(self.at);
            if comma.is_some() {
                self.at += 1;
            }
            items.push(Item { key, start, value, comma });
        }
        self.at += 1;
        Some(items)
    }
}

struct Editor<'a> {
    text: &'a str,
    plain: &'a Plain,
    unit: String,
    newline: &'static str,
    one_line: bool,
    edits: Vec<(Range<usize>, String)>,
}

impl Editor<'_> {
    fn change(&mut self, node: &Node, target: &Value) -> Result<(), String> {
        if self.plain.value_in(node.range.clone())? == *target {
            return Ok(());
        }
        match (&node.kind, target) {
            (Kind::Object(items), Value::Object(fields)) => {
                let mut kept = vec![false; items.len()];
                for (index, item) in items.iter().enumerate() {
                    let Some(value) = fields.get(&item.key) else { continue };
                    kept[index] = true;
                    if !items[index + 1..].iter().any(|later| later.key == item.key) {
                        self.change(&item.value, value)?;
                    }
                }
                let added: Vec<(Option<&str>, &Value)> =
                    fields.iter().filter(|(key, _)| !items.iter().any(|item| item.key == **key)).map(|(key, value)| (Some(key.as_str()), value)).collect();
                self.remove_and_append(node, items, &kept, &added);
                Ok(())
            }
            (Kind::Array(items), Value::Array(values)) => {
                let mut kept = vec![false; items.len()];
                let mut added = Vec::new();
                let mut from = 0;
                for value in values {
                    let found = (from..items.len()).find(|&index| {
                        self.plain.value_in(items[index].value.range.clone()).is_ok_and(|old| old == *value || is_trimmed(&old, value))
                    });
                    match found {
                        Some(index) if added.is_empty() => {
                            kept[index] = true;
                            from = index + 1;
                            self.change(&items[index].value, value)?;
                        }
                        Some(_) => return self.replace(node, target),
                        None => added.push((None, value)),
                    }
                }
                self.remove_and_append(node, items, &kept, &added);
                Ok(())
            }
            _ => self.replace(node, target),
        }
    }

    fn replace(&mut self, node: &Node, target: &Value) -> Result<(), String> {
        if self.plain.comments_in(node.range.clone()).next().is_some() {
            return Err(cannot_keep());
        }
        let inside = |range: &Range<usize>| range.start >= node.range.start && range.end <= node.range.end;
        self.edits.retain(|(range, _)| !inside(range));
        let text = self.rendered(target, line_indent(self.text, node.range.start), self.one_line);
        self.edits.push((node.range.clone(), text));
        Ok(())
    }

    fn rendered(&self, value: &Value, indent: &str, compact: bool) -> String {
        if compact {
            value.to_string()
        } else {
            pretty(value, &self.unit, indent, self.newline)
        }
    }

    fn remove_and_append(&mut self, node: &Node, items: &[Item], kept: &[bool], added: &[(Option<&str>, &Value)]) {
        let open = node.range.start + 1;
        let close = node.range.end - 1;
        let last_kept = kept.iter().rposition(|kept| *kept);
        if last_kept.is_none() && added.is_empty() && self.plain.comments_in(open..close).next().is_none() {
            self.edits.push((open..close, String::new()));
            return;
        }
        let mut index = 0;
        while index < items.len() {
            let first = index;
            while index < items.len() && !kept[index] {
                index += 1;
            }
            if first < index {
                self.remove(&items[first..index], close);
            }
            index += 1;
        }
        let ends_with_comma = items.last().is_some_and(|item| item.comma.is_some());
        if let Some(last) = last_kept {
            match items[last].comma {
                Some(comma) if added.is_empty() && !ends_with_comma => self.edits.push((comma..comma + 1, String::new())),
                None if !added.is_empty() => self.edits.push((items[last].end()..items[last].end(), ",".to_string())),
                _ => {}
            }
        }
        if !added.is_empty() {
            self.append(node, items, added, ends_with_comma);
        }
    }

    fn remove(&mut self, run: &[Item], close: usize) {
        let (Some(first), Some(last)) = (run.first(), run.last()) else { return };
        let start = first.start;
        let lead = self.text[..start].trim_end_matches(BLANK).len();
        let joined = self.text[last.end()..last.end_with_comma()].trim_start_matches(BLANK).len() <= 1;
        let end = if joined { last.end_with_comma() } else { last.end() };
        if let (false, Some(comma)) = (joined, last.comma) {
            self.edits.push((comma..comma + 1, String::new()));
        }
        let rest = end + self.text[end..].len() - self.text[end..].trim_start_matches([' ', '\t']).len();
        let ends_line = self.text[rest..].starts_with(['\r', '\n']);
        let left: Vec<&str> = self.plain.comments_in(start..end).map(|comment| &self.text[comment.clone()]).collect();
        if !left.is_empty() {
            let line = format!("{}{}", self.newline, line_indent(self.text, start));
            let mut text = left.join(&line);
            if !ends_line {
                text.push_str(&line);
            }
            self.edits.push((start..if ends_line { end } else { rest }, text));
            return;
        }
        let after_line_comment = self.plain.comments.iter().any(|comment| comment.end == lead && self.text[comment.clone()].starts_with("//"));
        if ends_line || (rest == close && !after_line_comment) {
            self.edits.push((lead..end, String::new()));
        } else {
            self.edits.push((start..rest, String::new()));
        }
    }

    fn append(&mut self, node: &Node, items: &[Item], added: &[(Option<&str>, &Value)], ends_with_comma: bool) {
        let open = node.range.start + 1;
        let close = node.range.end - 1;
        let inside = &self.text[open..close];
        let at = open + inside.trim_end_matches(BLANK).len();
        let on_lines = inside.contains('\n') || (items.is_empty() && !self.one_line);
        let outer = line_indent(self.text, node.range.start);
        let own_line = items.iter().rev().find(|item| self.text[..item.start].trim_end_matches([' ', '\t']).ends_with('\n'));
        let indent = own_line.map_or_else(|| format!("{outer}{}", self.unit), |item| line_indent(self.text, item.start).to_string());
        let spaced = self.text.contains("\": ") || self.text.contains(", ");
        let before = if on_lines { format!("{}{indent}", self.newline) } else if spaced { " ".to_string() } else { String::new() };
        let entries: Vec<String> = added
            .iter()
            .map(|(key, value)| {
                let value = self.rendered(value, &indent, !on_lines);
                key.map_or(value.clone(), |key| format!("{}:{}{value}", Value::from(key), if spaced || on_lines { " " } else { "" }))
            })
            .collect();
        let lead = if items.is_empty() && !on_lines { "" } else { before.as_str() };
        let mut text = format!("{lead}{}", entries.join(&format!(",{before}")));
        if ends_with_comma {
            text.push(',');
        }
        let mut end = at;
        if on_lines && items.is_empty() && !self.text[at..close].contains('\n') {
            text.push_str(self.newline);
            text.push_str(outer);
            end = close;
        }
        self.edits.push((at..end, text));
    }
}

fn is_trimmed(old: &Value, new: &Value) -> bool {
    let (Value::Object(old), Value::Object(new)) = (old, new) else { return false };
    old.len() == new.len()
        && old.iter().all(|(key, before)| {
            new.get(key).is_some_and(|after| match (before, after) {
                (Value::Array(before), Value::Array(after)) if !after.is_empty() => {
                    let mut rest = before.iter();
                    after.iter().all(|value| rest.any(|old| old == value))
                }
                _ => before == after,
            })
        })
}

fn line_indent(text: &str, at: usize) -> &str {
    let line = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
    let rest = &text[line..at];
    &rest[..rest.len() - rest.trim_start_matches([' ', '\t']).len()]
}

fn unit_of(text: &str, root: &Node) -> String {
    root.items()
        .iter()
        .map(|item| line_indent(text, item.start))
        .find(|indent| !indent.is_empty())
        .unwrap_or(DEFAULT_UNIT)
        .to_string()
}

fn pretty(value: &Value, unit: &str, indent: &str, newline: &str) -> String {
    let mut bytes = Vec::new();
    let mut serializer = Serializer::with_formatter(&mut bytes, PrettyFormatter::with_indent(unit.as_bytes()));
    if value.serialize(&mut serializer).is_err() {
        return value.to_string();
    }
    String::from_utf8_lossy(&bytes).replace('\n', &format!("{newline}{indent}"))
}

fn applied(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(range, _)| (range.start, range.end));
    let mut next = String::with_capacity(text.len());
    let mut at = 0;
    for (range, replacement) in edits {
        next.push_str(&text[at..range.start.max(at)]);
        next.push_str(&replacement);
        at = at.max(range.end);
    }
    next.push_str(&text[at..]);
    next
}

#[cfg(test)]
#[path = "json_text_tests.rs"]
mod tests;
