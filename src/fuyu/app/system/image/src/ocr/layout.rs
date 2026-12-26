use fuyu_system_image::{
    Rect,
    ocr::{Line, Paragraph, Recognized, Word as Out},
};

use super::Word;

const MAX_GAP: f32 = 0.8;
const MAX_INDENT: f32 = 3.0;
const MAX_SHORTER: f32 = 2.0;
const MIN_WIDTH: f32 = 10.0;

#[derive(Clone, Copy)]
struct Bounds {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Bounds {
    fn of(word: &Word) -> Self {
        Self {
            left: word.x,
            top: word.y,
            right: word.x + word.width,
            bottom: word.y + word.height,
        }
    }

    fn with(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    fn rect(self) -> Rect {
        let (left, top) = (self.left.floor(), self.top.floor());
        Rect {
            x: left as i32,
            y: top as i32,
            width: (self.right.ceil() - left).max(0.0) as u32,
            height: (self.bottom.ceil() - top).max(0.0) as u32,
        }
    }
}

struct Read {
    text: String,
    bounds: Bounds,
    words: Vec<Out>,
}

fn is_wide(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF)
}

fn glue(text: &mut String, next: &str) {
    if let (Some(last), Some(first)) = (text.chars().last(), next.chars().next())
        && !is_wide(last)
        && !is_wide(first)
    {
        text.push(' ');
    }
    text.push_str(next);
}

fn line_of(words: &[Word]) -> Option<Read> {
    let mut text = String::new();
    let mut bounds: Option<Bounds> = None;
    let mut kept = Vec::new();
    for word in words.iter().filter(|word| !word.text.trim().is_empty()) {
        let trimmed = word.text.trim();
        glue(&mut text, trimmed);
        let here = Bounds::of(word);
        bounds = Some(bounds.map_or(here, |bounds| bounds.with(here)));
        kept.push(Out {
            text: trimmed.to_owned(),
            bounds: here.rect(),
        });
    }
    Some(Read {
        text,
        bounds: bounds?,
        words: kept,
    })
}

fn starts_item(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if matches!(
        first,
        '•' | '·' | '-' | '*' | '–' | '—' | '●' | '○' | '■' | '□' | '▪' | '✓' | '✔' | '>' | '#'
    ) {
        return true;
    }
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    if !digits.is_empty() && digits.len() <= 3 {
        return text[digits.len()..].starts_with(['.', '、', ')', '）']);
    }
    matches!(first, '(' | '（') && text.chars().nth(1).is_some_and(|c| c.is_ascii_digit())
}

fn continues(before: &Read, next: &Read, height: f32) -> bool {
    let (before, after) = (before.bounds, next.bounds);
    let gap = after.top - before.bottom;
    let indent = before.left - after.left;
    gap >= -0.3 * height
        && gap <= MAX_GAP * height
        && indent >= -height
        && indent <= MAX_INDENT * height
        && before.right - before.left >= MIN_WIDTH * height
        && before.right >= after.right - MAX_SHORTER * height
        && !starts_item(&next.text)
}

fn join(paragraph: &mut String, next: &str) {
    let mut chars = paragraph.chars().rev();
    let hyphen = chars.next() == Some('-')
        && chars.next().is_some_and(char::is_alphabetic)
        && next.chars().next().is_some_and(char::is_lowercase);
    if hyphen {
        paragraph.pop();
        paragraph.push_str(next);
    } else {
        glue(paragraph, next);
    }
}

pub(crate) fn lay_out(lines: &[Vec<Word>]) -> Recognized {
    let lines: Vec<Read> = lines.iter().filter_map(|words| line_of(words)).collect();
    let mut heights: Vec<f32> = lines
        .iter()
        .map(|line| line.bounds.bottom - line.bounds.top)
        .collect();
    heights.sort_by(f32::total_cmp);
    let height = heights
        .get(heights.len() / 2)
        .copied()
        .unwrap_or(1.0)
        .max(1.0);
    let mut groups: Vec<(String, Bounds, Vec<Read>)> = Vec::new();
    for line in lines {
        match groups.last_mut() {
            Some((text, bounds, held))
                if held
                    .last()
                    .is_some_and(|before| continues(before, &line, height)) =>
            {
                join(text, &line.text);
                *bounds = bounds.with(line.bounds);
                held.push(line);
            }
            _ => groups.push((line.text.clone(), line.bounds, vec![line])),
        }
    }
    let paragraphs: Vec<Paragraph> = groups
        .into_iter()
        .map(|(text, bounds, lines)| Paragraph {
            text,
            bounds: bounds.rect(),
            lines: lines
                .into_iter()
                .map(|line| Line {
                    text: line.text,
                    bounds: line.bounds.rect(),
                    words: line.words,
                })
                .collect(),
        })
        .collect();
    let text: Vec<&str> = paragraphs
        .iter()
        .map(|paragraph| paragraph.text.as_str())
        .collect();
    Recognized {
        text: text.join("\n"),
        paragraphs,
        latin_missing: false,
    }
}
