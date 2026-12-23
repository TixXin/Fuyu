use super::*;

#[test]
fn lyric_files_saved_in_utf16_or_gbk_are_read() {
    let folder = std::env::temp_dir().join(format!("fuyu-lyrics-encoding-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let text = "[00:01.00]清晨的微风吹过山坡";
    let utf8_bom = [b"\xef\xbb\xbf".as_slice(), text.as_bytes()].concat();
    let little: Vec<u8> = [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let big: Vec<u8> = [0xfe, 0xff].into_iter().chain(text.encode_utf16().flat_map(u16::to_be_bytes)).collect();
    let lrc = |bytes: &[u8]| {
        fs::write(folder.join("晨风.lrc"), bytes).unwrap();
        find(&folder, "晨风", "林岸").map(|found| found.lrc)
    };
    assert_eq!(lrc(&utf8_bom).as_deref(), Some(text));
    assert_eq!(lrc(&little).as_deref(), Some(text));
    assert_eq!(lrc(&big).as_deref(), Some(text));
    assert_eq!(lrc(&GB18030.encode(text).0).as_deref(), Some(text));
    assert_eq!(lrc(b"[00:01.00]caf\xe9 au lait").as_deref(), Some("[00:01.00]caf\u{e9} au lait"));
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
fn simplified_and_traditional_gbk_lyrics_decode_as_gb18030() {
    for text in [
        "[00:01.00]時間會證明愛與恨\n[00:02.00]開關關掉這盞燈",
        "[00:01.00]风爱光不花开\n[00:02.00]风把光带走",
        "[ti:River Walk]\n[ar:Lin]\n[offset:0]\n[00:01.00]<00:01.00>春风<00:01.50>吹过安静的河岸\n[00:02.00]灯火照亮归来的小船",
        "[00:01.00]晚风吹散云朵",
        "[00:01.00]聽見遠處傳來的鐘聲",
    ] {
        assert_eq!(decode(&GB18030.encode(text).0), text, "{text}");
    }
}

#[test]
fn traditional_big5_lyrics_decode_as_big5_without_breaking_trail_brackets() {
    for text in [
        "[ti:Harbor]\n[offset:0]\n[00:01.00]微風吹過山嶺與海灣\n[00:02.00]月光灑滿歸途的石階",
        "[ti:半包糖]\n[00:01.00]街角買了半包糖",
        "[00:01.00]海風輕輕吹過窗前",
        "[00:01.00]春水映明月",
    ] {
        assert_eq!(decode(&BIG5.encode(text).0), text, "{text}");
    }
}

#[test]
fn a_short_three_line_big5_file_is_not_shown_as_garbled_gbk() {
    let text = "[00:01.00]夢裡花開\n[00:05.00]離開臺灣的時候\n[00:09.00]還記得你說的話";
    let bytes = BIG5.encode(text).0;
    assert_eq!(decode(&bytes), text);
}

#[test]
fn truncated_utf8_lyrics_with_few_bad_bytes_decode_as_lossy_utf8() {
    let prefix = "[00:01.00]清晨的阳光安静地洒在木头窗台\n[00:02.00]微风轻轻拂过远处的青色山";
    let truncated = [prefix.as_bytes(), &"\u{5c97}".as_bytes()[..2]].concat();
    assert_eq!(decode(&truncated), format!("{prefix}\u{fffd}"));
    let single_line = "[00:01.00]雨后的石板路映着路灯";
    let cut_one = [single_line.as_bytes(), &"\u{5149}".as_bytes()[..1]].concat();
    assert_eq!(decode(&cut_one), format!("{single_line}\u{fffd}"));
}

#[test]
fn french_spanish_and_german_windows_1252_lyrics_decode_without_garbling() {
    for text in [
        "[00:01.00]¿Ángel?\n[00:02.00]¡Órale!",
        "[00:01.00]“Ça va”",
        "[00:01.00]“Écoute”",
        "[ti:Matin]\n[00:01.00]“Où est le café près d’ici ?”\n[00:02.00]C’est déjà l’été là-bas",
        "[00:01.00]“¿Dónde está el niño del sueño?”",
        "[00:01.00]“Für schöne Träume auf der Straße”",
        "[00:01.00]Später blüht der Frühling über den Flüssen\n[00:02.00]“Größe und Wärme”",
        "[00:01.00]She said “I love you”\n[00:02.00]Rock ‘n’ roll, we don’t stop at the café",
    ] {
        assert_eq!(decode(&WINDOWS_1252.encode(text).0), text, "{text}");
    }
}

#[test]
fn unrecognized_legacy_encodings_fall_back_to_gb18030() {
    let cyrillic = b"[00:01.00]\xdd\xf2\xee \xf2\xe5\xf1\xf2 \xf1\xf2\xf0\xee\xea\xe8";
    assert_eq!(decode(cyrillic), GB18030.decode_without_bom_handling(cyrillic).0);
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
}

#[test]
fn damaged_utf8_files_stay_utf8() {
    let damaged = |pieces: &[&str]| {
        let bytes = pieces.iter().map(|piece| piece.as_bytes()).collect::<Vec<_>>().join(&0x92);
        assert_eq!(decode(&bytes), pieces.join("\u{fffd}"));
    };
    damaged(&["[00:01.00]我们都一样\n[00:01.00]We don", "t stop\n[00:02.00]你会明白\n[00:02.00]I can", "t go\n[00:03.00]再见吧\n[00:03.00]It", "s over, you", "re gone"]);
    damaged(&["[ti:晴天]\n[00:01.00]I don", "t know what you", "re saying, it", "s ", "fine", ""]);
    damaged(&["[00:01.00]café don", "t can", "t"]);
}

#[test]
fn western_files_are_not_read_as_chinese() {
    let quoted = b"She said \x93I love you\x94\nRock \x91n\x92 roll\nwe don\x92t stop at the caf\xe9 ";
    assert_eq!(decode(quoted), "She said \u{201c}I love you\u{201d}\nRock \u{2018}n\u{2019} roll\nwe don\u{2019}t stop at the café ");
    assert_eq!(decode(b"Con \xe9l\nComme \xe7a\ncora\xe7\xe3o\ncr\xe9\xe9e"), "Con él\nComme ça\ncoração\ncréée");
}

#[test]
fn chinese_next_to_english_letters_is_still_read() {
    let text = "[ar:A妹]\n[00:01.00]DJ版";
    assert_eq!(decode(&GB18030.encode(text).0), text);
}

#[test]
fn other_western_guesses_keep_the_letters_after_accented_bytes() {
    for (encoding, text) in [
        (encoding_rs::WINDOWS_1254, "[00:01.00]Yağmurlu bir şehirde şarkı söylüyorum\n[00:02.00]Gözlerin ışıl ışıl, içimde bir sızı"),
        (encoding_rs::WINDOWS_1250, "[00:01.00]Zażółć gęślą jaźń\n[00:02.00]Świeży śnieg przykrył łąkę"),
        (encoding_rs::WINDOWS_1257, "[00:01.00]Įlinkdama fechtuotojo špaga\n[00:02.00]Sublykčiojusi pragręžė apvalų arbūzą"),
    ] {
        let bytes = encoding.encode(text).0;
        assert_eq!(decode(&bytes), WINDOWS_1252.decode_without_bom_handling(&bytes).0, "{text}");
    }
}

fn previous_decode(bytes: &[u8]) -> String {
    let (mut valid, mut bad, mut short, mut long) = (0, 0, 0, 0);
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars().filter(|c| !c.is_ascii()) {
            valid += c.len_utf8();
            if c.len_utf8() > 2 {
                long += 1;
            } else {
                short += 1;
            }
        }
        bad += chunk.invalid().len();
    }
    if std::str::from_utf8(bytes).is_ok() || valid >= bad * 2 || (long >= 2 && long > short) {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let punctuation = |byte: u8| matches!(byte, 0x85 | 0x91..=0x97);
    let letter = |at: Option<usize>| at.and_then(|at| bytes.get(at)).is_some_and(u8::is_ascii_alphabetic);
    let (mut chinese, mut other, mut at) = (0, 0, 0);
    while let Some(&lead) = bytes.get(at) {
        if lead.is_ascii() {
            at += 1;
            continue;
        }
        match bytes.get(at + 1) {
            Some(&trail @ (0x40..=0x7e | 0x80..=0xfe)) if (0x81..=0xfe).contains(&lead) => {
                let western = trail.is_ascii()
                    || (punctuation(lead) && punctuation(trail))
                    || (lead >= 0xe0 && (trail >= 0xe0 || punctuation(trail)) && (letter(at.checked_sub(1)) || letter(Some(at + 2))));
                if western {
                    other += 1;
                } else {
                    chinese += 1;
                }
                at += 2;
            }
            _ => {
                other += 1;
                at += 1;
            }
        }
    }
    if chinese > 0 && chinese >= other {
        GB18030.decode_without_bom_handling(bytes).0.into_owned()
    } else if valid >= bad {
        String::from_utf8_lossy(bytes).into_owned()
    } else {
        WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned()
    }
}

fn kept(decoded: &str, original: &[char]) -> usize {
    let mut row = vec![0usize; original.len() + 1];
    for ch in decoded.chars() {
        let mut diagonal = 0;
        for (at, expected) in original.iter().enumerate() {
            let above = row[at + 1];
            row[at + 1] = if *expected == ch { diagonal + 1 } else { above.max(row[at]) };
            diagonal = above;
        }
    }
    row[original.len()]
}

fn damaged_copies(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut pick = move |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % limit as u64) as usize
    };
    let high: Vec<usize> = (0..bytes.len()).filter(|&at| !bytes[at].is_ascii()).collect();
    let mut copies = vec![bytes.to_vec()];
    for _ in 0..30 {
        let mut removed = bytes.to_vec();
        removed.remove(high[pick(high.len())]);
        copies.push(removed);
        copies.push(bytes[..pick(bytes.len()) + 1].to_vec());
        copies.push(bytes[..high[pick(high.len())] + 1].to_vec());
    }
    let last = *high.last().unwrap();
    copies.push(bytes[..last].to_vec());
    let line_end = bytes.iter().position(|&byte| byte == b'\n').unwrap_or(bytes.len());
    if let Some(&at) = high.iter().rfind(|&&at| at < line_end) {
        let mut half = bytes.to_vec();
        half.remove(at);
        copies.push(half);
    }
    copies
}

#[test]
fn damaged_files_are_never_read_worse_than_before() {
    let simplified = ["清晨的微风吹过山坡", "窗外的雨停了很久", "我们一起走过那条旧街道", "灯火照亮归来的小船", "夜色慢慢变深", "你说过的话我都记得"];
    let traditional = ["張學友唱過的那首老歌", "時間會證明愛與恨", "聽見遠處傳來的鐘聲", "開關關掉這盞燈", "讓風帶走所有遺憾", "陳舊的車站還亮著燈"];
    let english = ["I don’t know the way home", "We can’t go back again", "It’s over and you’re gone", "“Stay” she said… “stay”", "The café is closed tonight"];
    let western = [
        "“¿Dónde está el niño del sueño?”", "O passo a passo está aqui", "I love you, papá", "Für schöne Träume auf der Straße",
        "C’est déjà l’été là-bas", "Con él, como ça, coração", "We sing está tonight", "She said “CAFÉ” and left",
    ];
    let simplified_more = ["风吹过麦田的声音很轻", "他站在雨里不肯回家", "那年夏天我们什么都不怕", "别再问我为什么难过", "爱情来得太快就像龙卷风", "天青色等烟雨而我在等你"];
    let traditional_more = ["後來我總算學會了如何去愛", "可惜你早已遠去消失在人海", "這個世界變得太快讓我害怕", "難道說這就是所謂的命運", "從來沒有想過會離開妳", "雙手輕輕捧著一朵紅玫瑰"];
    let english_more = ["Don’t stop me now, I’m having", "You’re my sunshine—my only one", "‘Round here we don’t say goodbye…", "Señorita, ça va très bien", "Naïve melodies for you"];
    let western_more = [
        "Não há nada que eu não faça", "¡Qué bonito es el corazón!", "Über den Wolken muss die Freiheit grenzenlos sein", "Voilà l’été, où es-tu passé ?",
        "Perché tu sei così", "Mañana será otro día, mamá", "“Déjà vu” — c’est ça", "Straße, Fuß, Spaß…",
    ];
    let brief = ["我爱你", "晚安", "再见了吧", "别走开", "想你了", "下雨天"];
    let mut worse = Vec::new();
    let japanese = ["静かに歩いた", "涙がこぼれないように", "夜明けの町を一人で歩く", "君の声が聞こえるまで", "風の中で手を振った", "また会える日を待っている"];
    let bilingual = ["静かに歩いた / 静静地走着", "君の声が聞こえる / 听见你的声音", "また会える / 还会再见", "涙を拭いて / 擦干眼泪", "星が降る夜に / 在流星的夜里", "さよならは言わない / 不说再见"];
    let russian = ["Тихо падает снег", "Я иду домой", "Ночь темна и длинна", "Твой голос зовёт меня", "Мы снова будем вместе", "Ветер поёт за окном"];
    let mixed = ["(阿Sa) I love you", "Oh 我want it", "开party", "去party", "Baby 可可 tonight", "I love 會 baby"];
    for (name, encoding, lines) in [
        ("japanese", GB18030, &japanese[..]),
        ("brief utf-8 chinese", encoding_rs::UTF_8, &brief[..]),
        ("brief gbk chinese", GB18030, &brief[..]),
        ("japanese and chinese", GB18030, &bilingual[..]),
        ("russian", GB18030, &russian[..]),
        ("english with single chinese", GB18030, &mixed[..]),
        ("simplified", GB18030, &simplified[..]),
        ("traditional", GB18030, &traditional[..]),
        ("utf-8 chinese", encoding_rs::UTF_8, &simplified[..]),
        ("utf-8 english", encoding_rs::UTF_8, &english[..]),
        ("western", WINDOWS_1252, &western[..]),
        ("more simplified", GB18030, &simplified_more[..]),
        ("more traditional", GB18030, &traditional_more[..]),
        ("more utf-8 chinese", encoding_rs::UTF_8, &traditional_more[..]),
        ("more utf-8 english", encoding_rs::UTF_8, &english_more[..]),
        ("more western", WINDOWS_1252, &western_more[..]),
    ] {
        let mut samples: Vec<String> = vec![lines.iter().enumerate().map(|(at, line)| format!("[00:{at:02}.00]{line}")).collect::<Vec<_>>().join("\n")];
        samples.extend(lines.windows(3).map(|three| three.join("\n")));
        samples.extend(lines.iter().map(|line| format!("[00:01.00]{line}")));
        for sample in samples {
            let original: Vec<char> = sample.chars().collect();
            for bytes in damaged_copies(&encoding.encode(&sample).0) {
                let now = kept(&decode(&bytes), &original);
                let before = kept(&previous_decode(&bytes), &original);
                if now < before {
                    worse.push(format!("{name}: {before} -> {now} {:?}", decode(&bytes)));
                }
            }
        }
    }
    assert!(worse.is_empty(), "{} worse\n{}", worse.len(), worse.iter().step_by(worse.len() / 12 + 1).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn gbk_japanese_and_russian_lyrics_are_not_read_as_big5() {
    for text in [
        "[00:01.00]静かに歩いた\n[00:02.00]涙がこぼれないように",
        "[00:01.00]夜明けの町を一人で歩く\n[00:02.00]君の声が聞こえるまで",
        "[00:01.00]静かに歩いた\n[00:01.00]静静地走着\n[00:02.00]涙がこぼれないように\n[00:02.00]为了不让眼泪掉下来",
        "[00:01.00]Тихо падает снег\n[00:02.00]Я иду домой",
    ] {
        assert_eq!(decode(&GB18030.encode(text).0), text, "{text}");
    }
}

#[test]
fn a_single_chinese_character_beside_english_is_not_read_as_western() {
    for text in ["[00:01.00](阿Sa) I love you", "[00:01.00]Oh 我want it", "[00:01.00]开party\n[00:02.00]去party", "[00:01.00]I love 會 baby"] {
        assert_eq!(decode(&GB18030.encode(text).0), text, "{text}");
    }
}

#[test]
fn a_file_full_of_open_brackets_is_decoded_quickly() {
    let mut bytes = vec![0xe9];
    bytes.resize(128 * 1024, b'<');
    let started = std::time::Instant::now();
    assert_eq!(decode(&bytes).chars().count(), bytes.len());
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
}

#[test]
fn a_very_short_utf8_line_with_one_bad_spot_stays_utf8() {
    let line = "[00:01.00]我爱你".as_bytes();
    let love = line.len() - 5;
    let bytes = [&line[..love], &line[love + 1..]].concat();
    assert_eq!(decode(&bytes), "[00:01.00]我\u{fffd}你");
}

#[test]
fn utf8_capitals_and_ligatures_before_a_letter_stay_utf8_after_one_bad_byte() {
    for pieces in [["[00:01.00]SEÑORITA", ""], ["[00:01.00]mon cœur", ""]] {
        let bytes = [pieces[0].as_bytes(), pieces[1].as_bytes()].join(&0x92);
        assert_eq!(decode(&bytes), pieces.join("\u{fffd}"));
    }
}

#[test]
fn a_damaged_big5_file_is_still_read_as_big5() {
    let text = "[00:01.00]微風吹過山嶺與海灣\n[00:02.00]月光灑滿歸途的石階\n[00:03.00]街角買了半包糖";
    let bytes = BIG5.encode(text).0;
    let cut = &bytes[..bytes.len() - 1];
    assert_eq!(decode(cut), BIG5.decode_without_bom_handling(cut).0);
}

#[test]
fn western_files_that_look_like_utf8_in_places_stay_western() {
    for text in ["Wie geht’s?\nDas macht Spaß…", "She said “CAFÉ”"] {
        assert_eq!(decode(&WINDOWS_1252.encode(text).0), text, "{text}");
    }
}

#[test]
fn half_a_chinese_character_spoils_only_that_line() {
    let text = "[00:01.00]窗外的雨停了\n[00:02.00]夜色慢慢变深";
    let whole = GB18030.encode(text).0.into_owned();
    let first_line = whole.iter().position(|&byte| byte == b'\n').unwrap();
    let cut_end = whole[..whole.len() - 1].to_vec();
    let mut cut_middle = whole.clone();
    cut_middle.remove(first_line - 1);
    for bytes in [cut_end, cut_middle] {
        assert_eq!(decode(&bytes), GB18030.decode_without_bom_handling(&bytes).0);
    }
}

#[test]
fn one_western_byte_or_cut_lines_leave_utf8_lyrics_readable() {
    let mixed = [
        "I don’t know\nWe can’t go\nIt’s over, you’re gone\ncaf".as_bytes(),
        b"\xe9 tonight",
    ]
    .concat();
    assert_eq!(decode(&mixed), "I don’t know\nWe can’t go\nIt’s over, you’re gone\ncaf\u{fffd} tonight");
    let mut cut = Vec::new();
    for line in ["晚风吹过河岸", "灯火照亮小船"] {
        cut.extend_from_slice(&line.as_bytes()[..line.len() - 1]);
        cut.push(b'\n');
    }
    assert_eq!(decode(&cut), "晚风吹过河\u{fffd}\n灯火照亮小\u{fffd}\n");
}

#[test]
fn accents_at_the_end_of_a_word_stay_western() {
    for text in ["We sing está tonight", "O passo a passo está", "I love you, papá", "così è la vita, mamá"] {
        assert_eq!(decode(&WINDOWS_1252.encode(text).0), text, "{text}");
    }
}
