const DURATION_TOLERANCE_MS: i64 = 3000;
const RELAXED_DURATION_TOLERANCE_MS: i64 = 6000;
const FALLBACK_DURATION_TOLERANCE_MS: i64 = 3_000;

const FEATURE_MARKERS: &[&str] = &["feat.", "feat ", "featuring ", "ft."];
const BRACKETS: &[(char, char)] = &[('(', ')'), ('[', ']'), ('【', '】')];
const NOTE_SEPARATORS: &[char] = &[',', '、', ';', '/'];
const VERSION_WORDS: &[&str] = &["live", "remaster", "remastered", "version", "edit", "mix", "mono", "stereo", "伴奏", "现场"];
const VARIANT_MARKERS: &[&str] =
    &["dj", "remix", "伴奏", "纯音乐", "instrumental", "karaoke", "童声", "加快", "加速", "降调", "慢摇", "sped up", "slowed", "nightcore"];

pub fn fold(text: &str) -> String {
    let folded: String = text
        .chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' => ' ',
            _ => c,
        })
        .flat_map(char::to_lowercase)
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn names_version(text: &str) -> bool {
    VERSION_WORDS.iter().any(|word| contains_marker(text, word))
}

fn names_edition(text: &str) -> bool {
    let text = simplify_variant_words(text);
    names_version(&text) || VARIANT_MARKERS.iter().any(|marker| contains_marker(&text, marker))
}

