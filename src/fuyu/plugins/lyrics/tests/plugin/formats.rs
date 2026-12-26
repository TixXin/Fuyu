use lyrics::format::{krc, lrc, qrc, qrc_cipher, ttml, yrc};
use lyrics::found::{Found, is_credit};
use lyrics::inflate::unzip;

use crate::samples::{KRC, krc_download, krc_file, qrc_hex, shown, stored};

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap()).collect()
}

fn lines(found: Option<Found>) -> Vec<String> {
    shown(&found.expect("lyrics").lines)
}

const OWL: &str = "78dacbc8cf57c840c53a0ac58999290a2519a90af9e5397ae8d2642a01007ca023c5";
const LAMPS: &str = "78daa5d35b0ac2301404d0ad64096dd2bc7035150a152a8a06c1ddbb83f361bf873b9957a670dcc638b670acf7e73b3c3edb2b8c7d0bd7f57b09b3c04560276d111ab3d0c4db85ef164a6e749b2899c44b155a2399a9898a0b6fbb53a6dd3ab15dbe9bc9dcddae27e7b5fa5d3267fa6d2c8131472ea3913953726409cddfc41f818e66de36d65b5c3ed348f43bbb232e83bb690ca332e6eadb74023da1ca8e9c46f9bf03f7e7eebd1b6fee0719876750";

#[test]
fn every_kind_of_block_is_unpacked() {
    let owl = "hoo hoo hoo hoo hoo, said the owl. ".repeat(3);
    assert_eq!(unzip(&bytes(OWL), 1000), Some(owl.clone().into_bytes()));
    let lamps: String = (0..60).map(|i| format!("{} little lamps over the bay; ", i * i % 97)).collect();
    assert_eq!(unzip(&bytes(LAMPS), 1791), Some(lamps.into_bytes()));
    let long: Vec<u8> = (0..200_000u32).map(|n| (n * 7 % 251) as u8).collect();
    assert_eq!(unzip(&stored(&long), 200_000), Some(long));
}

#[test]
fn too_much_or_broken_data_gives_nothing() {
    assert_eq!(unzip(&bytes(LAMPS), 1790), None);
    assert_eq!(unzip(&stored(b"abcd"), 3), None);
    for packed in [bytes(OWL), bytes(LAMPS), stored(b"plain enough")] {
        for length in 0..packed.len() {
            assert_eq!(unzip(&packed[..length], 10_000), None, "cut at {length}");
        }
        for at in 0..packed.len() * 8 {
            let mut broken = packed.clone();
            broken[at / 8] ^= 1 << (at % 8);
            if let Some(read) = unzip(&broken, 10_000) {
                assert_eq!(Some(read), unzip(&packed, 10_000), "bit {at}");
            }
        }
    }
    assert_eq!(unzip(&[0x78, 0x9c, 0x07, 0, 0, 0, 0], 10), None);
}

#[test]
fn lrc_has_words_offsets_and_lines_sung_twice() {
    let text = "[ar:阿禾]\n[00:12.5][01:02.50]再唱一遍\n[00:05.00]<00:05.00>慢<00:05.40>慢<00:06.00>走\nno time\n[00:20:30]colon\n[00:07.123]three\n[00:09.00]\n";
    assert_eq!(
        lines(lrc::read(text, "")),
        [
            "5000 慢慢走 <5000-5400 慢> <5400-6000 慢> <6000-6000 走>",
            "7123 three",
            "9000 ",
            "12500 再唱一遍",
            "20300 colon",
            "62500 再唱一遍"
        ]
    );
    assert_eq!(lrc::read("just words\n[ti:x]\n[00:01.00]\n", ""), None);
}

#[test]
fn a_positive_lrc_offset_shows_the_lines_sooner() {
    let read = |offset: &str| lines(lrc::read(&format!("[offset:{offset}]\n[00:01.00]<00:01.00>a<00:02.00>\n"), ""));
    assert_eq!(read("+400"), ["600-1600 a <600-1600 a>"]);
    assert_eq!(read("-400"), ["1400-2400 a <1400-2400 a>"]);
    assert_eq!(read("5000"), ["0-0 a <0-0 a>"]);
}

