use std::{
    borrow::Cow,
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use encoding_rs::{Encoding, GB18030};

use super::found::FoundLyrics;
use super::matching::{clean_title, fold, same_artist, variant_conflict};
use super::ttml;

const MAX_FILE_BYTES: u64 = 512 * 1024;

pub(super) fn stem_score(stem: &str, title: &str, artist: &str) -> u8 {
    let playing = title;
    let title = clean_title(playing);
    if title.is_empty() {
        return 0;
    }
    let stem = fold(stem);
    let named = |part: &str| clean_title(part) == title && !variant_conflict(playing, part);
    if let Some((left, right)) = stem.split_once(" - ") {
        if (named(right) && !artist.is_empty() && same_artist(left, artist))
            || (named(left) && !artist.is_empty() && same_artist(right, artist))
        {
            return 2;
        }
    }
    u8::from(named(&stem))
}

fn tally(text: &str) -> (usize, usize) {
    let bad = text.chars().filter(|c| *c == char::REPLACEMENT_CHARACTER).count();
    let wide = text.chars().filter(|c| !c.is_ascii() && *c != char::REPLACEMENT_CHARACTER).count();
    (bad, wide)
}

fn reads_as_chinese(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let latin = |at: Option<usize>| at.and_then(|at| chars.get(at)).is_some_and(char::is_ascii_alphabetic);
    let (mut wide, mut inside_words) = (0, 0);
    for (at, c) in chars.iter().enumerate() {
        if c.is_ascii() || *c == char::REPLACEMENT_CHARACTER {
            continue;
        }
        wide += 1;
        inside_words += usize::from(latin(at.checked_sub(1)) || latin(Some(at + 1)));
    }
    inside_words * 4 < wide * 3
}

fn decode(bytes: &[u8]) -> Cow<'_, str> {
    if let Some((encoding, _)) = Encoding::for_bom(bytes) {
        return encoding.decode_with_bom_removal(bytes).0;
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(text);
    }
    let utf8 = String::from_utf8_lossy(bytes);
    let (bad, wide) = tally(&utf8);
    if bad * 4 <= wide {
        return utf8;
    }
    let (chinese, _) = GB18030.decode_without_bom_handling(bytes);
    if tally(&chinese).0 < bad && reads_as_chinese(&chinese) {
        return chinese;
    }
    utf8
}

fn read(path: &Path, ttml: bool) -> Option<FoundLyrics> {
    let bytes = fs::read(path).ok()?;
    let text = decode(&bytes).into_owned();
    if ttml {
        return ttml::to_lyrics(&text);
    }
    Some(FoundLyrics { lrc: text, translation: None })
}

