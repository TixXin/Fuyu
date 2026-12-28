use std::borrow::Cow;

use app_shell_core::arbiter::{
    banner::{Banner, Button},
    limits::{BUTTON_MAX, BUTTONS_MAX, REQUEST_BUTTONS_MAX, cut},
};
use gpui::{FallbackFontClass, MissingGlyph};

use crate::host::Notice;

const DISPLAY_MAX: usize = BUTTON_MAX * 5;
const GAP: &str = "… │ …";

fn flat(text: &str) -> impl Iterator<Item = char> + '_ {
    text.split_whitespace().flat_map(|word| word.chars().chain([' ']))
}

fn section(text: &str, start: usize, end: usize, length: usize) -> String {
    let from = start.saturating_sub(1);
    let source: String = flat(text).skip(from).take(end + 1 - from).collect();
    let glyphs = clusters(&source);
    let first = usize::from(start > 0);
    let last = glyphs.len().saturating_sub(usize::from(end < length));
    let mut slice = &glyphs[first..last.max(first)];
    let word = |glyph: &MissingGlyph| glyph.grapheme().starts_with(letter);
    if first > 0 && word(&glyphs[0])
        && let Some(at) = slice.iter().take(12).position(|glyph| !word(glyph))
    {
        slice = &slice[at..];
    }
    if last < glyphs.len() && word(&glyphs[last])
        && let Some(at) = slice.iter().rev().take(12).position(|glyph| !word(glyph))
    {
        slice = &slice[..slice.len() - at];
    }
    slice.iter().map(MissingGlyph::grapheme).collect()
}

fn bounded(text: &str, buttons: &[Button]) -> String {
    let mut letters = flat(text);
    let start: String = letters.by_ref().take(DISPLAY_MAX + 1).collect();
    if letters.next().is_none() {
        return start.trim_end().to_owned();
    }
    let length = flat(text).count() - 1;
    let difference = buttons.iter().filter(|b| b.label != text)
        .map(|b| flat(text).zip(flat(&b.label)).take_while(|(a, b)| a == b).count())
        .max().unwrap_or(length);
    let edge = 32;
    let middle = DISPLAY_MAX - 2 * edge - 2 * GAP.chars().count();
    let at = difference.saturating_sub(middle / 2).clamp(edge, length - edge - middle);
    let end = at + middle;
    let mut parts = Vec::new();
    let mut from = 0;
    for (to, next) in [(edge, at), (end, length - edge), (length, length + 1)] {
        if to < next {
            parts.push(section(text, from, to, length));
            from = next;
        }
    }
    parts.iter().map(|s| s.trim()).collect::<Vec<_>>().join("\n")
}

pub(super) fn name(button: &Button) -> String {
    button.label.replace('\n', GAP)
}

pub(super) fn complete(button: &Button) -> bool {
    !button.label.contains('\n')
}

pub(crate) fn for_display(mut notice: Notice) -> Notice {
    let buttons = &notice.banner.buttons[..visible(&notice.banner)];
    let mut names = Vec::new();
    for (index, button) in buttons.iter().enumerate() {
        if button.label.chars().nth(BUTTON_MAX).is_some() {
            names.push((index, bounded(&button.label, buttons)));
        }
    }
    for &(index, _) in &names {
        notice.banner.buttons[index].label.clear();
    }
    notice.banner = notice.banner.cleaned();
    for (index, name) in names {
        notice.banner.buttons[index].label = name;
    }
    notice
}

pub(crate) fn actions(notice: &Notice) -> Cow<'_, Notice> {
    if notice.banner.buttons.iter().all(|b| complete(b) && b.label.chars().nth(BUTTON_MAX).is_none()) {
        return Cow::Borrowed(notice);
    }
    let mut queued = notice.clone();
    for button in &mut queued.banner.buttons {
        if !complete(button) {
            button.label = name(button);
        }
    }
    distinguish(&mut queued.banner);
    for button in &mut queued.banner.buttons {
        button.label = cut(&button.label, BUTTON_MAX);
    }
    Cow::Owned(queued)
}

fn clusters(name: &str) -> Vec<MissingGlyph> {
    let starts = name.char_indices().map(|(i, _)| i);
    MissingGlyph::for_text_indices(name, &[], starts, |_| FallbackFontClass::Proportional)
}