#[test]
fn a_translation_joins_by_time_or_from_the_same_file() {
    let text = "[00:01.00]the kettle sings\n[00:03.00]so does the cat\n[00:05.00]la\n";
    let expected = ["1000 the kettle sings | 水壶在唱", "3000 so does the cat", "5000 la"];
    assert_eq!(lines(lrc::read(text, "[00:01.02]水壶在唱\n[00:03.00]//\n[00:05.60]late\n")), expected);
    assert_eq!(lines(lrc::read(&format!("{text}[00:01.00]水壶在唱\n"), "")), expected);
}

#[test]
fn krc_downloads_open_with_their_translation() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let language = STANDARD.encode(r#"{"content":[{"language":0,"type":1,"lyricContent":[["哦 猫也醒了"],[""]]}],"version":1}"#);
    let krc = format!(
        "\u{feff}[ar:Paper Kites]\n[language:{language}]\n[17518,4956]<0,285,0>Oh <285,407,0>the <692,1542,0>cat\n[22474,1000]<0,1000,0>\n"
    );
    let text = krc::decrypt_base64(&krc_download(&krc)).unwrap();
    assert!(text.starts_with("[ar:"));
    let expected = ["17518-19752 Oh the cat <17518-17803 Oh > <17803-18210 the > <18210-19752 cat> | 哦 猫也醒了", "22474 "];
    assert_eq!(lines(krc::read(&text, "Tin")), expected);
    assert_eq!(krc::translations("[language:eyJjb250ZW50IjpbXSwidmVyc2lvbiI6MX0=]"), None);
    assert_eq!((krc::header(&text, "ar"), krc::header(&text, "ti")), (Some("Paper Kites"), None));
    for broken in ["bm90IGtyYw==", "%%%", ""] {
        assert_eq!(krc::decrypt_base64(broken), None);
    }
    let whole = krc_file(KRC);
    assert_eq!(krc::decrypt(&whole).as_deref(), Some(KRC));
    assert_eq!(krc::decrypt(&whole[..whole.len() - 5]), None);
}

#[test]
fn the_qq_cipher_opens_a_published_sample_and_our_own() {
    let hex = "32dabb4c5e9846fa6f3a98a26231e62faa2f92527b4b66399aceac954ccbb7bce2d996df595836a57589df8de3f46727";
    assert_eq!(qrc_cipher::decrypt(hex).as_deref(), Some("[00:01.23]第一行\n[00:05.50]第二行"));
    let own = "[1000,1200]灯塔(1000,600)数着(1600,600)";
    assert_eq!(qrc_cipher::decrypt(&qrc_hex(own)).as_deref(), Some(own));
    let odd = "é".repeat(16);
    for broken in ["", "00", "zzzzzzzzzzzzzzzz", "0000000000000000", &hex[..32], &odd] {
        assert_eq!(qrc_cipher::decrypt(broken), None);
    }
}

#[test]
fn the_qq_cipher_takes_at_most_64_kb() {
    let fits = "a".repeat(qrc_cipher::MAX_BYTES - 32);
    assert_eq!(qrc_cipher::decrypt(&qrc_hex(&fits)), Some(fits));
    assert_eq!(qrc_cipher::decrypt(&qrc_hex(&"a".repeat(qrc_cipher::MAX_BYTES))), None);
}

#[test]
fn qrc_lines_keep_brackets_that_are_sung() {
    let xml = "<?xml version=\"1.0\"?><QrcInfos><LyricInfo><Lyric_1 LyricType=\"1\" LyricContent=\"[ti:Song]\n[1000,1500]你(1000,400)好 &amp; (1400,300)say (hi)(1700,800)\n[3000,500]\n\"/></LyricInfo></QrcInfos>";
    assert_eq!(shown(&qrc::lines(xml)), ["1000-2500 你好 & say (hi) <1000-1400 你> <1400-1700 好 & > <1700-2500 say (hi)>", "3000 "]);
    assert_eq!(shown(&qrc::lines("[500,100]a(500,100)")), ["500-600 a <500-600 a>"]);
}

#[test]
fn yrc_lines_keep_brackets_that_are_sung() {
    let yrc = "{\"t\":0,\"c\":[{\"tx\":\"作词: \"}]}\n[17518,1500](17518,300,0)Oh (17818,400,0)(hey) (18218,800,0)you\n[20000,500]\n[30000,500]plain\n[0,20](x,1,0)a\n";
    assert_eq!(
        shown(&yrc::lines(yrc)),
        ["17518-19018 Oh (hey) you <17518-17818 Oh > <17818-18218 (hey) > <18218-19018 you>", "20000 ", "30000 plain"]
    );
}

