use fuyu_system_data::fs::KnownDirs;
use lyrics::disk::slashed;
use lyrics::kugou_cache::{folder_in_ini, folders, name_in_file, words_in_file};
use lyrics::local::stem_score;
use lyrics::simple::Names;

use crate::desk::{Desk, playing, song};
use crate::samples::{KRC, LINES, krc_file, shown};

#[test]
fn a_file_name_counts_by_title_or_by_both() {
    for stem in ["阿禾 - 渡口", "渡口 - 阿禾", "渡口 (Remaster) - 阿禾", "阿禾、小林 - 渡口"] {
        assert_eq!(stem_score(stem, "渡口", "阿禾"), 2, "{stem}");
    }
    assert_eq!(stem_score("渡口", "渡口", "阿禾"), 1);
    assert_eq!(stem_score("阿禾 - 渡口", "渡口", ""), 0);
    for stem in ["小林 - 渡口", "阿禾 - 别的歌", "渡口 (Remix) - 阿禾", "", "阿禾"] {
        assert_eq!(stem_score(stem, "渡口", "阿禾"), 0, "{stem}");
    }
    assert_eq!(stem_score("阿禾 - 渡口", "", "阿禾"), 0);
}

fn read(files: &[(&str, Vec<u8>)]) -> Option<String> {
    let settings = [("lyricsFolder", r"D:\Lyrics\".into()), ("lyricsOnline", false.into())];
    let ready = |fs: &fuyu_system_data::fs::FakeFs| {
        for (name, bytes) in files {
            fs.put(&format!("D:/Lyrics/{name}"), bytes.clone());
        }
    };
    let mut desk = Desk::with(&settings, |fs, _, _| ready(fs), |fake| fake);
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    desk.rested();
    assert!(desk.web.asked().is_empty());
    desk.line().filter(|line| line != "渡口 - 阿禾")
}

fn text(line: &str) -> Vec<u8> {
    format!("[00:10.00]{line}\n").into_bytes()
}

#[test]
fn the_best_named_file_is_read() {
    assert_eq!(read(&[("渡口.lrc", text("title")), ("阿禾 - 渡口.LRC", text("both"))]).as_deref(), Some("both"));
    assert_eq!(read(&[("渡口.lrc", text("title")), ("notes.txt", text("no"))]).as_deref(), Some("title"));
    assert_eq!(read(&[("渡口.lrc", text("one")), ("渡口 (Live).lrc", text("two"))]), None, "two songs of that name");
    assert_eq!(read(&[("sub/渡口.lrc", text("deep"))]), None);
    assert_eq!(read(&[]), None);
}

#[test]
fn ttml_comes_before_lrc_and_a_broken_or_big_file_is_passed_over() {
    let ttml = br#"<tt><body><div><p begin="00:10.000" end="00:12.000">from ttml</p></div></body></tt>"#.to_vec();
    assert_eq!(read(&[("渡口.lrc", text("lrc")), ("渡口.ttml", ttml)]).as_deref(), Some("from ttml"));
    assert_eq!(read(&[("渡口.lrc", text("lrc")), ("渡口.ttml", b"broken".to_vec())]).as_deref(), Some("lrc"));
    let mut big = text("big");
    big.resize(512 * 1024 + 1, b' ');
    assert_eq!(read(&[("渡口.lrc", big.clone())]), None);
    big.pop();
    assert_eq!(read(&[("渡口.lrc", big)]).as_deref(), Some("big"));
}

#[test]
fn old_encodings_are_read() {
    let gbk = b"[00:10.00]\xb5\xc6\xcb\xfe\xca\xfd\xd7\xc5\xd2\xb9\xc0\xef\xb5\xc4\xb4\xac\n".to_vec();
    assert_eq!(read(&[("渡口.lrc", gbk)]).as_deref(), Some("灯塔数着夜里的船"));
}

#[test]
fn folder_paths_are_written_one_way() {
    assert_eq!(slashed(r"D:\Music\Lyrics\"), "D:/Music/Lyrics");
    assert_eq!(slashed(r" E:\ "), "E:/");
    assert_eq!(slashed("/"), "/");
    assert_eq!(slashed("/home/me/lyrics"), "/home/me/lyrics");
}

#[test]
fn the_kugou_folder_is_read_from_its_ini_in_any_encoding() {
    let ini = "[Lyric]\r\nShow=1\r\nLyricPath=D:\\KuGou\\Lyric\\\r\n";
    let expected = Some("D:/KuGou/Lyric".to_owned());
    let bare: Vec<u8> = ini.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let marked = [&[0xff, 0xfe], &bare[..]].concat();
    for bytes in [ini.as_bytes(), &bare, &marked] {
        assert_eq!(folder_in_ini(bytes), expected);
    }
    assert_eq!(folder_in_ini(b"[Lyric]\nLyricPath=\n"), None);
    let known = KnownDirs { home: Some("C:/Users/me".into()), ..KnownDirs::default() };
    assert_eq!(folders(&known, Some(ini.as_bytes())), ["D:/KuGou/Lyric", "C:/KuGou/Lyric"]);
    assert_eq!(folders(&known, Some(b"LyricPath=c:\\kugou\\lyric")), ["c:/kugou/lyric"]);
    assert!(folders(&KnownDirs::default(), None).is_empty());
}

#[test]
fn kugou_file_names_carry_the_artist_and_title() {
    let hash = "0123456789abcdef0123456789ABCDEF";
    assert_eq!(name_in_file(&format!("阿禾 - 渡口-{hash}-12345678-00000000")), Some(("渡口", "阿禾")));
    assert_eq!(name_in_file(&format!("A - Back-Home-{hash}-1f")), Some(("Back-Home", "A")));
    assert_eq!(name_in_file("阿禾 - 渡口-1234-5678"), None);
    assert_eq!(name_in_file(&format!("渡口-{hash}")), None);
}

#[test]
fn the_kugou_file_must_be_of_the_playing_song() {
    let names = Names::default();
    let found = words_in_file(KRC, ("渡口", "阿禾", 200_500), &names).unwrap();
    assert_eq!(shown(&found.lines)[0], "10000-13000 灯塔数着夜里的船 <10000-11500 灯塔数着> <11500-13000 夜里的船>");
    assert_eq!(words_in_file(KRC, ("渡口", "阿禾", 120_000), &names), None);
    assert_eq!(words_in_file(KRC, ("渡口", "小林", 0), &names), None);
    assert!(words_in_file("[1000,1200]<0,600,0>灯塔\n", ("渡口", "阿禾", 0), &names).is_some());
}

fn kugou(system: &str, settings: crate::desk::Settings<'_>) -> Desk {
    let name = "阿禾 - 渡口-0123456789abcdef0123456789abcdef-1-2.krc";
    let ready = |fs: &fuyu_system_data::fs::FakeFs| {
        fs.set_known(KnownDirs {
            home: Some("C:/Users/me".into()),
            config: Some("C:/Users/me/AppData/Roaming".into()),
            ..KnownDirs::default()
        });
        fs.put("C:/Users/me/AppData/Roaming/KuGou8/KuGou.ini", "LyricPath=D:\\KG\\");
        fs.put(&format!("D:/KG/{name}"), krc_file(KRC));
    };
    let mut desk = Desk::with(settings, |fs, _, _| ready(fs), |fake| fake.system(system));
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    desk
}

#[test]
fn the_kugou_cache_is_read_before_going_online_and_only_on_windows() {
    let desk = kugou("windows", &[]);
    assert_eq!(desk.line().as_deref(), Some("灯塔数着夜里的船"));
    assert!(desk.web.asked().is_empty());
    assert!(!kugou("macos", &[]).web.asked().is_empty());
    assert!(!kugou("windows", &[("lyricsChinese", "off".into())]).web.asked().is_empty());
    assert!(kugou("windows", &[("lyricsOnline", false.into())]).line().is_none_or(|line| line == "渡口 - 阿禾"));
}

#[test]
fn the_folder_comes_before_the_kugou_cache() {
    let settings = [("lyricsFolder", "D:/Lyrics".into())];
    let mut desk = kugou("windows", &settings);
    desk.fs.put("D:/Lyrics/渡口.lrc", LINES.replace("灯塔", "我的灯塔"));
    desk.act(&lyrics::Act::Again, None);
    assert_eq!(desk.line().as_deref(), Some("我的灯塔数着夜里的船"));
}