pub(super) fn excerpt(index: usize, buttons: &[Button], mut fits: impl FnMut(&str) -> bool) -> String {
    let name = &buttons[index].label;
    let glyphs = clusters(name);
    let mut offsets = vec![0];
    for glyph in &glyphs {
        offsets.push(offsets.last().unwrap() + glyph.grapheme().len());
    }
    let peers = || buttons.iter().filter(|b| b.label != *name);
    let protected = negatives(name);
    let parts = |count: usize| {
        let mut left = count / 2;
        let mut right = glyphs.len() - count.div_ceil(2);
        while left > 0 && splits_word(name, offsets[left]) {
            left -= 1;
        }
        while right < glyphs.len() && splits_word(name, offsets[right]) {
            right += 1;
        }
        let head = name[..offsets[left]].trim_end();
        let tail = name[offsets[right]..].trim_start();
        if head.is_empty() || tail.is_empty() || head.contains('\n') || tail.contains('\n')
            || protected.iter().any(|word| word.end > head.len() && word.start < name.len() - tail.len())
            || peers().any(|b| b.label.starts_with(head) && b.label.ends_with(tail))
        {
            return None;
        }
        let text = format!("“{head}…”  “…{tail}”");
        (!peers().any(|b| b.label == text)).then_some(text)
    };
    let mut best = None;
    let mut lo = 2;
    let first = glyphs.iter().take_while(|g| g.grapheme() != "\n").count();
    let last = glyphs.iter().rev().take_while(|g| g.grapheme() != "\n").count();
    let mut hi = glyphs.len().min(2 * first + 2).min(2 * last + 1);
    while lo < hi {
        let n = (lo + hi) / 2;
        if let Some(text) = parts(n) {
            if !fits(&text) {
                hi = n;
                continue;
            }
            best = Some(text);
        }
        lo = n + 1;
    }
    if let Some(text) = best {
        return text;
    }
    let different = peers().map(|other| {
        name.bytes().zip(other.label.bytes()).take_while(|(a, b)| a == b).count()
    }).max().unwrap_or(0);
    let around = |byte: usize, radius: usize| {
        let middle = offsets.partition_point(|&at| at <= byte).saturating_sub(1);
        let pivot = offsets[middle];
        let from = name[..pivot].rfind('\n').map_or(0, |at| at + 1);
        let to = name[pivot..].find('\n').map_or(name.len(), |at| pivot + at);
        let left = middle.saturating_sub(radius);
        let right = (middle + radius).min(glyphs.len());
        let left = (left..middle).find(|&i| !splits_word(name, offsets[i])).unwrap_or(left);
        let right = (middle + 1..=right).rev().find(|&i| !splits_word(name, offsets[i])).unwrap_or(right);
        offsets[left].max(from)..offsets[right].min(to)
    };
    let quote = |range: std::ops::Range<usize>| {
        let before = if range.start > 0 { "…" } else { "" };
        let after = if range.end < name.len() { "…" } else { "" };
        format!("“{before}{}{after}”", name[range].trim())
    };
    for radius in (1..=BUTTON_MAX).rev() {
        let piece = around(different, radius);
        if name[piece.clone()].trim().is_empty() {
            continue;
        }
        let mut excerpt = quote(piece.clone());
        if let Some(word) = protected.iter().find(|w| w.start < piece.start || w.end > piece.end) {
            let context = around(word.start, radius.clamp(7, 16));
            if context.end <= piece.start {
                excerpt = format!("{}  {excerpt}", quote(context));
            } else if context.start >= piece.end {
                excerpt = format!("{excerpt}  {}", quote(context));
            } else {
                excerpt = quote(context.start.min(piece.start)..context.end.max(piece.end));
            }
        }
        let text = format!("{}  {excerpt}", index + 1);
        if fits(&text) {
            return text;
        }
    }
    format!("{}  …", index + 1)
}

fn visible(banner: &Banner) -> usize {
    let limit = if banner.sealed || (banner.stays() && banner.has_view) {
        REQUEST_BUTTONS_MAX
    } else {
        BUTTONS_MAX
    };
    limit.min(banner.buttons.len())
}