const AMLL: &str = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata"><head><metadata><ttm:agent type="person" xml:id="v1"/></metadata></head><body><div>
<p begin="00:00.686" end="00:02.000"><span begin="00:00.686" end="00:01.020">Folding</span> <span begin="00:01.193" end="00:02.000">maps</span><span ttm:role="x-bg"><span begin="00:01.500" end="00:02.000">(ooh)</span></span><span ttm:role="x-translation" xml:lang="zh-CN">折起地图</span><span ttm:role="x-roman">roman</span></p>
<p begin="00:12.000" end="00:13.000">Line timed only</p></div></body></tt>"#;

#[test]
fn ttml_lines_leave_out_the_choir_and_the_roman_letters() {
    let found = lines(ttml::read(AMLL));
    assert!(found[0].starts_with("686-2000 Folding maps <686-1020 Folding"), "{found:?}");
    assert!(found[0].ends_with("| 折起地图") && !found[0].contains("ooh") && !found[0].contains("roman"), "{found:?}");
    assert_eq!(found[1..], ["2000 ", "12000-13000 Line timed only", "13000 "]);
}

#[test]
fn ttml_from_apple_has_its_translation_in_the_head() {
    let apple = r#"<?xml version="1.0" encoding="UTF-8"?>
<tt xmlns="http://www.w3.org/ns/ttml" xmlns:itunes="http://music.apple.com/lyric-ttml-internal" itunes:timing="Word">
  <head><metadata><iTunesMetadata><translations>
    <translation type="replacement" xml:lang="zh-Hans"><text for="L1">你好 &amp; 世界</text></translation>
    <translation type="replacement" xml:lang="ja"><text for="L1">こんにちは</text></translation>
  </translations><transliterations><transliteration><text for="L1">ignored</text></transliteration></transliterations></iTunesMetadata></metadata></head>
  <body><div>
    <p begin="1:02.5" end="1:04" itunes:key="L1">
      <span begin="62.5s" end="63.0s">Hello</span>
      <span begin="63.0" end="1:04.000">world</span>
    </p>
    <p>untimed</p>
  </div></body>
</tt>"#;
    assert_eq!(lines(ttml::read(apple)), ["62500-64000 Helloworld <62500-63000 Hello> <63000-64000 world> | 你好 & 世界", "64000 "]);
}

#[test]
fn ttml_times_and_broken_files() {
    let times = [("00:01.020", 1020), ("1:02:03.5", 3_723_500), ("83.4s", 83_400), ("250ms", 250)];
    assert!(times.iter().all(|(text, ms)| ttml::time_ms(text) == Some(*ms)));
    assert!(["1:2:3:4", "abc", "", "-1", "nan", "inf"].iter().all(|text| ttml::time_ms(text).is_none()));
    assert_eq!(ttml::read("<tt><body><div><p begin=\"00:01.000\"></p><p>no time</p></div></body></tt>"), None);
    assert_eq!(ttml::read("not xml at all"), None);
    assert!(ttml::read("<tt><body><div><p begin=\"00:01.000\">a long enough line<span").is_some());
}

#[test]
fn credits_and_the_heading_line_are_dropped() {
    for credit in
        ["作词：阿禾", "作曲 : 阿禾", "阿禾 - 渡口", "Composer: Paul", "渡口 (Remaster) - 阿禾", "录音助理：小林", "词版权管理方：某某传媒"]
    {
        assert!(is_credit(credit, "渡口"), "{credit}");
    }
    for sung in ["Harbour - a word for everything I left", "把灯点亮 等一条船", "时间：慢慢走", "我在录音棚里听了一整夜的雨：你听"]
    {
        assert!(!is_credit(sung, "渡口"), "{sung}");
    }
    let krc = "[0,1000]<0,1000,0>作词：阿禾\n[3000,1000]<0,1000,0>把灯点亮\n";
    assert_eq!(lines(krc::read(krc, "渡口")), ["3000-4000 把灯点亮 <3000-4000 把灯点亮>"]);
    assert_eq!(krc::read("[0,1000]<0,1000,0>作词：阿禾\n", "渡口"), None);
}
