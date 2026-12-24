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
    assert_eq!(traditional_chars("風把劃過的雲吹散 點燈"), 6);
    assert_eq!(traditional_chars("风把划过的云吹散 点灯"), 0);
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
    for version in [
        "晴天 (Live)",
        "晴天（现场版）",
        "晴天 (伴奏)",
        "晴天 (Remix)",
        "晴天 (Remix feat. 某某)",
        "晴天 feat. 某某 Remix",
        "晴天 - Remastered",
        "晴天 [Radio Edit]",
        "晴天 (DJ Mix)",
        "晴天 (feat. 某某 純音樂)",
        "晴天 feat. 某某 童聲版",
        "晴天 (ft. 某某 降調版)",
        "晴天 (feat. 某某 現場版)",
    ] {
        assert_ne!(key(version), key("晴天"), "{version}");
    }
    assert_ne!(key("晴天 (Live)"), key("晴天 (伴奏)"));
    assert_eq!(key("晴天（Live）"), key("晴天 - Live"));
    assert_eq!(key("晴天 (feat. 某某)"), key("晴天"));
}

#[test]
fn a_featured_artist_is_dropped_without_the_notes_around_it() {
    let key = |title: &str| cache_key(title, "周杰伦", 269_000);
    for title in ["晴天 (钢琴版) (feat. 某某)", "晴天 feat. 某某 (钢琴版)", "晴天 (feat. 某某) (钢琴版)", "晴天 (钢琴版 feat. 某某)"]
    {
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
    for title in [
        "晴天 (钢琴版, feat. 某某)",
        "晴天 (feat. 某某, 钢琴版)",
        "晴天 （钢琴版，feat. 某某）",
        "晴天 (feat. 某某、钢琴版)",
        "晴天 (钢琴版、feat. 某某)",
        "晴天 (feat. 某某，钢琴版)",
    ] {
        assert_eq!(key(title), key("晴天 (钢琴版)"), "{title}");
    }
    assert_eq!(key("晴天 (Live, feat. A)"), key("晴天 (Live)"));
    assert_eq!(key("晴天 (feat. A, Live)"), key("晴天 (Live)"));
    assert_eq!(key("晴天 (feat. A, B)"), key("晴天"));
    assert_eq!(clean_title("晴天 (钢琴版; feat. A)"), "晴天 (钢琴版)");
}

#[test]
fn a_featured_artist_list_never_leaves_words_in_the_title() {
    for title in ["晴天 feat. 某某, Live", "晴天 feat. 某某, 钢琴版", "晴天 feat. 某某, DJ阿卓", "晴天 (feat. 某某, DJ阿卓)"]
    {
        assert_eq!(clean_title(title), "晴天", "{title}");
    }
    for title in ["Song feat. A, B & DJ Snake", "Song (feat. A, B & DJ Snake)"] {
        assert_eq!(clean_title(title), "song", "{title}");
    }
    for (title, kept) in [
        ("Song (feat. B, Little Mix) (Remix)", "song (remix)"),
        ("Song (feat. B, Little Mix) (Pt. 2)", "song (pt. 2)"),
        ("Song (Pt. 2) (feat. A, Live)", "song (pt. 2)"),
        ("(feat. A, Live) Song", "song"),
    ] {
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
    assert_eq!(
        track_rank(
            ("风过之后残花败柳(藏风禅意对唱版)", "放牛老马, 7paste, 阿佳央金", 146_500),
            ("风过之后残花败柳(慵懒朋克版)", "kaiii恩恩", 150_000),
            true
        ),
        None
    );
    assert!(track_rank(("松花", "悟莫", 212_000), ("松花", "浮萍草、东北宣传队", 212_000), true).is_some());
    assert!(!title_fallback_eligible("你"));
    assert!(!title_fallback_eligible("Go"));
    assert!(title_fallback_eligible("松花"));
    assert!(title_fallback_eligible("Adjust"));
    assert!(track_rank(("Adjust", "Artist A", 180_000), ("Adjust", "Artist B", 180_000), true).is_some());
}
