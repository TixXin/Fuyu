use file_search::model::{
    ID_MOST, es_args, es_terms, ending, hits_of, ignored, is_full, item_id, mdfind_args, normalize_path, normalize_query, score, shorten, spans,
    Hit,
};

#[test]
fn a_typed_path_is_trimmed_unquoted_and_uses_forward_slashes() {
    assert_eq!(normalize_path("  \"D:\\Tools\\Everything\\\"\r\n"), "D:/Tools/Everything");
    assert_eq!(normalize_path("D:\\tools\\\tes.exe"), "D:/tools/es.exe");
    assert_eq!(normalize_path(&"a".repeat(4_000)).len(), 1_024);
    assert!(is_full("C:/x") && is_full("/Users/t"));
    assert!(!is_full("es.exe") && !is_full("") && !is_full("tools/es.exe"));
}

#[test]
fn typed_text_cannot_become_an_es_switch() {
    let terms = es_terms("-one two/three /four \"-five\" a\"b - // plain");
    assert_eq!(terms, ["one", "two/three", "four", "five", "ab", "plain"]);
    assert_eq!(es_args(vec!["x".into()], 50), ["-n", "51", "-cp", "65001", "x"]);
    assert!(es_terms(" - / \"\" ").is_empty());
}

#[test]
fn mdfind_gets_the_whole_input_after_the_name_switch() {
    assert_eq!(mdfind_args("-onlyin x", &[]), ["-name", "-onlyin x"]);
    assert_eq!(mdfind_args("a b", &["/Users/t".into()]), ["-onlyin", "/Users/t", "-name", "a b"]);
}

#[test]
fn printed_lines_become_hits_in_their_order() {
    let printed = "\u{feff}C:\\b\\two.txt\r\n\r\nC:\\a\\one.txt\r\nC:\\b\\two.txt\r\n";
    let (hits, more) = hits_of(printed, false, true, 50);
    assert_eq!(hits, [Hit::new("C:/b/two.txt"), Hit::new("C:/a/one.txt")]);
    assert!(!more);
    assert_eq!((hits[0].name(), hits[0].folder()), ("two.txt", "C:/b"));
}

#[test]
fn lines_over_the_limit_or_cut_off_are_reported_as_more() {
    let (hits, more) = hits_of("/a/1\n/a/2\n/a/3\n", false, false, 2);
    assert_eq!((hits.len(), more), (2, true));
    let (hits, more) = hits_of("/a/1\n/a/2\n/a/ha", true, false, 50);
    assert_eq!(hits, [Hit::new("/a/1"), Hit::new("/a/2")]);
    assert!(more);
    assert_eq!(Hit::new("/Users").folder(), "/");
}

#[test]
fn a_backslash_stays_part_of_a_mac_name() {
    let (hits, _) = hits_of("/a/odd\\name\n", false, false, 5);
    assert_eq!(hits[0].name(), "odd\\name");
}

#[test]
fn a_query_is_one_line_of_at_most_200_characters() {
    assert_eq!(normalize_query(" a\r\nb\tc "), "a  b c");
    assert_eq!(normalize_query(&"好".repeat(500)).chars().count(), 200);
}

#[test]
fn recent_files_leave_out_hidden_and_lock_files() {
    for name in [".git", "desktop.ini", "Desktop.ini", ".DS_Store", ".localized", "Thumbs.db", "thumbs.extra.db", "~$report.docx"] {
        assert!(ignored(name), "{name}");
    }
    assert!(!ignored("report.docx") && !ignored("thumbsup.db"));
}

#[test]
fn endings_name_the_icon() {
    assert_eq!(ending("a.PDF").as_deref(), Some("pdf"));
    assert_eq!(ending("a.tar.gz").as_deref(), Some("gz"));
    for name in [".gitignore", "Makefile", "v1.", "notes.这是一个很长的不是扩展名的结尾部分而且超过上限了", "a.b c"] {
        assert_eq!(ending(name), None, "{name}");
    }
}

#[test]
fn names_score_exact_then_prefix_then_the_rest() {
    assert_eq!(score("Report", "report.pdf"), 0.85);
    assert_eq!(score("report.pdf", "Report.PDF"), 0.85);
    assert_eq!(score("rep", "report.pdf"), 0.7);
    assert_eq!(score("port", "report.pdf"), 0.5);
}

#[test]
fn the_match_is_marked_in_the_name() {
    let marked: Vec<(String, bool)> = spans("年度Report终稿", "report").into_iter().map(|span| (span.text, span.mark)).collect();
    assert_eq!(marked, [("年度".into(), false), ("Report".into(), true), ("终稿".into(), false)]);
    assert_eq!(spans("abc", "zzz").len(), 1);
    assert_eq!(spans("abc", "").len(), 1);
}

#[test]
fn the_home_folder_reads_as_a_tilde() {
    assert_eq!(shorten("C:/Users/t/Desktop", "C:/Users/t"), "~/Desktop");
    assert_eq!(shorten("C:/Users/t", "C:/Users/t"), "~");
    assert_eq!(shorten("C:/Users/tom", "C:/Users/t"), "C:/Users/tom");
    assert_eq!(shorten("C:/a", ""), "C:/a");
}

#[test]
fn a_long_path_gets_a_short_stable_id() {
    let short = "C:/a/b.txt";
    assert_eq!(item_id(short), short);
    let long = format!("C:/{}/b.txt", "x".repeat(400));
    let id = item_id(&long);
    assert!(id.starts_with("long:") && id.len() <= ID_MOST);
    assert_eq!(id, item_id(&long));
    assert_ne!(id, item_id(&format!("{long}2")));
}