fn distinguish(banner: &mut Banner) {
    let count = visible(banner);
    let buttons = &mut banner.buttons[..count];
    if count < 2 || !buttons.iter().any(|b| b.label.chars().nth(BUTTON_MAX).is_some()) {
        return;
    }

    let short: Vec<_> = buttons.iter().map(|b| cut(&b.label, BUTTON_MAX)).collect();
    if !short.iter().enumerate().any(|(i, name)| short[..i].contains(name)) {
        return;
    }
    let original: Vec<_> = buttons.iter().map(|b| cut(&b.label, DISPLAY_MAX)).collect();
    for (index, name) in original.iter().enumerate() {
        if name == &short[index] || original.iter().filter(|other| *other == name).count() > 1 {
            continue;
        }
        let peers: Vec<_> = (0..count)
            .filter(|&i| i != index && short[i] == short[index])
            .map(|i| original[i].as_str())
            .collect();
        if peers.is_empty() {
            continue;
        }
        let available = |candidate: &str| {
            !short.iter().any(|s| s == candidate) && !buttons[..index].iter().any(|b| b.label == candidate)
        };
        let label = abbreviate(name, &peers, available).or_else(|| {
            lengths(clusters(name).iter()).into_iter().rev()
                .filter(|head| head.chars + 5 <= BUTTON_MAX && !splits_word(name, head.bytes))
                .map(|head| format!("{} “{}…”", index + 1, name[..head.bytes].trim_end()))
                .find(|text| available(text))
        });
        if let Some(label) = label {
            buttons[index].label = label;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Length {
    bytes: usize,
    chars: usize,
}

fn lengths<'a>(glyphs: impl Iterator<Item = &'a MissingGlyph>) -> Vec<Length> {
    let mut length = Length::default();
    let mut ends = Vec::new();
    for glyph in glyphs {
        let cluster = glyph.grapheme();
        length.chars += cluster.chars().count();
        if length.chars >= BUTTON_MAX - 1 {
            break;
        }
        length.bytes += cluster.len();
        ends.push(length);
    }
    ends
}

fn letter(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '\'' | '’')
}

fn splits_word(text: &str, at: usize) -> bool {
    text[..at].ends_with(letter) && text[at..].starts_with(letter)
}

fn negatives(text: &str) -> Vec<std::ops::Range<usize>> {
    let boundary = |c: char| !c.is_ascii_alphabetic() && !matches!(c, '\'' | '’');
    let mut ranges = Vec::new();
    let mut start = 0;
    let mut previous = "";
    for part in text.split_inclusive(boundary) {
        let word = part.trim_end_matches(boundary);
        let end = start + word.len();
        if !word.is_empty() {
            let lower = word.to_ascii_lowercase();
            if matches!(lower.as_str(), "no" | "not" | "never" | "without" | "cannot")
                || lower.ends_with("n't") || lower.ends_with("n’t")
            {
                let from = if lower == "not" && previous.eq_ignore_ascii_case("do ") {
                    start - previous.len()
                } else {
                    start
                };
                ranges.push(from..end);
            }
        }
        previous = part;
        start += part.len();
        if part.ends_with(['不', '未', '无', '没', '勿', '别', '禁', '拒', '非', '否']) {
            ranges.push(end..start);
        }
        if ranges.len() >= BUTTON_MAX {
            break;
        }
    }
    ranges
}

fn abbreviate(name: &str, peers: &[&str], available: impl Fn(&str) -> bool) -> Option<String> {
    let indices = name.char_indices().map(|(at, _)| at);
    let edges = indices.clone().take(BUTTON_MAX).chain(indices.rev().take(BUTTON_MAX));
    let glyphs = MissingGlyph::for_text_indices(name, &[], edges, |_| FallbackFontClass::Proportional);
    let heads = lengths(glyphs.iter());
    let tails = lengths(glyphs.iter().rev());
    let protected = negatives(name);
    let mut best = None;
    for tail in tails {
        let start = name.len() - tail.bytes;
        let end = &name[start..];
        if end.starts_with(' ') || peers.iter().any(|other| other.ends_with(end)) {
            continue;
        }
        for head in &heads {
            let first = &name[..head.bytes];
            if first.ends_with(' ') || head.chars + tail.chars + GAP.chars().count() > BUTTON_MAX
                || protected.iter().any(|word| word.end > head.bytes && word.start < start)
            {
                continue;
            }
            let score = (
                !splits_word(name, head.bytes) && !splits_word(name, start),
                head.chars.min(2 * tail.chars),
                head.chars + tail.chars,
                head.chars,
            );
            if best.as_ref().is_none_or(|(rank, _)| score > *rank) {
                let candidate = format!("{first}{GAP}{end}");
                if available(&candidate) {
                    best = Some((score, candidate));
                }
            }
        }
    }
    best.map(|(_, label)| label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_shell_core::arbiter::{attention::Cause, banner::Button, lane::Lane};

    fn notice(names: &[&str]) -> Banner {
        let buttons = names.iter().enumerate().map(|(i, name)| Button {
            label: (*name).into(),
            action: format!("save:{i}"),
            shortcut: format!("Ctrl+{i}"),
            confirm: "Save now?".into(),
            delay_ms: 500,
            after_reading: true,
            ..Button::default()
        }).collect();
        Banner { buttons, ..Banner::default() }
    }

    fn queued(mut banner: Banner) -> Banner {
        distinguish(&mut banner);
        banner.cleaned()
    }

    #[test]
    fn matching_prefixes_keep_the_destination_and_the_exact_answer() {
        let prefix = format!("{}📦", "字".repeat(22));
        let first = format!("{prefix}到甲");
        let second = format!("{prefix}到乙");
        let mut original = notice(&[&first, &second]);
        let card = queued(original.clone());
        for (i, end) in ["到甲", "到乙"].into_iter().enumerate() {
            let label = &card.buttons[i].label;
            assert!(label.starts_with('字') && label.contains('…') && label.ends_with(end));
            assert!(label.chars().count() <= BUTTON_MAX);
            original.buttons[i].label.clone_from(label);
        }
        assert_eq!(card, original);
        assert_eq!(queued(card.clone()), card);
    }

    #[test]
    fn a_discarded_choice_cannot_shorten_a_visible_one() {
        let first = "Save the meeting recording in North Pier";
        let last = "Save the meeting recording in South Pier";
        let mut card = notice(&[first, "Later", "Open", "Link", "Share", "Edit", last]);
        for (sealed, lane, view, count) in [
            (false, Lane::NeedsYou, false, 2),
            (false, Lane::NeedsYou, true, 6),
            (true, Lane::Ongoing, false, 6),
            (false, Lane::Ongoing, true, 2),
        ] {
            card.lane = lane;
            card.cause = Cause::NeedsAnswer;
            card.sealed = sealed;
            card.has_view = view;
            card.buttons[2].label = if count == 2 { last } else { "Open" }.into();
            assert_eq!(queued(card.clone()), card.clone().cleaned());
        }
        let same = notice(&[first, first]);
        assert_eq!(queued(same.clone()), same.cleaned());
    }

    #[test]
    fn an_omission_keeps_negation_and_whole_clusters() {
        let prefix = "Do not send the archived recordings to ";
        let card = queued(notice(&[&format!("{prefix}North Pier"), &format!("{prefix}South Pier")]));
        for (button, end) in card.buttons.iter().zip(["North Pier", "South Pier"]) {
            assert!(button.label.starts_with("Do not") && button.label.ends_with(end));
        }
        let base = "Send this package to the selected destination and ";
        let card = queued(notice(&[&format!("{base}do not install"), &format!("{base}install")]));
        assert!(card.buttons[0].label.ends_with("not install"));
        assert!(card.buttons[1].label.ends_with("install"));
        assert!(!card.buttons[1].label.contains("not"));
        for cluster in ["e\u{301}", "👩🏽‍💻", "🇨🇳", "👨‍👩‍👧‍👦"] {
            let name = format!("不覆盖{}旧文件", cluster.repeat(13));
            let card = queued(notice(&[&format!("{name}甲"), &format!("{name}乙")]));
            for (button, end) in card.buttons.iter().zip(['甲', '乙']) {
                let (head, tail) = button.label.split_once('…').unwrap();
                assert!(head.starts_with('不') && tail.ends_with(end));
                let rest = button.label.replace(cluster, "");
                assert!(!rest.contains(|c| cluster.contains(c)));
            }
        }
    }
}
