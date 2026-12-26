use super::{ReadLine, Word};

const OVERLAP: u32 = 240;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tile {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    start: u32,
    length: u32,
    from: u32,
    to: u32,
}

fn spans(total: u32, max: u32) -> Vec<Span> {
    let max = max.max(4);
    let overlap = OVERLAP.min(max / 4);
    let mut spans = Vec::new();
    let (mut start, mut from) = (0, 0);
    loop {
        if total - start <= max {
            spans.push(Span {
                start,
                length: total - start,
                from,
                to: u32::MAX,
            });
            return spans;
        }
        let next = start + max - overlap;
        let to = next + overlap / 2;
        spans.push(Span {
            start,
            length: max,
            from,
            to,
        });
        (start, from) = (next, to);
    }
}

fn holds(span: Span, middle: f32, height: f32) -> bool {
    middle >= span.from as f32 - height / 4.0 && (span.to == u32::MAX || middle < span.to as f32)
}

fn height(words: &[Word]) -> f32 {
    words.iter().map(|word| word.height).fold(0.0, f32::max)
}

fn right(word: &Word) -> f32 {
    word.x + word.width
}

fn middle(words: &[Word]) -> f32 {
    let top = words.iter().map(|word| word.y).fold(f32::INFINITY, f32::min);
    let bottom = words
        .iter()
        .map(|word| word.y + word.height)
        .fold(f32::NEG_INFINITY, f32::max);
    (top + bottom) / 2.0
}

fn joined(words: &[Word]) -> String {
    words
        .iter()
        .map(|word| word.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn placed(line: ReadLine, column: Span, row: Span) -> Option<ReadLine> {
    let total = line.words.len();
    let moved: Vec<Word> = line
        .words
        .into_iter()
        .map(|word| Word {
            x: word.x + column.start as f32,
            y: word.y + row.start as f32,
            ..word
        })
        .collect();
    if moved.is_empty() || !holds(row, middle(&moved), height(&moved)) {
        return None;
    }
    let words: Vec<Word> = moved
        .into_iter()
        .filter(|word| holds(column, word.x + word.width / 2.0, word.height))
        .collect();
    if words.is_empty() {
        return None;
    }
    let text = if words.len() == total {
        line.text
    } else {
        joined(&words)
    };
    Some(ReadLine { text, words })
}

fn same_row(a: &[Word], b: &[Word]) -> bool {
    (middle(a) - middle(b)).abs() < height(a).min(height(b)) / 2.0
}

fn seen_before(line: &ReadLine, lines: &[ReadLine]) -> bool {
    let span = |words: &[Word]| {
        (
            words.iter().map(|word| word.x).fold(f32::INFINITY, f32::min),
            words.iter().map(right).fold(0.0, f32::max),
        )
    };
    let (from, to) = span(&line.words);
    lines.iter().any(|other| {
        let (start, end) = span(&other.words);
        same_row(&other.words, &line.words) && start < to && from < end
    })
}

fn follows(line: &ReadLine, other: &ReadLine) -> bool {
    let near = height(&line.words);
    let continues = |(last, first): (&Word, &Word)| {
        first.x > last.x - near && first.x - right(last) < near * 2.0
    };
    same_row(&other.words, &line.words)
        && other
            .words
            .last()
            .zip(line.words.first())
            .is_some_and(continues)
}

fn join_across(lines: &mut Vec<ReadLine>, open: &mut Vec<usize>, line: ReadLine) {
    let Some(place) = open
        .iter()
        .position(|&index| follows(&line, &lines[index]))
    else {
        lines.push(line);
        return;
    };
    let other = &mut lines[open[place]];
    let end = other.words.last().map_or(0.0, right);
    let total = line.words.len();
    let words: Vec<Word> = line
        .words
        .into_iter()
        .filter(|word| word.x + word.width / 2.0 > end)
        .collect();
    if words.is_empty() {
        return;
    }
    let text = if words.len() == total {
        line.text
    } else {
        joined(&words)
    };
    other.text = format!("{} {text}", other.text);
    other.words.extend(words);
    open.swap_remove(place);
}

pub(crate) fn read_in_tiles<E>(
    width: u32,
    height: u32,
    max: u32,
    mut read: impl FnMut(Tile) -> Result<Vec<ReadLine>, E>,
) -> Result<Vec<ReadLine>, E> {
    let (columns, rows) = (spans(width, max), spans(height, max));
    let mut all = Vec::new();
    for row in rows {
        let mut lines: Vec<ReadLine> = Vec::new();
        for (index, column) in columns.iter().enumerate() {
            let found = read(Tile {
                x: column.start,
                y: row.start,
                width: column.length,
                height: row.length,
            })?;
            let mut open: Vec<usize> = (0..lines.len()).collect();
            for line in found
                .into_iter()
                .filter_map(|line| placed(line, *column, row))
            {
                if index == 0 {
                    lines.push(line);
                } else {
                    join_across(&mut lines, &mut open, line);
                }
            }
        }
        if columns.len() > 1 {
            lines.sort_by(|a, b| middle(&a.words).total_cmp(&middle(&b.words)));
        }
        lines.retain(|line| !seen_before(line, &all));
        all.extend(lines);
    }
    Ok(all)
}
