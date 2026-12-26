use std::collections::BTreeMap;

use super::*;

fn packed(text: &str, table: &Table) -> Vec<u8> {
    let pairs = (0x81..=0xfe).flat_map(|lead| (0x40..=0xfe).map(move |trail| (lead, trail)));
    let mut known: BTreeMap<char, [u8; 2]> = BTreeMap::new();
    for (lead, trail) in pairs {
        if let Some(letter) = table.letter(lead, trail) {
            known.entry(letter).or_insert([lead, trail]);
        }
    }
    let bytes = text.chars().flat_map(|letter| {
        let mut utf8 = [0; 4];
        if letter.is_ascii() {
            letter.encode_utf8(&mut utf8).as_bytes().to_vec()
        } else {
            known.get(&letter).unwrap_or_else(|| panic!("{letter}")).to_vec()
        }
    });
    bytes.collect()
}

fn as_gbk(text: &str) -> Vec<u8> {
    packed(text, gbk())
}

fn plain(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

fn packed_western(text: &str) -> Vec<u8> {
    let byte = |letter: char| (0..=255u8).find(|byte| western(&[*byte]) == letter.to_string()).unwrap_or_else(|| panic!("{letter}"));
    text.chars().map(byte).collect()
}

#[test]
fn marks_at_the_start_settle_the_encoding() {
    let text = "[00:01.00]清晨的微风吹过山坡";
    let little: Vec<u8> = [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let big: Vec<u8> = [0xfe, 0xff].into_iter().chain(text.encode_utf16().flat_map(u16::to_be_bytes)).collect();
    for bytes in [[b"\xef\xbb\xbf", text.as_bytes()].concat(), little, big, as_gbk(text)] {
        assert_eq!(decode(&bytes), text);
    }
    assert_eq!(decode(b"[00:01.00]caf\xe9 au lait"), "[00:01.00]caf\u{e9} au lait");
}

#[test]
fn the_tables_hold_the_known_places() {
    assert_eq!(gbk().decode(b"\xc4\xe3\xba\xc3\x81\x40 a").text, "你好丂 a");
    assert_eq!(big5().decode(b"\xa7\x41\xa6\x6e\xa1\x43").text, "你好。");
    let broken = gbk().decode(b"\xc4a\xff\xc4");
    assert!(broken.damaged);
    assert_eq!(broken.text, "腶\u{fffd}\u{fffd}");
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
        assert_eq!(decode(&packed(text, gbk())), text, "{text}");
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
        assert_eq!(decode(&packed(text, big5())), text, "{text}");
    }
}

#[test]
fn a_short_three_line_big5_file_is_not_shown_as_garbled_gbk() {
    let text = "[00:01.00]夢裡花開\n[00:05.00]離開臺灣的時候\n[00:09.00]還記得你說的話";
    let bytes = packed(text, big5());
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
        assert_eq!(decode(&packed_western(text)), text, "{text}");
    }
}

#[test]
fn unrecognized_legacy_encodings_fall_back_to_gb18030() {
    let cyrillic = b"[00:01.00]\xdd\xf2\xee \xf2\xe5\xf1\xf2 \xf1\xf2\xf0\xee\xea\xe8";
    assert_eq!(decode(cyrillic), gbk().decode(cyrillic).text);
}

