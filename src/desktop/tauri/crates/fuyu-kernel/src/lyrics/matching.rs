pub(super) const DURATION_TOLERANCE_MS: i64 = 3000;
pub(super) const RELAXED_DURATION_TOLERANCE_MS: i64 = 6000;
pub(super) const FALLBACK_DURATION_TOLERANCE_MS: i64 = 3_000;

const FEATURE_MARKERS: &[&str] = &["feat.", "feat ", "featuring ", "ft."];
const BRACKETS: &[(char, char)] = &[('(', ')'), ('[', ']'), ('【', '】')];
const NOTE_SEPARATORS: &[char] = &[',', '、', ';', '/'];
const VERSION_WORDS: &[&str] = &["live", "remaster", "remastered", "version", "edit", "mix", "mono", "stereo", "伴奏", "现场"];
const VARIANT_MARKERS: &[&str] = &["dj", "remix", "伴奏", "纯音乐", "instrumental", "karaoke", "童声", "加快", "加速", "降调", "慢摇", "sped up", "slowed", "nightcore"];

pub(super) fn fold(text: &str) -> String {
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
    if let Some((head, tail)) = text.split_once(" - ") {
        if names_version(tail) {
            editions.push(edition_words(tail));
            text = head.to_string();
        }
    }
    (text.trim().to_string(), editions.join(" "))
}

pub(super) fn clean_title(title: &str) -> String {
    split_title(title).0
}

pub(super) fn title_key(title: &str) -> String {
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

pub(super) fn base_title(title: &str) -> String {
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

pub(super) fn variant_conflict(playing: &str, found: &str) -> bool {
    let playing = simplify_variant_words(&fold(playing));
    let found = simplify_variant_words(&fold(found));
    VARIANT_MARKERS.iter().any(|marker| contains_marker(&found, marker) && !contains_marker(&playing, marker))
}

fn artist_looks_like_dj(artist: &str) -> bool {
    let artist = fold(artist);
    contains_marker(&artist, "dj") || artist.contains("remix")
}

pub(super) fn title_fallback_eligible(title: &str) -> bool {
    let base = base_title(title);
    let chars: Vec<char> = base.chars().filter(|c| !c.is_whitespace()).collect();
    let has_cjk = chars.iter().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(c));
    if has_cjk {
        chars.len() >= 2
    } else {
        chars.len() >= 4
    }
}

fn close_within(playing_ms: i64, found_ms: i64, tolerance_ms: i64) -> bool {
    playing_ms <= 0 || found_ms <= 0 || (playing_ms - found_ms).abs() <= tolerance_ms
}

pub(super) fn track_rank(playing: (&str, &str, i64), found: (&str, &str, i64), allow_title_fallback: bool) -> Option<(u8, bool, i64)> {
    let simple = |text: &str| super::to_simplified(text).unwrap_or_else(|| text.to_string());
    let playing_title = simple(playing.0);
    let found_title = simple(found.0);
    let playing_artist = simple(playing.1);
    let found_artist = simple(found.1);
    let exact_title = title_key(&found_title) == title_key(&playing_title);
    let same_base = exact_title || base_title(&found_title) == base_title(&playing_title);
    if !same_base {
        return None;
    }
    let artist_match = same_artist(&found_artist, &playing_artist);
    let known_diff = if playing.2 > 0 && found.2 > 0 { Some((playing.2 - found.2).abs()) } else { None };
    let conflict = variant_conflict(&playing_title, &found_title);
    if exact_title && artist_match && !conflict && close_within(playing.2, found.2, DURATION_TOLERANCE_MS) {
        return Some((0, false, known_diff.unwrap_or(0)));
    }
    if artist_match && !conflict && close_within(playing.2, found.2, RELAXED_DURATION_TOLERANCE_MS) {
        return Some((1, false, known_diff.unwrap_or(RELAXED_DURATION_TOLERANCE_MS)));
    }
    if !allow_title_fallback || !title_fallback_eligible(&playing_title) {
        return None;
    }
    let diff = known_diff.filter(|diff| *diff <= FALLBACK_DURATION_TOLERANCE_MS)?;
    if conflict {
        return None;
    }
    let tier = if exact_title { 2 } else { 3 };
    let dj_penalty = !artist_looks_like_dj(&playing_artist) && artist_looks_like_dj(&found_artist);
    Some((tier, dj_penalty, diff))
}

fn artist_names(artists: &str) -> Vec<String> {
    let folded = fold(artists).replace(" feat. ", ",").replace(" ft. ", ",").replace(" & ", ",");
    folded
        .split([',', '/', '、', ';', '&'])
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

pub(super) fn same_artist(a: &str, b: &str) -> bool {
    let (a, b) = (artist_names(a), artist_names(b));
    a.is_empty() || b.is_empty() || a.iter().any(|name| b.contains(name))
}

pub(super) fn same_track(playing: (&str, &str, i64), found: (&str, &str, i64)) -> bool {
    let simple = |text: &str| super::to_simplified(text).unwrap_or_else(|| text.to_string());
    let (playing_title, found_title) = (simple(playing.0), simple(found.0));
    title_key(&found_title) == title_key(&playing_title)
        && !variant_conflict(&playing_title, &found_title)
        && same_artist(&simple(found.1), &simple(playing.1))
        && close_duration(playing.2, found.2)
}

pub(super) fn close_duration(playing_ms: i64, found_ms: i64) -> bool {
    close_within(playing_ms, found_ms, DURATION_TOLERANCE_MS)
}

const TRADITIONAL_ONLY: &str = "們個這來時對說會為國與過還見裡開關點嗎聽買門問題經從後兩學頭電話車長際愛夢錯風雲讓將歲憶淚離間遠應聲樣無給隨盡難燈繼續萬髮臉憂鬱戀輕遙燒飄縷劃鎖鑰塵撣髒談顛飽滄調養記暫詳邊楊歡樂謝閃覺寫們歌語書紅綠藍誰變處張帶塊";

pub(super) fn traditional_chars(text: &str) -> usize {
    text.chars().filter(|c| TRADITIONAL_ONLY.contains(*c)).count()
}

pub(super) fn named_in_simplified(title: &str, artist: &str) -> bool {
    let name = format!("{title}{artist}");
    name.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)) && traditional_chars(&name) == 0
}

