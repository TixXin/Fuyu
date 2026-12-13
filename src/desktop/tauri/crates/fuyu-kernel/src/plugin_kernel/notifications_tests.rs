use super::{action_of_arguments, check_toast, tag_of, toast_xml, valid_id, NotificationButton, ShowRates, ShownTags, Toast, RATE_LIMIT_MAX, TAG_PREFIX};

fn button(id: &str, title: &str) -> NotificationButton {
    NotificationButton { id: id.to_owned(), title: title.to_owned() }
}

#[test]
fn tags_are_stable_per_plugin_and_id_and_never_collide_across_plugins() {
    let tag = tag_of("@ann/build", "done");
    assert_eq!(tag, tag_of("@ann/build", "done"));
    assert!(tag.starts_with(TAG_PREFIX));
    assert_eq!(tag.len(), TAG_PREFIX.len() + 16);
    assert_ne!(tag, tag_of("@bob/build", "done"));
    assert_ne!(tag_of("@ann/a", "bc"), tag_of("@ann/ab", "c"));
}

#[test]
fn checks_ids_titles_bodies_and_at_most_three_unique_buttons() {
    assert!(valid_id("n-1.x_y:z"));
    for bad in ["", "-lead", "has space", "slash/no", &"a".repeat(65)] {
        assert!(!valid_id(bad), "{bad}");
    }
    let three = [button("a", "A"), button("b", "B"), button("c", "C")];
    assert!(check_toast("done", "Build", "", &three).is_ok());
    assert!(check_toast("done", " ", "", &[]).is_err());
    assert!(check_toast("done", &"t".repeat(201), "", &[]).is_err());
    assert!(check_toast("done", "Build", &"b".repeat(1001), &[]).is_err());
    assert!(check_toast("done", "Build", "", &[button("a", "A"), button("b", "B"), button("c", "C"), button("d", "D")]).is_err());
    assert!(check_toast("done", "Build", "", &[button("a", "A"), button("a", "B")]).is_err());
    assert!(check_toast("done", "Build", "", &[button("a", &"x".repeat(41))]).is_err());
    assert!(check_toast("bad id", "Build", "", &[]).is_err());
}

#[test]
fn the_windows_toast_escapes_text_and_carries_each_button_id() {
    let toast = Toast { tag: tag_of("@ann/x", "1"), title: "A <b> & \"c\"".into(), body: String::new(), actions: vec![button("open", "Open & go")], silent: true };
    let xml = toast_xml(&toast);
    assert!(xml.contains("<text>A &lt;b&gt; &amp; &quot;c&quot;</text></binding>"), "{xml}");
    assert!(xml.contains("<action content=\"Open &amp; go\" arguments=\"action:open\" activationType=\"foreground\"/>"), "{xml}");
    assert!(xml.contains("<audio silent=\"true\"/>"));
    let plain = toast_xml(&Toast { actions: Vec::new(), silent: false, body: "hi".into(), ..toast });
    assert!(!plain.contains("<actions>") && !plain.contains("<audio") && plain.contains("<text>hi</text>"));
    assert_eq!(action_of_arguments("action:open"), Some("open".into()));
    assert_eq!(action_of_arguments(""), None);
    assert_eq!(action_of_arguments("action:bad id"), None);
}

#[test]
fn a_click_finds_the_plugin_and_id_of_a_shown_notification_and_forgets_closed_ones() {
    let mut shown = ShownTags::default();
    shown.remember("t1", "@ann/x", "1");
    shown.remember("t2", "@bob/y", "2");
    shown.remember("t1", "@ann/x", "1");
    assert_eq!(shown.lookup("t1"), Some(("@ann/x".into(), "1".into())));
    shown.forget("t1");
    assert_eq!(shown.lookup("t1"), None);
    assert_eq!(shown.lookup("t2"), Some(("@bob/y".into(), "2".into())));
    for index in 0..300 {
        shown.remember(&format!("k{index}"), "@ann/x", "z");
    }
    assert_eq!(shown.lookup("t2"), None);
    assert!(shown.lookup("k299").is_some());
}

#[test]
fn each_plugin_may_show_a_limited_number_per_minute() {
    let mut rates = ShowRates::default();
    for _ in 0..RATE_LIMIT_MAX {
        assert!(rates.allow("@ann/x", 1_000));
    }
    assert!(!rates.allow("@ann/x", 1_000));
    assert!(rates.allow("@bob/y", 1_000));
    assert!(rates.allow("@ann/x", 62_000));
}
