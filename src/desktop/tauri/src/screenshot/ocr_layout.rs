use crate::platform::ocr::OcrWord;

const MAX_GAP: f32 = 0.8;
const MAX_INDENT: f32 = 3.0;
const MAX_SHORTER: f32 = 2.0;
const MIN_WIDTH: f32 = 10.0;

struct Line {
    text: String,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

pub(crate) fn is_wide(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF)
}

fn glue(text: &mut String, next: &str) {
    if let (Some(last), Some(first)) = (text.chars().last(), next.chars().next()) {
        if !is_wide(last) && !is_wide(first) {
            text.push(' ');
        }
    }
    text.push_str(next);
}

fn line_of(words: &[OcrWord]) -> Option<Line> {
    let words: Vec<(String, &OcrWord)> = words
        .iter()
        .filter_map(|word| {
            let clean = word.text.replace('\0', "");
            let trimmed = clean.trim();
            (!trimmed.is_empty()).then(|| (trimmed.to_owned(), word))
        })
        .collect();
    let (_, first) = words.first()?;
    let mut line = Line { text: String::new(), left: first.x, top: first.y, right: first.x + first.width, bottom: first.y + first.height };
    for (text, word) in &words {
        glue(&mut line.text, text);
        line.left = line.left.min(word.x);
        line.top = line.top.min(word.y);
        line.right = line.right.max(word.x + word.width);
        line.bottom = line.bottom.max(word.y + word.height);
    }
    Some(line)
}

fn starts_item(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else { return false };
    if matches!(first, '•' | '·' | '-' | '*' | '–' | '—' | '●' | '○' | '■' | '□' | '▪' | '✓' | '✔' | '>' | '#') {
        return true;
    }
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    if !digits.is_empty() && digits.len() <= 3 {
        return text[digits.len()..].starts_with(['.', '、', ')', '）']);
    }
    matches!(first, '(' | '（') && text.chars().nth(1).is_some_and(|c| c.is_ascii_digit())
}

fn continues(prev: &Line, next: &Line, height: f32) -> bool {
    let gap = next.top - prev.bottom;
    let indent = prev.left - next.left;
    gap >= -0.3 * height
        && gap <= MAX_GAP * height
        && indent >= -height
        && indent <= MAX_INDENT * height
        && prev.right - prev.left >= MIN_WIDTH * height
        && prev.right >= next.right - MAX_SHORTER * height
        && !starts_item(&next.text)
}

fn join(paragraph: &mut String, next: &str) {
    let mut chars = paragraph.chars().rev();
    let hyphen = chars.next() == Some('-') && chars.next().is_some_and(char::is_alphabetic) && next.chars().next().is_some_and(char::is_lowercase);
    if hyphen {
        paragraph.pop();
        paragraph.push_str(next);
    } else {
        glue(paragraph, next);
    }
}

pub(crate) fn lay_out(lines: &[Vec<OcrWord>]) -> String {
    let lines: Vec<Line> = lines.iter().filter_map(|words| line_of(words)).collect();
    let mut heights: Vec<f32> = lines.iter().map(|line| line.bottom - line.top).collect();
    heights.sort_by(f32::total_cmp);
    let height = heights.get(heights.len() / 2).copied().unwrap_or(1.0).max(1.0);
    let mut paragraphs: Vec<String> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        match (index.checked_sub(1).map(|before| &lines[before]), paragraphs.last_mut()) {
            (Some(prev), Some(paragraph)) if continues(prev, line, height) => join(paragraph, &line.text),
            _ => paragraphs.push(line.text.clone()),
        }
    }
    paragraphs.join("\n")
}
