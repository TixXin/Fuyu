use super::{merge::ReadLine, OcrWord};

const OVERLAP: u32 = 240;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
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
            spans.push(Span { start, length: total - start, from, to: u32::MAX });
            return spans;
        }
        let next = start + max - overlap;
        let to = next + overlap / 2;
        spans.push(Span { start, length: max, from, to });
        (start, from) = (next, to);
    }
}

fn holds(span: Span, middle: f32, height: f32) -> bool {
    middle >= span.from as f32 - height / 4.0 && (span.to == u32::MAX || middle < span.to as f32)
}

fn height(words: &[OcrWord]) -> f32 {
    words.iter().map(|word| word.height).fold(0.0, f32::max)
}

fn right(word: &OcrWord) -> f32 {
    word.x + word.width
}

fn middle(words: &[OcrWord]) -> f32 {
    let top = words.iter().map(|word| word.y).fold(f32::INFINITY, f32::min);
    let bottom = words.iter().map(|word| word.y + word.height).fold(f32::NEG_INFINITY, f32::max);
    (top + bottom) / 2.0
}

fn joined(words: &[OcrWord]) -> String {
    words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" ")
}

fn placed(line: ReadLine, column: Span, row: Span) -> Option<ReadLine> {
    let total = line.words.len();
    let moved: Vec<OcrWord> =
        line.words.into_iter().map(|word| OcrWord { x: word.x + column.start as f32, y: word.y + row.start as f32, ..word }).collect();
    if moved.is_empty() || !holds(row, middle(&moved), height(&moved)) {
        return None;
    }
    let words: Vec<OcrWord> = moved.into_iter().filter(|word| holds(column, word.x + word.width / 2.0, word.height)).collect();
    if words.is_empty() {
        return None;
    }
    let text = if words.len() == total { line.text } else { joined(&words) };
    Some(ReadLine { text, words })
}

fn same_row(a: &[OcrWord], b: &[OcrWord]) -> bool {
    (middle(a) - middle(b)).abs() < height(a).min(height(b)) / 2.0
}

fn seen_before(line: &ReadLine, lines: &[ReadLine]) -> bool {
    let span = |words: &[OcrWord]| (words.iter().map(|word| word.x).fold(f32::INFINITY, f32::min), words.iter().map(right).fold(0.0, f32::max));
    let (from, to) = span(&line.words);
    lines.iter().any(|other| {
        let (start, end) = span(&other.words);
        same_row(&other.words, &line.words) && start < to && from < end
    })
}

fn follows(line: &ReadLine, other: &ReadLine) -> bool {
    let near = height(&line.words);
    let continues = |(last, first): (&OcrWord, &OcrWord)| first.x > last.x - near && first.x - right(last) < near * 2.0;
    same_row(&other.words, &line.words) && other.words.last().zip(line.words.first()).is_some_and(continues)
}

fn join_across(lines: &mut Vec<ReadLine>, open: &mut Vec<usize>, line: ReadLine) {
    let Some(place) = open.iter().position(|&index| follows(&line, &lines[index])) else {
        lines.push(line);
        return;
    };
    let other = &mut lines[open[place]];
    let end = other.words.last().map_or(0.0, right);
    let total = line.words.len();
    let words: Vec<OcrWord> = line.words.into_iter().filter(|word| word.x + word.width / 2.0 > end).collect();
    if words.is_empty() {
        return;
    }
    let text = if words.len() == total { line.text } else { joined(&words) };
    other.text = format!("{} {text}", other.text);
    other.words.extend(words);
    open.swap_remove(place);
}

