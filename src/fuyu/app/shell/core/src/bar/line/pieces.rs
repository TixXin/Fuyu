use crate::arbiter::limits::{LINE_MAX, LINE_PARTS_MAX};

pub fn pieces<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut texts = texts.into_iter();
    let mut made: Vec<String> = Vec::new();
    let mut gap = false;
    let mut count = 0;
    for text in texts.by_ref().take(LINE_PARTS_MAX) {
        let mut piece = String::new();
        for letter in text.chars() {
            if letter.is_whitespace() {
                gap = count > 0;
                continue;
            }
            if std::mem::take(&mut gap) {
                piece.push(' ');
                count += 1;
            }
            piece.push(letter);
            count += 1;
        }
        made.push(piece);
    }
    let is_cut = count > LINE_MAX || texts.any(|text| !text.trim().is_empty());
    if is_cut {
        shorten(&mut made, LINE_MAX - 1);
    }
    made
}

fn shorten(pieces: &mut [String], most: usize) {
    let mut left = most;
    for piece in pieces.iter_mut() {
        let kept: String = piece.chars().take(left).collect();
        left -= kept.chars().count();
        *piece = kept;
    }
    let last = pieces.iter_mut().rev().find(|piece| !piece.is_empty());
    if let Some(last) = last {
        last.truncate(last.trim_end().len());
        last.push('…');
    }
}