#[test]
fn traditional_gbk_and_damaged_files_still_decode() {
    let read = |bytes: &[u8]| decode(bytes);
    let gbk = |text: &str| packed(text, gbk());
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
    damaged(&[
        "[00:01.00]我们都一样\n[00:01.00]We don",
        "t stop\n[00:02.00]你会明白\n[00:02.00]I can",
        "t go\n[00:03.00]再见吧\n[00:03.00]It",
        "s over, you",
        "re gone",
    ]);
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
    assert_eq!(decode(&packed(text, gbk())), text);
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
        gbk().decode(bytes).text
    } else if valid >= bad {
        String::from_utf8_lossy(bytes).into_owned()
    } else {
        western(bytes)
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
    let simplified =
        ["清晨的微风吹过山坡", "窗外的雨停了很久", "我们一起走过那条旧街道", "灯火照亮归来的小船", "夜色慢慢变深", "你说过的话我都记得"];
    let traditional =
        ["張學友唱過的那首老歌", "時間會證明愛與恨", "聽見遠處傳來的鐘聲", "開關關掉這盞燈", "讓風帶走所有遺憾", "陳舊的車站還亮著燈"];
    let english = [
        "I don’t know the way home",
        "We can’t go back again",
        "It’s over and you’re gone",
        "“Stay” she said… “stay”",
        "The café is closed tonight",
    ];
    let western = [
        "“¿Dónde está el niño del sueño?”",
        "O passo a passo está aqui",
        "I love you, papá",
        "Für schöne Träume auf der Straße",
        "C’est déjà l’été là-bas",
        "Con él, como ça, coração",
        "We sing está tonight",
        "She said “CAFÉ” and left",
    ];
    let simplified_more = [
        "风吹过麦田的声音很轻",
        "他站在雨里不肯回家",
        "那年夏天河水涨得很高",
        "别再问我为什么难过",
        "末班车开走以后站台空了",
        "我把旧信折成一只纸船",
    ];
    let traditional_more = [
        "我把舊信摺成一隻紙船",
        "末班車開走以後站台空了",
        "這條街的燈還沒有全部熄滅",
        "橋下的水慢慢帶走倒影",
        "鐘聲響過三次你還沒來",
        "雙手捧著剛剛買來的熱茶",
    ];
    let english_more = [
        "Don’t wake the harbour, I’m sailing",
        "You’re the last train—my only one",
        "‘Round here we don’t say goodbye…",
        "Señorita, ça va très bien",
        "Naïve melodies for you",
    ];
    let western_more = [
        "Não há nada que eu não faça",
        "¡Qué bonito es el corazón!",
        "Über den Dächern schläft die müde Stadt",
        "Voilà l’été, où es-tu passé ?",
        "Perché tu sei così",
        "Mañana será otro día, mamá",
        "“Déjà vu” — c’est ça",
        "Straße, Fuß, Spaß…",
    ];
    let brief = ["我爱你", "晚安", "再见了吧", "别走开", "想你了", "下雨天"];
    let mut worse = Vec::new();
    let japanese = [
        "静かに歩いた",
        "窓に雨が当たっている",
        "夜明けの町を一人で歩く",
        "君の声が聞こえるまで",
        "風の中で手を振った",
        "また会える日を待っている",
    ];
    let bilingual = [
        "静かに歩いた / 静静地走着",
        "君の声が聞こえる / 听见你的声音",
        "また会える / 还会再见",
        "涙を拭いて / 擦干眼泪",
        "星が降る夜に / 在流星的夜里",
        "今日はもう帰ろう / 今天先回去吧",
    ];
    let russian =
        ["Тихо падает снег", "Я иду домой", "Ночь темна и длинна", "Твой голос зовёт меня", "Мы снова будем вместе", "Ветер поёт за окном"];
    let mixed = ["(阿Sa) I love you", "Oh 我want it", "开party", "去party", "Baby 可可 tonight", "I love 會 baby"];
    for (name, encoding, lines) in [
        ("japanese", as_gbk as fn(&str) -> Vec<u8>, &japanese[..]),
        ("brief utf-8 chinese", plain, &brief[..]),
        ("brief gbk chinese", as_gbk, &brief[..]),
        ("japanese and chinese", as_gbk, &bilingual[..]),
        ("russian", as_gbk, &russian[..]),
        ("english with single chinese", as_gbk, &mixed[..]),
        ("simplified", as_gbk, &simplified[..]),
        ("traditional", as_gbk, &traditional[..]),
        ("utf-8 chinese", plain, &simplified[..]),
        ("utf-8 english", plain, &english[..]),
        ("western", packed_western, &western[..]),
        ("more simplified", as_gbk, &simplified_more[..]),
        ("more traditional", as_gbk, &traditional_more[..]),
        ("more utf-8 chinese", plain, &traditional_more[..]),
        ("more utf-8 english", plain, &english_more[..]),
        ("more western", packed_western, &western_more[..]),
    ] {
        let mut samples: Vec<String> =
            vec![lines.iter().enumerate().map(|(at, line)| format!("[00:{at:02}.00]{line}")).collect::<Vec<_>>().join("\n")];
        samples.extend(lines.windows(3).map(|three| three.join("\n")));
        samples.extend(lines.iter().map(|line| format!("[00:01.00]{line}")));
        for sample in samples {
            let original: Vec<char> = sample.chars().collect();
            for bytes in damaged_copies(&encoding(&sample)) {
                let now = kept(&decode(&bytes), &original);
                let before = kept(&previous_decode(&bytes), &original);
                if now < before {
                    worse.push(format!("{name}: {before} -> {now} {:?}", decode(&bytes)));
                }
            }
        }
    }
    assert!(
        worse.is_empty(),
        "{} worse\n{}",
        worse.len(),
        worse.iter().step_by(worse.len() / 12 + 1).cloned().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn gbk_japanese_and_russian_lyrics_are_not_read_as_big5() {
    for text in [
        "[00:01.00]静かに歩いた\n[00:02.00]窓に雨が当たっている",
        "[00:01.00]夜明けの町を一人で歩く\n[00:02.00]君の声が聞こえるまで",
        "[00:01.00]静かに歩いた\n[00:01.00]静静地走着\n[00:02.00]窓に雨が当たっている\n[00:02.00]为了不让眼泪掉下来",
        "[00:01.00]Тихо падает снег\n[00:02.00]Я иду домой",
    ] {
        assert_eq!(decode(&packed(text, gbk())), text, "{text}");
    }
}

#[test]
fn a_single_chinese_character_beside_english_is_not_read_as_western() {
    for text in
        ["[00:01.00](阿Sa) I love you", "[00:01.00]Oh 我want it", "[00:01.00]开party\n[00:02.00]去party", "[00:01.00]I love 會 baby"]
    {
        assert_eq!(decode(&packed(text, gbk())), text, "{text}");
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
    let bytes = packed(text, big5());
    let cut = &bytes[..bytes.len() - 1];
    assert_eq!(decode(cut), big5().decode(cut).text);
}

#[test]
fn western_files_that_look_like_utf8_in_places_stay_western() {
    for text in ["Wie geht’s?\nDas macht Spaß…", "She said “CAFÉ”"] {
        assert_eq!(decode(&packed_western(text)), text, "{text}");
    }
}

#[test]
fn half_a_chinese_character_spoils_only_that_line() {
    let text = "[00:01.00]窗外的雨停了\n[00:02.00]夜色慢慢变深";
    let whole = packed(text, gbk());
    let first_line = whole.iter().position(|&byte| byte == b'\n').unwrap();
    let cut_end = whole[..whole.len() - 1].to_vec();
    let mut cut_middle = whole.clone();
    cut_middle.remove(first_line - 1);
    for bytes in [cut_end, cut_middle] {
        assert_eq!(decode(&bytes), gbk().decode(&bytes).text);
    }
}

#[test]
fn one_western_byte_or_cut_lines_leave_utf8_lyrics_readable() {
    let mixed = ["I don’t know\nWe can’t go\nIt’s over, you’re gone\ncaf".as_bytes(), b"\xe9 tonight"].concat();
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
        assert_eq!(decode(&packed_western(text)), text, "{text}");
    }
}

#[test]
fn other_western_guesses_keep_the_letters_after_accented_bytes() {
    let files: [&[u8]; 3] = [
        b"[00:01.00]Ya\xf0murlu bir \xfeehirde \xfeark\xfd s\xf6yl\xfcyorum\n[00:02.00]G\xf6zlerin \xfd\xfe\xfdl \xfd\xfe\xfdl, i\xe7imde bir s\xfdz\xfd",
        b"[00:01.00]Za\xbf\xf3\xb3\xe6 g\xea\x9cl\xb9 ja\x9f\xf1\n[00:02.00]\x8cwie\xbfy \x9cnieg przykry\xb3 \xb3\xb9k\xea",
        b"[00:01.00]\xc1linkdama fechtuotojo \xf0paga\n[00:02.00]Sublyk\xe8iojusi pragr\xe6\xfe\xeb apval\xf8 arb\xfbz\xe0",
    ];
    for bytes in files {
        assert_eq!(decode(bytes), western(bytes));
    }
}