pub fn read_in_tiles(width: u32, height: u32, max: u32, mut read: impl FnMut(Tile) -> Option<Vec<ReadLine>>) -> Option<Vec<ReadLine>> {
    let (columns, rows) = (spans(width, max), spans(height, max));
    let mut all = Vec::new();
    for row in rows {
        let mut lines: Vec<ReadLine> = Vec::new();
        for (index, column) in columns.iter().enumerate() {
            let found = read(Tile { x: column.start, y: row.start, width: column.length, height: row.length })?;
            let mut open: Vec<usize> = (0..lines.len()).collect();
            for line in found.into_iter().filter_map(|line| placed(line, *column, row)) {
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
    Some(all)
}

pub fn cut(rgba: &[u8], width: u32, tile: Tile) -> Vec<u8> {
    let stride = width as usize * 4;
    let (left, row) = (tile.x as usize * 4, tile.width as usize * 4);
    rgba.chunks_exact(stride).skip(tile.y as usize).take(tile.height as usize).flat_map(|line| &line[left..left + row]).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX: u32 = 1000;

    fn word(text: &str, x: u32, y: u32) -> OcrWord {
        OcrWord { text: text.to_string(), x: x as f32, y: y as f32, width: 60.0, height: 20.0 }
    }

    fn page(words: &[OcrWord], tile: Tile) -> Vec<ReadLine> {
        let (left, top) = (tile.x as f32, tile.y as f32);
        let (right, bottom) = (left + tile.width as f32, top + tile.height as f32);
        words
            .iter()
            .filter(|word| word.x < right && word.x + word.width > left && word.y < bottom && word.y + word.height > top)
            .map(|word| {
                let whole = word.x >= left && word.x + word.width <= right && word.y >= top && word.y + word.height <= bottom;
                let text = if whole { word.text.clone() } else { "?".to_string() };
                let (x, y) = (word.x.max(left), word.y.max(top));
                let (width, height) = ((word.x + word.width).min(right) - x, (word.y + word.height).min(bottom) - y);
                ReadLine { text: text.clone(), words: vec![OcrWord { text, x: x - left, y: y - top, width, height }] }
            })
            .collect()
    }

    fn read(width: u32, height: u32, words: &[OcrWord]) -> Vec<ReadLine> {
        read_in_tiles(width, height, MAX, |tile| {
            assert!(tile.width <= MAX && tile.height <= MAX, "{tile:?}");
            assert!(tile.x + tile.width <= width && tile.y + tile.height <= height, "{tile:?}");
            Some(page(words, tile))
        })
        .unwrap()
    }

    #[test]
    fn a_long_picture_is_read_whole_with_every_line_once_and_in_place() {
        for step in [23, 31, 47] {
            let words: Vec<OcrWord> = (0..5_000 / step).map(|line| word(&format!("line{line}"), 10, line * step)).collect();
            let lines = read(400, 5_000 + 20, &words);
            assert_eq!(lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>());
            assert_eq!(lines.into_iter().flat_map(|line| line.words).collect::<Vec<_>>(), words);
        }
    }

    #[test]
    fn a_line_on_the_seam_survives_when_the_two_reads_place_it_a_little_differently() {
        for (first, second) in [(-2.0, 2.0), (2.0, -2.0)] {
            let seam = (MAX - OVERLAP) as f32 + OVERLAP as f32 / 2.0;
            let lines = read_in_tiles(400, 1_500, MAX, |tile| {
                let y = seam - 10.0 + if tile.y == 0 { first } else { second } - tile.y as f32;
                Some(vec![ReadLine { text: "seam".to_string(), words: vec![OcrWord { y, ..word("seam", 10, 0) }] }])
            })
            .unwrap();
            assert_eq!(lines.len(), 1);
        }
    }

    #[test]
    fn a_line_that_runs_across_a_wide_picture_stays_one_line() {
        let words: Vec<OcrWord> = (0..30).map(|index| word(&format!("w{index}"), index * 70, 40)).collect();
        let rows = read_in_tiles(2_100, 100, MAX, |tile| {
            let words: Vec<OcrWord> = page(&words, tile).into_iter().flat_map(|line| line.words).collect();
            let text = words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" ");
            Some(vec![ReadLine { text, words }])
        })
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].words, words);
        assert_eq!(rows[0].text, words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" "));
    }

    #[test]
    fn two_blocks_side_by_side_in_a_wide_picture_stay_apart() {
        let words = [word("left", 700, 40), word("right", 1_100, 40)];
        let lines = read(1_500, 100, &words);
        assert_eq!(lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["left", "right"]);
    }

    #[test]
    fn blocks_in_the_same_tile_stay_apart_and_none_is_lost_whatever_order_they_come_in() {
        for (middle, right) in [(900, 1_200), (900, 985)] {
            let words = [word("left", 100, 40), word("middle", middle, 40), word("right", right, 40)];
            for reversed in [false, true] {
                let lines = read_in_tiles(1_500, 100, MAX, |tile| {
                    let mut lines = page(&words, tile);
                    if reversed {
                        lines.reverse();
                    }
                    Some(lines)
                })
                .unwrap();
                let mut texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
                texts.sort_unstable();
                assert_eq!(texts, ["left", "middle", "right"], "right block at {right}, reversed: {reversed}");
            }
        }
    }

    #[test]
    fn a_picture_within_the_limit_is_read_in_one_go() {
        let mut asked = Vec::new();
        read_in_tiles(MAX, 300, MAX, |tile| {
            asked.push(tile);
            Some(Vec::new())
        });
        assert_eq!(asked, [Tile { x: 0, y: 0, width: MAX, height: 300 }]);
    }

    #[test]
    fn a_tile_is_cut_out_of_the_right_pixels() {
        let rgba: Vec<u8> = (0..12u8).flat_map(|pixel| [pixel; 4]).collect();
        let cut = cut(&rgba, 4, Tile { x: 1, y: 1, width: 2, height: 2 });
        assert_eq!(cut.iter().step_by(4).copied().collect::<Vec<_>>(), [5, 6, 9, 10]);
    }
}
