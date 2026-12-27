use app_shell_core::arbiter::{
    banner::Banner,
    limits::{BUTTON_MAX, BUTTONS_MAX, REQUEST_BUTTONS_MAX, cut},
};
use gpui::{FallbackFontClass, MissingGlyph};

const LABEL_CELLS: usize = 22;

pub(super) fn abbreviated(name: &str) -> bool {
    name.split_once('…').is_some_and(|(head, tail)| !head.is_empty() && !tail.is_empty())
}

pub(crate) fn distinguish(banner: &mut Banner) {
    let limit = if banner.sealed || (banner.stays() && banner.has_view) {
        REQUEST_BUTTONS_MAX
    } else {
        BUTTONS_MAX
    };
    let count = limit.min(banner.buttons.len());
    let buttons = &mut banner.buttons[..count];
    if count < 2 || !buttons.iter().any(|b| b.label.chars().nth(BUTTON_MAX).is_some()) {
        return;
    }

    let short: Vec<_> = buttons.iter().map(|b| cut(&b.label, BUTTON_MAX)).collect();
    if !short.iter().enumerate().any(|(i, name)| short[..i].contains(name)) {
        return;
    }
    let original: Vec<_> = buttons.iter().map(|b| cut(&b.label, usize::MAX)).collect();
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
        if let Some(label) = abbreviate(name, &peers, |candidate| {
            !short.iter().any(|s| s == candidate) && !buttons[..index].iter().any(|b| b.label == candidate)
        }) {
            buttons[index].label = label;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Length {
    bytes: usize,
    chars: usize,
    cells: usize,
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
        length.cells += if cluster.is_ascii() { 1 } else { 2 };
        ends.push(length);
    }
    ends
}

fn splits_word(text: &str, at: usize) -> bool {
    let letter = |c: char| c.is_ascii_alphanumeric() || matches!(c, '\'' | '’');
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
            if first.ends_with(' ') || head.chars + tail.chars >= BUTTON_MAX
                || head.cells + tail.cells >= LABEL_CELLS
                || protected.iter().any(|word| word.end > head.bytes && word.start < start)
            {
                continue;
            }
            let score = (
                !splits_word(name, head.bytes) && !splits_word(name, start),
                head.cells.min(tail.cells),
                head.cells + tail.cells,
                head.cells,
            );
            if best.as_ref().is_none_or(|(rank, _)| score > *rank) {
                let candidate = format!("{first}…{end}");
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