pub(super) fn cache_key(title: &str, artist: &str, duration_ms: i64) -> String {
    let (mut name, edition) = split_title(title);
    if !edition.is_empty() {
        name = format!("{name}\u{1e}{edition}");
    }
    format!("{name}\u{1f}{}\u{1f}{}", fold(artist), (duration_ms + 1000) / 2000)
}

pub(super) fn stable_hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_lose_version_notes_and_featured_artists() {
        assert_eq!(clean_title("晴天 (Live)"), "晴天");
        assert_eq!(clean_title("Yesterday - Remastered 2009"), "yesterday");
        assert_eq!(clean_title("Song (feat. Someone)"), "song");
        assert_eq!(clean_title("Song feat. Someone"), "song");
        assert_eq!(clean_title("ＡＢＣ　（Live）"), "abc");
        assert_eq!(clean_title("七里香 (周杰伦)"), "七里香 (周杰伦)");
        assert_eq!(clean_title("Back - Home"), "back - home");
    }

    #[test]
    fn an_original_is_never_given_the_lyrics_of_a_remix_or_backing_track() {
        assert_eq!(track_rank(("Song", "A", 200_000), ("Song (Remix)", "A", 200_000), false), None);
        assert_eq!(track_rank(("晴天", "周杰伦", 269_000), ("晴天 (伴奏)", "周杰伦", 269_000), false), None);
        assert!(!same_track(("晴天", "周杰伦", 269_000), ("晴天 (伴奏)", "周杰伦", 269_000)));
        assert!(track_rank(("Song (Remix)", "A", 200_000), ("Song (Remix)", "A", 200_000), false).is_some_and(|rank| rank.0 == 0));
        assert_eq!(clean_title("Song (Alive)"), "song (alive)");
        assert_eq!(clean_title("Song (Remix)"), "song (remix)");
        assert_eq!(clean_title("Song (Radio Edit)"), "song");
    }

    #[test]
    fn traditional_variant_words_count_without_converting_the_title() {
        for found in ["晴天 (純音樂)", "晴天 (童聲版)", "晴天 (降調版)", "晴天 (慢搖版)", "晴天 (纯音樂)"] {
            assert!(variant_conflict("晴天", found), "{found}");
        }
        assert!(!variant_conflict("晴天 (纯音乐)", "晴天 (純音樂)"));
        assert!(!variant_conflict("晴天 (童聲版)", "晴天 (童声版)"));
        assert!(!variant_conflict("晴天", "晴天 (樂聲)"));
    }

    #[test]
    fn artists_match_when_they_share_a_name() {
        assert!(same_artist("周杰伦", "周杰倫, 周杰伦"));
        assert!(same_artist("Daft Punk feat. Pharrell Williams", "Pharrell Williams & Nile Rodgers"));
        assert!(same_artist("A / B", "b"));
        assert!(same_artist("", "Anyone"));
        assert!(!same_artist("Taylor Swift", "Taylor Swift Tribute Band"));
    }

    #[test]
    fn simplified_and_traditional_names_are_told_apart() {
        assert!(named_in_simplified("余香", "张小九"));
        assert!(!named_in_simplified("餘香", "張小九"));
        assert!(!named_in_simplified("Yesterday", "The Beatles"));
        assert_eq!(traditional_chars("劃一根火柴 將慵倦的夜點亮"), 3);
        assert_eq!(traditional_chars("划一根火柴 将慵倦的夜点亮"), 0);
    }

    #[test]
    fn durations_must_be_close_unless_unknown() {
        assert!(close_duration(200_000, 202_900));
        assert!(!close_duration(200_000, 204_000));
        assert!(close_duration(0, 120_000));
    }

    #[test]
    fn cache_keys_keep_version_notes_apart() {
        let key = |title: &str| cache_key(title, "周杰伦", 269_000);
        assert_eq!(key("晴天"), "晴天\u{1f}周杰伦\u{1f}135");
        for version in ["晴天 (Live)", "晴天（现场版）", "晴天 (伴奏)", "晴天 (Remix)", "晴天 (Remix feat. 某某)", "晴天 feat. 某某 Remix", "晴天 - Remastered", "晴天 [Radio Edit]", "晴天 (DJ Mix)", "晴天 (feat. 某某 純音樂)", "晴天 feat. 某某 童聲版", "晴天 (ft. 某某 降調版)", "晴天 (feat. 某某 現場版)"] {
            assert_ne!(key(version), key("晴天"), "{version}");
        }
        assert_ne!(key("晴天 (Live)"), key("晴天 (伴奏)"));
        assert_eq!(key("晴天（Live）"), key("晴天 - Live"));
        assert_eq!(key("晴天 (feat. 某某)"), key("晴天"));
    }

    #[test]
    fn a_featured_artist_is_dropped_without_the_notes_around_it() {
        let key = |title: &str| cache_key(title, "周杰伦", 269_000);
        for title in ["晴天 (钢琴版) (feat. 某某)", "晴天 feat. 某某 (钢琴版)", "晴天 (feat. 某某) (钢琴版)", "晴天 (钢琴版 feat. 某某)"] {
            assert_eq!(key(title), key("晴天 (钢琴版)"), "{title}");
        }
        assert_eq!(key("晴天 feat. 某某 - 钢琴版"), key("晴天 - 钢琴版"));
        assert_eq!(key("晴天 feat. 某某 - Live"), key("晴天 - Live"));
        assert_eq!(key("晴天 (feat. 某某 (S.H.E))"), key("晴天"));
        assert_eq!(clean_title("晴天 (Acoustic) [feat. 某某]"), "晴天 (acoustic)");
        assert_eq!(clean_title("晴天 (Feather)"), "晴天 (feather)");
        assert_ne!(key("晴天 feat. 某某 (現場版)"), key("晴天"));
    }

    #[test]
    fn a_note_beside_a_featured_artist_survives_the_punctuation_between_them() {
        let key = |title: &str| cache_key(title, "周杰伦", 269_000);
        for title in ["晴天 (钢琴版, feat. 某某)", "晴天 (feat. 某某, 钢琴版)", "晴天 （钢琴版，feat. 某某）", "晴天 (feat. 某某、钢琴版)", "晴天 (钢琴版、feat. 某某)", "晴天 (feat. 某某，钢琴版)"] {
            assert_eq!(key(title), key("晴天 (钢琴版)"), "{title}");
        }
        assert_eq!(key("晴天 (Live, feat. A)"), key("晴天 (Live)"));
        assert_eq!(key("晴天 (feat. A, Live)"), key("晴天 (Live)"));
        assert_eq!(key("晴天 (feat. A, B)"), key("晴天"));
        assert_eq!(clean_title("晴天 (钢琴版; feat. A)"), "晴天 (钢琴版)");
    }

    #[test]
    fn a_featured_artist_list_never_leaves_words_in_the_title() {
        for title in ["晴天 feat. 某某, Live", "晴天 feat. 某某, 钢琴版", "晴天 feat. 某某, DJ阿卓", "晴天 (feat. 某某, DJ阿卓)"] {
            assert_eq!(clean_title(title), "晴天", "{title}");
        }
        for title in ["Song feat. A, B & DJ Snake", "Song (feat. A, B & DJ Snake)"] {
            assert_eq!(clean_title(title), "song", "{title}");
        }
        for (title, kept) in [("Song (feat. B, Little Mix) (Remix)", "song (remix)"), ("Song (feat. B, Little Mix) (Pt. 2)", "song (pt. 2)"), ("Song (Pt. 2) (feat. A, Live)", "song (pt. 2)"), ("(feat. A, Live) Song", "song")] {
            assert_eq!(clean_title(title), kept, "{title}");
        }
        let key = |title: &str| cache_key(title, "周杰伦", 269_000);
        assert_ne!(key("晴天 feat. 某某, Live"), key("晴天"));
        assert_ne!(key("晴天 feat. 某某, 钢琴版"), key("晴天"));
        assert_eq!(key("晴天 (feat. A, DJ版)"), key("晴天 (DJ版)"));
    }

    #[test]
    fn cache_keys_ignore_small_duration_differences() {
        assert_eq!(cache_key("晴天", "周杰伦", 269_000), cache_key("晴天", "周杰伦", 269_400));
        assert_ne!(cache_key("晴天", "周杰伦", 269_000), cache_key("晴天", "周杰伦", 300_000));
        assert_eq!(stable_hash("abc"), 0xe71f_a219_0541_574b);
    }

    #[test]
    fn bracket_spacing_and_version_suffixes_match_without_accepting_dj_variants() {
        assert!(same_track(("听雨的声音(司凤版)", "李大吨", 140_000), ("听雨的声音 (司凤版)", "李大吨", 139_000)));
        assert!(same_track(("听雨的声音(司凤版)", "李大吨", 140_000), ("听雨的声音（司凤版）", "李大吨", 139_000)));
        assert_eq!(base_title("听雨的声音 (司凤版)"), "听雨的声音");
        assert_eq!(base_title("(Intro)"), "(intro)");
        assert_eq!(track_rank(("听雨的声音(司凤版)", "李大吨", 140_000), ("听雨的声音", "李大吨", 139_000), false), Some((1, false, 1000)));
        assert_eq!(track_rank(("半生半醉半愚昧", "泽桐", 184_000), ("半生半醉半愚昧", "张小健", 174_000), false), None);
        let plain = track_rank(("半生半醉半愚昧", "泽桐", 184_000), ("半生半醉半愚昧", "张小健", 183_000), true);
        let dj_artist = track_rank(("半生半醉半愚昧", "泽桐", 184_000), ("半生半醉半愚昧", "DJ鬼鬼于航", 183_000), true);
        assert!(plain.is_some() && dj_artist.is_some() && plain < dj_artist);
        assert_eq!(track_rank(("半生半醉半愚昧", "泽桐", 184_000), ("半生半醉半愚昧 (童声版)", "江小六", 184_000), true), None);
        assert_eq!(track_rank(("半生半醉半愚昧", "泽桐", 184_000), ("半生半醉半愚昧 (DJ版)", "灿哥", 184_000), true), None);
        assert_eq!(track_rank(("半生半醉半愚昧", "泽桐", 184_000), ("半生半醉半愚昧", "张小健", 174_000), true), None);
        assert_eq!(track_rank(("有能耐整死我(他们嘲笑我贬低我)", "颜十七", 167_000), ("有能耐整死我", "姜拾八", 0), true), None);
        assert_eq!(track_rank(("风过之后残花败柳(藏风禅意对唱版)", "放牛老马, 7paste, 阿佳央金", 146_500), ("风过之后残花败柳(慵懒朋克版)", "kaiii恩恩", 150_000), true), None);
        assert!(track_rank(("松花", "悟莫", 212_000), ("松花", "浮萍草、东北宣传队", 212_000), true).is_some());
        assert!(!title_fallback_eligible("你"));
        assert!(!title_fallback_eligible("Go"));
        assert!(title_fallback_eligible("松花"));
        assert!(title_fallback_eligible("Adjust"));
        assert!(track_rank(("Adjust", "Artist A", 180_000), ("Adjust", "Artist B", 180_000), true).is_some());
    }
}