pub(super) fn find(folder: &Path, title: &str, artist: &str) -> Option<FoundLyrics> {
    let mut found: Vec<(u8, String, bool, PathBuf)> = Vec::new();
    for entry in fs::read_dir(folder).ok()?.flatten() {
        let path = entry.path();
        let extension = path.extension().map(|extension| extension.to_ascii_lowercase());
        let ttml = extension.as_deref().is_some_and(|extension| extension == "ttml");
        let lrc = extension.as_deref().is_some_and(|extension| extension == "lrc");
        let small = entry.metadata().is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_FILE_BYTES);
        if !(lrc || ttml) || !small {
            continue;
        }
        let Some(stem) = path.file_stem().map(|stem| stem.to_string_lossy().to_string()) else {
            continue;
        };
        let score = stem_score(&stem, title, artist);
        if score > 0 {
            found.push((score, stem, ttml, path));
        }
    }
    let best = found.iter().map(|(score, ..)| *score).max()?;
    let stems: HashSet<&str> = found.iter().filter(|(score, ..)| *score == best).map(|(_, stem, ..)| stem.as_str()).collect();
    if best == 1 && stems.len() > 1 {
        return None;
    }
    let mut candidates: Vec<&(u8, String, bool, PathBuf)> = found.iter().filter(|(score, ..)| *score == best).collect();
    candidates.sort_by(|left, right| left.1.cmp(&right.1).then(right.2.cmp(&left.2)));
    let stem = candidates.first()?.1.clone();
    candidates.iter().filter(|(_, other, ..)| *other == stem).find_map(|(_, _, ttml, path)| read(path, *ttml))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyric_files_saved_in_utf16_or_gbk_are_read() {
        let folder = std::env::temp_dir().join(format!("fuyu-lyrics-encoding-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let text = "[00:01.00]故事的小黄花";
        let little: Vec<u8> = [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let big: Vec<u8> = [0xfe, 0xff].into_iter().chain(text.encode_utf16().flat_map(u16::to_be_bytes)).collect();
        let gbk = [b"[00:01.00]".as_slice(), &[0xb9, 0xca, 0xca, 0xc2, 0xb5, 0xc4, 0xd0, 0xa1, 0xbb, 0xc6, 0xbb, 0xa8]].concat();
        let lrc = |bytes: &[u8]| {
            fs::write(folder.join("晴天.lrc"), bytes).unwrap();
            find(&folder, "晴天", "周杰伦").map(|found| found.lrc)
        };
        assert_eq!(lrc(&little).as_deref(), Some(text));
        assert_eq!(lrc(&big).as_deref(), Some(text));
        assert_eq!(lrc(&gbk).as_deref(), Some(text));
        assert_eq!(lrc(b"[00:01.00]caf\xe9 au lait").as_deref(), Some("[00:01.00]caf\u{fffd} au lait"));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn file_names_are_scored_by_title_and_artist() {
        assert_eq!(stem_score("周杰伦 - 晴天", "晴天", "周杰伦"), 2);
        assert_eq!(stem_score("晴天 - 周杰伦", "晴天 (Live)", "周杰伦"), 2);
        assert_eq!(stem_score("晴天", "晴天", "周杰伦"), 1);
        assert_eq!(stem_score("别人 - 晴天", "晴天", "周杰伦"), 0);
        assert_eq!(stem_score("七里香", "晴天", "周杰伦"), 0);
    }

    #[test]
    fn a_file_of_a_remix_or_backing_track_is_not_the_original() {
        for stem in ["周杰伦 - 晴天 (伴奏)", "晴天 (伴奏) - 周杰伦", "晴天 (Remix Version)", "晴天 (純音樂 Version)", "晴天 - Instrumental Version"] {
            assert_eq!(stem_score(stem, "晴天", "周杰伦"), 0, "{stem}");
        }
        assert_eq!(stem_score("周杰伦 - 晴天 (伴奏)", "晴天 (伴奏)", "周杰伦"), 2);
        assert_eq!(stem_score("DJ Okawari - Flower Dance", "Flower Dance", "DJ Okawari"), 2);
    }

    #[test]
    fn traditional_gbk_and_damaged_files_still_decode() {
        let read = |bytes: &[u8]| decode(bytes).into_owned();
        let gbk = |text: &str| GB18030.encode(text).0.into_owned();
        let traditional = "[00:01.00]張學友 - 吻別\n[00:02.00]陳奕迅 - 浮誇";
        assert_eq!(read(&gbk(traditional)), traditional);
        let mixed = "[00:01.00]我的iPhone\n[00:02.00]Baby 愛你 forever";
        assert_eq!(read(&gbk(mixed)), mixed);
        let damaged = [gbk(traditional), b"\n[00:03.00]\xff".to_vec()].concat();
        assert_eq!(read(&damaged), format!("{traditional}\n[00:03.00]\u{fffd}"));
        let utf8 = [b"[00:01.00]\xe6\x95\x85\xe4\xba\x8b\n[00:02.00]\xe5\xb0\x8f\xe8\x8a\xb1\n[00:03.00]don".as_slice(), b"\x92t"].concat();
        assert_eq!(read(&utf8), "[00:01.00]故事\n[00:02.00]小花\n[00:03.00]don\u{fffd}t");
        assert_eq!(read(b"[00:01.00]cora\xe7\xe3o"), "[00:01.00]cora\u{fffd}\u{fffd}o");
        assert_eq!(read(b"[00:01.00]caf\xe9 au lait"), "[00:01.00]caf\u{fffd} au lait");
    }

    #[test]
    fn the_folder_gives_the_named_file_and_never_guesses_between_two() {
        let folder = std::env::temp_dir().join(format!("fuyu-lyrics-{}", std::process::id()));
        fs::create_dir_all(folder.join("sub")).unwrap();
        fs::write(folder.join("周杰伦 - 晴天.lrc"), "\u{feff}[00:01.00]故事的小黄花").unwrap();
        fs::write(folder.join("七里香.lrc"), "[00:01.00]窗外的麻雀").unwrap();
        fs::write(folder.join("sub").join("稻香.lrc"), "[00:01.00]对这个世界").unwrap();
        let lrc = |title: &str| find(&folder, title, "周杰伦").map(|found| found.lrc);
        assert_eq!(lrc("晴天").as_deref(), Some("[00:01.00]故事的小黄花"));
        assert_eq!(lrc("七里香").as_deref(), Some("[00:01.00]窗外的麻雀"));
        assert_eq!(lrc("稻香"), None);
        fs::write(folder.join("周杰伦 - 晴天.TTML"), r#"<tt><body><div><p begin="00:02.000" end="00:03.000" itunes:key="L1"><span begin="00:02.000" end="00:03.000">故事的小黄花</span><span ttm:role="x-translation">flowers</span></p></div></body></tt>"#).unwrap();
        let word_timed = find(&folder, "晴天", "周杰伦").unwrap();
        assert_eq!(word_timed.lrc, "[00:02.00]<00:02.00>故事的小黄花<00:03.00>\n[00:03.00]\n");
        assert_eq!(word_timed.translation.as_deref(), Some("[00:02.00]flowers\n"));
        fs::write(folder.join("周杰伦 - 晴天.TTML"), "<tt>broken").unwrap();
        assert_eq!(lrc("晴天").as_deref(), Some("[00:01.00]故事的小黄花"));
        fs::write(folder.join("稻香.ttml"), "<tt>").unwrap();
        assert_eq!(lrc("稻香"), None);
        fs::write(folder.join("七里香 - 别人.lrc"), "x").unwrap();
        fs::write(folder.join("七里香 (Live).lrc"), "y").unwrap();
        assert_eq!(lrc("七里香"), None);
        assert_eq!(find(&folder.join("missing"), "晴天", "周杰伦"), None);
        fs::remove_dir_all(&folder).unwrap();
    }
}