fn edition_words(text: &str) -> String {
    let words = text.replace(['(', ')', '[', ']', '【', '】'], " ");
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn opens(c: char) -> bool {
    BRACKETS.iter().any(|&(left, _)| left == c)
}

fn closes(c: char) -> bool {
    BRACKETS.iter().any(|&(_, right)| right == c)
}

fn enclosing_bracket(before: &str) -> Option<usize> {
    let mut open = Vec::new();
    for (at, c) in before.char_indices() {
        if opens(c) {
            open.push(at);
        } else if closes(c) {
            open.pop();
        }
    }
    open.pop()
}

fn feature_credit(text: &str) -> Option<(usize, Option<usize>)> {
    FEATURE_MARKERS
        .iter()
        .flat_map(|marker| text.match_indices(marker))
        .filter_map(|(at, _)| {
            let bracket = enclosing_bracket(&text[..at]);
            let previous = text[..at].chars().next_back();
            let starts_word = match bracket {
                Some(_) => !previous.is_some_and(|c| c.is_ascii_alphabetic()),
                None => previous == Some(' '),
            };
            starts_word.then_some((at, bracket))
        })
        .min_by_key(|&(at, _)| at)
}

fn credit_end(text: &str, at: usize, bracketed: bool) -> usize {
    let mut depth = 0;
    for (offset, c) in text[at..].char_indices() {
        if opens(c) {
            if !bracketed && depth == 0 {
                return at + offset;
            }
            depth += 1;
        } else if closes(c) {
            if depth == 0 {
                return at + offset;
            }
            depth -= 1;
        } else if !bracketed && text[at + offset..].starts_with(" - ") {
            return at + offset;
        }
    }
    text.len()
}

fn note_after_credit(credit: &str) -> Option<usize> {
    credit.match_indices(NOTE_SEPARATORS).find_map(|(at, separator)| {
        let after = &credit[at + separator.len()..];
        let part = after.split(NOTE_SEPARATORS).next().unwrap_or_default().trim();
        let plain = simplify_variant_words(part);
        let note = part.ends_with('版')
            || names_version(&plain)
            || VARIANT_MARKERS.iter().any(|&marker| marker != "dj" && contains_marker(&plain, marker));
        note.then(|| credit.len() - after.trim_start().len())
    })
}

fn drop_feature_credits(mut text: String, editions: &mut Vec<String>) -> String {
    while let Some((at, bracket)) = feature_credit(&text) {
        let end = credit_end(&text, at, bracket.is_some());
        let mut note = note_after_credit(&text[at..end]).map(|offset| at + offset);
        let credit = &text[at..note.filter(|_| bracket.is_some()).unwrap_or(end)];
        if names_edition(credit) || (bracket.is_none() && note.is_some()) {
            editions.push(edition_words(credit.trim_end_matches(NOTE_SEPARATORS)));
        }
        if let Some(from) = note.filter(|&from| bracket.is_some() && names_version(&simplify_variant_words(&text[from..end]))) {
            editions.push(edition_words(&text[from..end]));
            note = None;
        }
        let kept = text[..at].trim_end_matches(|c: char| c.is_whitespace() || NOTE_SEPARATORS.contains(&c)).len();
        match (bracket, note) {
            (Some(open), Some(note)) => {
                let join = if text[open..kept].chars().count() == 1 { "" } else { ", " };
                text.replace_range(kept..note, join);
            }
            (Some(open), None) if text[open..kept].chars().count() == 1 => {
                let after = text[end..].chars().next().map_or(end, |close| end + close.len_utf8());
                text.replace_range(open..after, "");
            }
            (Some(_), None) => text.replace_range(kept..end, ""),
            (None, _) => text.replace_range(at..end, ""),
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn split_title(title: &str) -> (String, String) {
    let mut editions = Vec::new();
    let mut text = drop_feature_credits(fold(title), &mut editions);
    for open in ['(', '[', '【', '（'] {
        if let Some(start) = text.find(open) {
            let inner = &text[start..];
            if names_version(inner) {
                editions.push(edition_words(inner));
                text.truncate(start);
            }
        }
    }
    if let Some((head, tail)) = text.split_once(" - ")
        && names_version(tail)
    {
        editions.push(edition_words(tail));
        text = head.to_string();
    }
    (text.trim().to_string(), editions.join(" "))
}

pub fn clean_title(title: &str) -> String {
    split_title(title).0
}

pub fn title_key(title: &str) -> String {
    let cleaned = clean_title(title);
    let mut out = String::with_capacity(cleaned.len());
    let mut after_open = false;
    for ch in cleaned.chars() {
        let mapped = match ch {
            '（' => '(',
            '）' => ')',
            '【' => '[',
            '】' => ']',
            _ => ch,
        };
        if mapped == '(' || mapped == '[' {
            while out.ends_with(' ') {
                out.pop();
            }
            out.push(mapped);
            after_open = true;
        } else if mapped == ')' || mapped == ']' {
            while out.ends_with(' ') {
                out.pop();
            }
            out.push(mapped);
            after_open = false;
        } else if mapped == ' ' && after_open {
            continue;
        } else {
            out.push(mapped);
            after_open = false;
        }
    }
    out.trim().to_string()
}

pub fn base_title(title: &str) -> String {
    let key = title_key(title);
    let mut current = key.as_str();
    loop {
        let stripped = if let Some(rest) = current.strip_suffix(')') {
            rest.rfind('(').map(|at| rest[..at].trim())
        } else if let Some(rest) = current.strip_suffix(']') {
            rest.rfind('[').map(|at| rest[..at].trim())
        } else {
            None
        };
        match stripped {
            Some(next) if !next.is_empty() => current = next,
            _ => break,
        }
    }
    current.to_string()
}

fn contains_marker(haystack: &str, marker: &str) -> bool {
    if !marker.is_ascii() {
        return haystack.contains(marker);
    }
    let bytes = haystack.as_bytes();
    let mlen = marker.len();
    let mut offset = 0;
    while let Some(pos) = haystack[offset..].find(marker) {
        let start = offset + pos;
        let end = start + mlen;
        let left_ok = start == 0 || !bytes[start - 1].is_ascii_alphabetic();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphabetic();
        if left_ok && right_ok {
            return true;
        }
        offset = start + 1;
    }
    false
}

fn simplify_variant_words(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '純' => '纯',
            '樂' => '乐',
            '聲' => '声',
            '調' => '调',
            '搖' => '摇',
            '現' => '现',
            '場' => '场',
            _ => c,
        })
        .collect()
}

pub fn variant_conflict(playing: &str, found: &str) -> bool {
    let playing = simplify_variant_words(&fold(playing));
    let found = simplify_variant_words(&fold(found));
    VARIANT_MARKERS.iter().any(|marker| contains_marker(&found, marker) && !contains_marker(&playing, marker))
}

fn artist_looks_like_dj(artist: &str) -> bool {
    let artist = fold(artist);
    contains_marker(&artist, "dj") || artist.contains("remix")
}

pub fn title_fallback_eligible(title: &str) -> bool {
    let base = base_title(title);
    let chars: Vec<char> = base.chars().filter(|c| !c.is_whitespace()).collect();
    let has_cjk = chars.iter().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(c));
    if has_cjk { chars.len() >= 2 } else { chars.len() >= 4 }
}

fn close_within(playing_ms: i64, found_ms: i64, tolerance_ms: i64) -> bool {
    playing_ms <= 0 || found_ms <= 0 || (playing_ms - found_ms).abs() <= tolerance_ms
}

pub fn track_rank(playing: (&str, &str, i64), found: (&str, &str, i64), allow_title_fallback: bool) -> Option<(u8, bool, i64)> {
    let (playing_title, playing_artist, _) = playing;
    let (found_title, found_artist, _) = found;
    let exact_title = title_key(found_title) == title_key(playing_title);
    let same_base = exact_title || base_title(found_title) == base_title(playing_title);
    if !same_base {
        return None;
    }
    let artist_match = same_artist(found_artist, playing_artist);
    let known_diff = if playing.2 > 0 && found.2 > 0 { Some((playing.2 - found.2).abs()) } else { None };
    let conflict = variant_conflict(playing_title, found_title);
    if exact_title && artist_match && !conflict && close_within(playing.2, found.2, DURATION_TOLERANCE_MS) {
        return Some((0, false, known_diff.unwrap_or(0)));
    }
    if artist_match && !conflict && close_within(playing.2, found.2, RELAXED_DURATION_TOLERANCE_MS) {
        return Some((1, false, known_diff.unwrap_or(RELAXED_DURATION_TOLERANCE_MS)));
    }
    if !allow_title_fallback || !title_fallback_eligible(playing_title) {
        return None;
    }
    let diff = known_diff.filter(|diff| *diff <= FALLBACK_DURATION_TOLERANCE_MS)?;
    if conflict {
        return None;
    }
    let tier = if exact_title { 2 } else { 3 };
    let dj_penalty = !artist_looks_like_dj(playing_artist) && artist_looks_like_dj(found_artist);
    Some((tier, dj_penalty, diff))
}

fn artist_names(artists: &str) -> Vec<String> {
    let folded = fold(artists).replace(" feat. ", ",").replace(" ft. ", ",").replace(" & ", ",");
    folded.split([',', '/', '、', ';', '&']).map(str::trim).filter(|name| !name.is_empty()).map(str::to_string).collect()
}

pub fn same_artist(a: &str, b: &str) -> bool {
    let (a, b) = (artist_names(a), artist_names(b));
    a.is_empty() || b.is_empty() || a.iter().any(|name| b.contains(name))
}

pub fn same_track(playing: (&str, &str, i64), found: (&str, &str, i64)) -> bool {
    title_key(found.0) == title_key(playing.0)
        && !variant_conflict(playing.0, found.0)
        && same_artist(found.1, playing.1)
        && close_duration(playing.2, found.2)
}

pub fn close_duration(playing_ms: i64, found_ms: i64) -> bool {
    close_within(playing_ms, found_ms, DURATION_TOLERANCE_MS)
}

const TRADITIONAL_ONLY: &str = "們個這來時對說會為國與過還見裡開關點嗎聽買門問題經從後兩學頭電話車長際愛夢錯風雲讓將歲憶淚離間遠應聲樣無給隨盡難燈繼續萬髮臉憂鬱戀輕遙燒飄縷劃鎖鑰塵撣髒談顛飽滄調養記暫詳邊楊歡樂謝閃覺寫們歌語書紅綠藍誰變處張帶塊";

pub fn is_han(letter: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&letter)
}

pub fn traditional_chars(text: &str) -> usize {
    text.chars().filter(|c| TRADITIONAL_ONLY.contains(*c)).count()
}

pub fn is_traditional(text: &str) -> bool {
    traditional_chars(text) > 2
}

pub fn named_in_simplified(title: &str, artist: &str) -> bool {
    let name = format!("{title}{artist}");
    name.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)) && traditional_chars(&name) == 0
}

pub fn cache_key(title: &str, artist: &str, duration_ms: i64) -> String {
    let (mut name, edition) = split_title(title);
    if !edition.is_empty() {
        name = format!("{name}\u{1e}{edition}");
    }
    format!("{name}\u{1f}{}\u{1f}{}", fold(artist), (duration_ms + 1000) / 2000)
}

pub fn stable_hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests;
