use super::*;

#[test]
fn an_unrecorded_write_is_marked_for_both_systems_and_not_kept() {
    for (dialect, mark) in [
        (Dialect::Windows, "CanUploadToCloudClipboard"),
        (Dialect::Mac, marks::CONCEALED),
    ] {
        let rig = rig_of(dialect);
        let seen = Seen::of(&rig.clipboard, PLUGIN, None);
        let request = Write::new(Content::text(SECRET)).with_unrecorded(true);
        rig.clipboard.write("vault", request).expect("written");
        let change = seen.take(&rig.clipboard).remove(0);
        assert_says_only_that_it_is_private(&change, mark);
        assert!(rig.fake.items()[0].iter().any(|one| one.0 == mark));
        assert_eq!(kept_files(&rig.dir), 0);
        let asked = Read::new().with_include_private(true);
        let current = rig.clipboard.read("vault", &asked).expect("read");
        assert_eq!(
            (current.private, current.written_by.as_deref()),
            (true, Some("vault"))
        );
        assert_eq!(current.content.text, Some(Data::Inline(SECRET.into())));
    }
}

#[test]
fn a_mac_write_puts_every_file_in_its_own_item() {
    let rig = rig_of(Dialect::Mac);
    let file = |name: &str| {
        let path = rig.dir.join(name);
        fs::write(&path, b"x").expect("file");
        app_system_base::path::to_slash(&path)
    };
    let files = vec![file("a b.txt"), file("c.txt")];
    let content = Content::new()
        .with_text(Some(Data::Inline("two files".into())))
        .with_html(Some(Data::Inline("<b>two</b>".into())))
        .with_image(Some(Data::Inline(STANDARD.encode(picture::sample_png(1, 1)))))
        .with_files(files.clone());
    rig.clipboard
        .write(
            "p",
            Write::new(content).with_unrecorded(false),
        )
        .expect("written");
    let items = rig.fake.items();
    let kinds: Vec<&str> = items[0].iter().map(|one| one.0.as_str()).collect();
    assert_eq!(kinds, [MAC_TEXT, MAC_HTML, MAC_PNG, MAC_FILE]);
    assert_eq!(items.len(), 2);
    if cfg!(not(windows)) {
        assert_eq!(
            rig.clipboard
                .read("p", &Read::default())
                .expect("read")
                .content
                .files,
            files
        );
    }
}

#[test]
fn a_write_that_cannot_be_done_says_why_and_changes_nothing() {
    let rig = rig();
    rig.fake.copy_text("untouched");
    let before = rig.fake.items();
    let write = |content: Content| {
        rig.clipboard.write(
            "p",
            Write::new(content).with_unrecorded(false),
        )
    };
    assert_eq!(code(write(Content::default())), Code::Invalid);
    let html = Content::new().with_html(Some(Data::Inline("<b/>".into())));
    assert_eq!(code(write(html)), Code::Invalid);
    let image = |data| Content::new().with_image(Some(data));
    assert_eq!(
        code(write(image(Data::Inline("***".into())))),
        Code::Invalid
    );
    assert_eq!(
        code(write(image(Data::Inline(STANDARD.encode("not a png"))))),
        Code::Invalid
    );
    assert_eq!(code(write(image(Data::Blob(99)))), Code::NotFound);
    assert_eq!(
        code(write(image(Data::Path("relative.png".into())))),
        Code::Invalid
    );
    let gone = app_system_base::path::to_slash(&rig.dir.join("gone.png"));
    assert_eq!(code(write(image(Data::Path(gone.clone())))), Code::NotFound);
    let files = Content::new().with_files(vec![gone]);
    assert_eq!(code(write(files)), Code::NotFound);
    let relative = Content::new().with_files(vec!["a.txt".into()]);
    assert_eq!(code(write(relative)), Code::Invalid);
    let not_text = rig.blobs.put("p", vec![0xff, 0xfe]).expect("blob");
    let text = Content::new().with_text(Some(Data::Blob(not_text)));
    assert_eq!(code(write(text)), Code::Invalid);
    let theirs = rig.blobs.put("other", b"x".to_vec()).expect("blob");
    let stolen = Content::new().with_text(Some(Data::Blob(theirs)));
    assert_eq!(code(write(stolen)), Code::NotFound);
    assert_eq!(rig.fake.items(), before);
    lock(&rig.fake.state).busy = true;
    assert_eq!(code(write(Content::text("x"))), Code::Busy);
    lock(&rig.fake.state).busy = false;
    lock(&rig.fake.state).refused_writes = 1;
    assert_eq!(code(write(Content::text("x"))), Code::Failed);
}

#[test]
fn text_and_pictures_can_come_from_blobs_and_files_and_reading_a_file_is_traced() {
    let rig = rig();
    let path = rig.dir.join("note.txt");
    fs::write(&path, "from a file").expect("file");
    let path = app_system_base::path::to_slash(&path);
    let blob = rig.blobs.put("p", picture::sample_png(2, 1)).expect("blob");
    let content = Content::new().with_text(Some(Data::Path(path.clone()))).with_image(Some(Data::Blob(blob)));
    rig.clipboard
        .write(
            "p",
            Write::new(content).with_unrecorded(false),
        )
        .expect("written");
    let current = rig.clipboard.read("p", &Read::default()).expect("read");
    assert_eq!(
        current.content.text,
        Some(Data::Inline("from a file".into()))
    );
    assert!(matches!(current.content.image, Some(Data::Blob(_))));
    let traced = lock(&rig.traced);
    let detail = format!("read {path}");
    assert_eq!(
        (traced[0].what, &traced[0].detail),
        (What::OutsideFile, &detail)
    );
}

#[test]
fn reading_gives_only_what_is_asked_for_and_reports_a_busy_clipboard() {
    let rig = rig();
    rig.fake.copy(&[
        (WIN_TEXT, &payload::wide_text("words")),
        (WIN_HTML, &payload::cf_html("<p>words</p>")),
    ]);
    let only = Read::new().with_kinds(vec![Kind::Html]);
    let current = rig.clipboard.read(PLUGIN, &only).expect("read");
    assert_eq!(current.kinds, [Kind::Text, Kind::Html]);
    assert_eq!(current.content.text, None);
    assert_eq!(
        current.content.html,
        Some(Data::Inline("<p>words</p>".into()))
    );
    let formats = rig.clipboard.formats().expect("formats");
    assert_eq!(formats.names, [WIN_TEXT, WIN_HTML]);
    assert!(!formats.private);
    assert_eq!(
        rig.clipboard
            .owner()
            .expect("owner")
            .program
            .expect("program")
            .name,
        "editor.exe"
    );
    lock(&rig.fake.state).busy = true;
    assert_eq!(code(rig.clipboard.read(PLUGIN, &only)), Code::Busy);
    assert_eq!(code(rig.clipboard.formats()), Code::Busy);
    assert_eq!(code(rig.clipboard.owner()), Code::Busy);
}

#[test]
fn a_clipboard_that_changes_under_the_reader_is_read_again() {
    let rig = rig();
    rig.fake.copy_text("settles");
    lock(&rig.fake.state).shifting = 2;
    let current = rig.clipboard.read(PLUGIN, &Read::default()).expect("read");
    assert_eq!(current.content.text, Some(Data::Inline("settles".into())));
    lock(&rig.fake.state).shifting = usize::MAX;
    assert_eq!(
        code(rig.clipboard.read(PLUGIN, &Read::default())),
        Code::Busy
    );
}

fn original() -> Vec<(String, Vec<u8>)> {
    vec![
        (WIN_TEXT.to_owned(), payload::wide_text("mine")),
        ("Rich Text Format".to_owned(), b"{rtf}".to_vec()),
    ]
}

#[test]
fn a_borrowed_clipboard_comes_back_and_nothing_in_between_is_announced() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.put(vec![original()]);
    assert_eq!(seen.texts(&rig.clipboard), ["mine"]);
    let loan = rig.clipboard.borrow("paste").expect("borrowed");
    assert_eq!(code(rig.clipboard.borrow("second")), Code::Busy);
    assert_eq!(
        code(rig.clipboard.write(
            "other",
            Write::new(Content::text("x")).with_unrecorded(false)
        )),
        Code::Busy
    );
    loan.write(Write::new(Content::text("temporary")).with_unrecorded(false))
    .expect("written");
    rig.fake.copy_text("the target answers");
    assert!(seen.take(&rig.clipboard).is_empty());
    loan.give_back().expect("given back");
    assert_eq!(rig.fake.items(), vec![original()]);
    assert!(seen.take(&rig.clipboard).is_empty());
    rig.fake.copy_text("after");
    assert_eq!(seen.texts(&rig.clipboard), ["after"]);
}

#[test]
fn a_change_made_just_before_borrowing_is_still_announced() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    {
        let mut state = lock(&rig.fake.state);
        state.items = vec![original()];
        state.version += 1;
    }
    let loan = rig.clipboard.borrow("paste").expect("borrowed");
    drop(loan);
    assert_eq!(seen.texts(&rig.clipboard), ["mine"]);
}

#[test]
fn a_loan_can_be_kept_when_someone_else_has_copied_meanwhile() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.put(vec![original()]);
    seen.take(&rig.clipboard);
    let loan = rig.clipboard.borrow("selection").expect("borrowed");
    loan.write(Write::new(Content::text("temporary")).with_unrecorded(false))
    .expect("written");
    let mine = loan.version();
    rig.fake.copy_text("the user copied");
    assert!(!loan.give_back_if_still(mine).expect("kept"));
    assert_eq!(seen.texts(&rig.clipboard), ["the user copied"]);
}

#[test]
fn a_clipboard_that_cannot_be_saved_is_left_alone() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    lock(&rig.fake.state).unreadable = vec![WIN_TEXT.to_owned(), "Rich Text Format".to_owned()];
    assert_eq!(code(rig.clipboard.borrow("p")), Code::Failed);
    assert_eq!(rig.fake.items(), vec![original()]);
    lock(&rig.fake.state).unreadable.clear();
    lock(&rig.fake.state).busy = true;
    assert_eq!(code(rig.clipboard.borrow("p")), Code::Busy);
}

#[test]
fn putting_back_is_tried_again_when_the_clipboard_refuses() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    let loan = rig.clipboard.borrow("p").expect("borrowed");
    loan.write(Write::new(Content::text("temporary")).with_unrecorded(false))
    .expect("written");
    lock(&rig.fake.state).refused_writes = 2;
    loan.give_back().expect("given back");
    assert_eq!(rig.fake.items(), vec![original()]);
    let loan = rig.clipboard.borrow("p").expect("borrowed");
    loan.write(Write::new(Content::text("temporary")).with_unrecorded(false))
    .expect("written");
    lock(&rig.fake.state).refused_writes = usize::MAX;
    assert_eq!(code(loan.give_back()), Code::Failed);
    lock(&rig.fake.state).refused_writes = 0;
    rig.clipboard
        .borrow("p")
        .expect("free again")
        .give_back()
        .expect("given back");
}

fn put_temporary(rig: &Rig, owner: &str) {
    let request = Write::new(Content::text("temporary")).with_unrecorded(false);
    rig.clipboard.write(owner, request).expect("written");
}

#[test]
fn a_plugin_gives_its_own_loan_back_and_a_late_or_stopped_one_is_returned_for_it() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    let loan = rig
        .clipboard
        .lend("p", Borrow::default())
        .expect("lent")
        .loan;
    put_temporary(&rig, "p");
    assert_eq!(code(rig.clipboard.give_back("other", loan)), Code::NotFound);
    rig.clipboard.give_back("p", loan).expect("given back");
    assert_eq!(rig.fake.items(), vec![original()]);
    assert_eq!(code(rig.clipboard.give_back("p", loan)), Code::NotFound);
    rig.clipboard.lend("p", Borrow::default()).expect("lent");
    put_temporary(&rig, "p");
    rig.clipboard.release("other");
    assert_ne!(rig.fake.items(), vec![original()]);
    rig.clipboard.release("p");
    assert_eq!(rig.fake.items(), vec![original()]);
    rig.clipboard
        .lend("p", Borrow::new().with_limit_ms(Some(20)))
        .expect("lent");
    put_temporary(&rig, "p");
    let started = std::time::Instant::now();
    while rig.fake.items() != vec![original()] && started.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(rig.fake.items(), vec![original()]);
}

fn lend(rig: &Rig, owner: &str, limit_ms: u32) -> Result<Borrowed> {
    let request = Borrow::new().with_limit_ms(Some(limit_ms));
    rig.clipboard.lend(owner, request)
}

fn hold_for(rig: &Rig, owner: &str, held_ms: i64) {
    let lent = lend(rig, owner, MAX_LOAN_MS).expect("lent");
    rig.clock.pass(held_ms);
    rig.clipboard
        .give_back(owner, lent.loan)
        .expect("given back");
}

#[test]
fn a_plugin_can_hold_the_clipboard_only_so_long_each_minute() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    hold_for(&rig, "greedy", 7_000);
    let lent = lend(&rig, "greedy", MAX_LOAN_MS).expect("what is left");
    assert_eq!(lent.limit_ms, BUDGET_MS - 7_000);
    rig.clock.pass(i64::from(lent.limit_ms));
    rig.clipboard
        .give_back("greedy", lent.loan)
        .expect("given back");
    assert_eq!(code(lend(&rig, "greedy", 1)), Code::Busy);
    hold_for(&rig, "modest", 100);
    rig.clipboard
        .borrow("greedy")
        .expect("the main program")
        .give_back()
        .expect("back");
    rig.clipboard
        .lend("", Borrow::default())
        .map(|lent| rig.clipboard.give_back("", lent.loan))
        .expect("own")
        .expect("back");
    rig.clock.pass(i64::from(BUDGET_WINDOW_MS));
    assert_eq!(
        lend(&rig, "greedy", 1_000).expect("a new minute").limit_ms,
        1_000
    );
    let traced = lock(&rig.traced);
    assert_eq!(traced.len(), 4);
    assert!(
        traced
            .iter()
            .all(|one| one.what == What::Clipboard && !one.plugin.is_empty())
    );
}

#[test]
fn quick_loans_count_too_and_so_does_one_that_is_taken_back() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    for _ in 0..(BUDGET_MS / LOAN_COST_MS) - 1 {
        hold_for(&rig, "quick", 0);
    }
    lend(&rig, "quick", 100).expect("the last one");
    rig.clipboard.release("quick");
    assert_eq!(code(lend(&rig, "quick", 1)), Code::Busy);
}

#[test]
fn what_is_set_aside_can_be_put_back_again_and_again_without_a_word() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    put_temporary(&rig, "author");
    rig.fake.put(vec![original()]);
    put_temporary(&rig, "author");
    seen.take(&rig.clipboard);
    let saved = rig.fake.items();
    let aside = rig.clipboard.set_aside().expect("set aside");
    assert_eq!(aside.version(), lock(&rig.fake.state).version);
    for round in ["the selection", "a late copy"] {
        rig.fake.copy_text(round);
        assert!(!aside.put_back(Some(aside.version() - 1)).expect("moved on"));
        assert_ne!(rig.fake.items(), saved);
        assert!(aside.put_back(Some(aside.version())).expect("put back"));
        assert_eq!(rig.fake.items(), saved);
        let version = aside.version();
        assert!(aside.put_back(None).expect("nothing to do"));
        assert_eq!(aside.version(), version);
        assert_eq!(
            rig.clipboard.owner().expect("owner").written_by.as_deref(),
            Some("author")
        );
    }
    drop(aside);
    assert!(seen.take(&rig.clipboard).is_empty());
    assert_eq!(rig.fake.items(), saved);
    rig.fake.copy_text("after");
    assert_eq!(seen.texts(&rig.clipboard), ["after"]);
}

#[test]
fn dropping_what_was_set_aside_only_lets_go() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.put(vec![original()]);
    seen.take(&rig.clipboard);
    let aside = rig.clipboard.set_aside().expect("set aside");
    rig.fake.copy_text("left there");
    drop(aside);
    assert!(seen.take(&rig.clipboard).is_empty());
    assert_eq!(
        rig.clipboard
            .read("", &Read::default())
            .expect("read")
            .content
            .text,
        Some(Data::Inline("left there".into()))
    );
    rig.clipboard
        .borrow("p")
        .expect("free again")
        .give_back()
        .expect("back");
}

#[test]
fn setting_aside_and_borrowing_shut_each_other_out() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    let aside = rig.clipboard.set_aside().expect("set aside");
    assert_eq!(code(rig.clipboard.set_aside()), Code::Busy);
    assert_eq!(code(rig.clipboard.borrow("p")), Code::Busy);
    assert_eq!(code(lend(&rig, "p", 100)), Code::Busy);
    drop(aside);
    let loan = rig.clipboard.borrow("p").expect("free");
    assert_eq!(code(rig.clipboard.set_aside()), Code::Busy);
    drop(loan);
    rig.clipboard.set_aside().expect("free");
}

fn put(rig: &Rig, writer: &str, text: &str, unrecorded: bool) {
    let request = Write::new(Content::text(text)).with_unrecorded(unrecorded);
    rig.clipboard.write(writer, request).expect("written");
}

#[test]
fn what_is_written_while_set_aside_goes_into_the_history_as_usual() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.put(vec![original()]);
    seen.take(&rig.clipboard);
    let aside = rig.clipboard.set_aside().expect("set aside");
    let before = aside.version();
    rig.fake.copy_text("the selection");
    assert!(seen.take(&rig.clipboard).is_empty());
    put(&rig, "command", "upper case", false);
    let change = seen.take(&rig.clipboard).remove(0);
    assert_eq!(
        (text_of(&change).as_str(), &change["writtenBy"]),
        ("upper case", &json!("command"))
    );
    assert!(!aside.put_back(Some(before)).expect("written over since"));
    put(&rig, "", "own", false);
    assert_eq!(
        seen.take(&rig.clipboard)[0]["writtenBy"],
        json!(MAIN_PROGRAM)
    );
    put(&rig, "command", SECRET, true);
    assert_says_only_that_it_is_private(&seen.take(&rig.clipboard)[0], "unrecorded");
    rig.clipboard.hush(Duration::from_millis(100));
    put(&rig, "command", "hushed", false);
    assert!(seen.take(&rig.clipboard).is_empty());
    thread::sleep(Duration::from_millis(150));
    rig.fake.copy_text("someone else again");
    assert!(seen.take(&rig.clipboard).is_empty());
    drop(aside);
    assert!(seen.take(&rig.clipboard).is_empty());
    let all = Seen::of(&rig.clipboard, "late", Some(0));
    assert_eq!(all.texts(&rig.clipboard), ["mine", "upper case", "own"]);
}

#[test]
fn what_someone_else_wrote_meanwhile_can_become_what_is_put_back() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.put(vec![original()]);
    seen.take(&rig.clipboard);
    let aside = rig.clipboard.set_aside().expect("set aside");
    let theirs = vec![
        (WIN_TEXT.to_owned(), payload::wide_text(SECRET)),
        ("CanIncludeInClipboardHistory".to_owned(), vec![0; 4]),
    ];
    rig.fake.put(vec![theirs.clone()]);
    assert!(aside.retake(aside.version()).expect("taken"));
    rig.fake.copy_text("temporary");
    assert!(aside.put_back(Some(aside.version())).expect("put back"));
    assert_eq!(rig.fake.items(), vec![theirs]);
    drop(aside);
    assert!(seen.take(&rig.clipboard).is_empty());
    assert!(!holds(&saved_bytes(&rig.dir.join("kept")), SECRET));
    assert!(rig.clipboard.formats().expect("formats").private);
}

#[test]
fn a_retake_that_cannot_be_done_leaves_what_was_set_aside() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    let aside = rig.clipboard.set_aside().expect("set aside");
    rig.fake.copy_text("theirs");
    assert!(!aside.retake(aside.version() - 1).expect("another version"));
    lock(&rig.fake.state).unreadable = vec![WIN_TEXT.to_owned()];
    assert_eq!(code(aside.retake(aside.version())), Code::Failed);
    lock(&rig.fake.state).unreadable.clear();
    lock(&rig.fake.state).busy = true;
    assert_eq!(code(aside.retake(aside.version())), Code::Busy);
    lock(&rig.fake.state).busy = false;
    assert!(aside.put_back(None).expect("put back"));
    assert_eq!(rig.fake.items(), vec![original()]);
}

#[test]
fn a_retake_follows_windows_rendering_the_content_and_not_a_mac_change() {
    for (dialect, expected) in [(Dialect::Windows, true), (Dialect::Mac, false)] {
        let rig = rig_of(dialect);
        rig.fake.copy_text("mine");
        let aside = rig.clipboard.set_aside().expect("set aside");
        rig.fake.copy_text("theirs");
        lock(&rig.fake.state).shifting = 1;
        assert_eq!(aside.retake(aside.version()).expect("asked"), expected);
    }
}

#[test]
fn what_cannot_be_saved_or_put_back_is_said() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    lock(&rig.fake.state).unreadable = vec![WIN_TEXT.to_owned(), "Rich Text Format".to_owned()];
    assert_eq!(code(rig.clipboard.set_aside()), Code::Failed);
    lock(&rig.fake.state).unreadable.clear();
    lock(&rig.fake.state).shifting = 1;
    let aside = rig.clipboard.set_aside().expect("saved on the second look");
    rig.fake.copy_text("temporary");
    lock(&rig.fake.state).refused_writes = usize::MAX;
    assert_eq!(code(aside.put_back(None)), Code::Failed);
    lock(&rig.fake.state).refused_writes = 0;
    assert!(aside.put_back(None).expect("put back"));
    assert_eq!(rig.fake.items(), vec![original()]);
}

#[test]
fn quitting_deletes_what_was_kept_and_returns_what_was_borrowed() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.copy_text(SECRET);
    let last = seq_of(&seen.take(&rig.clipboard)[0]);
    assert_eq!(kept_files(&rig.dir), 1);
    fs::write(rig.dir.join("kept").join("3.tmp"), SECRET).expect("write");
    let original = rig.fake.items();
    lend(&rig, "p", 5_000).expect("lent");
    put_temporary(&rig, "p");
    rig.clipboard.close();
    assert_eq!(rig.fake.items(), original);
    assert_eq!(rig.fake.listeners(), 0);
    assert!(!holds(&saved_bytes(&rig.dir.join("kept")), SECRET));
    assert_eq!(code(rig.clipboard.keep_listening().map(drop)), Code::Failed);
    assert_eq!(code(rig.clipboard.borrow("p")), Code::Failed);
    assert_eq!(code(rig.clipboard.set_aside()), Code::Failed);
    rig.clipboard.close();
    drop(seen.flow);
    rig.fake.copy_text("while quit");
    let (again, _) = build(&rig.dir, &rig.fake, &rig.clock, &rig.traced);
    let back = Seen::of(&again, PLUGIN, Some(0));
    assert!(back.take(&again).is_empty());
    rig.fake.copy_text("new");
    assert_eq!(seq_of(&back.take(&again)[0]), last + 1);
}

#[test]
fn a_network_path_put_on_the_clipboard_is_logged_and_allowed() {
    let rig = rig();
    let file = |name: &str| {
        let path = rig.dir.join(name);
        fs::write(&path, b"x").expect("file");
        app_system_base::path::to_slash(&path)
    };
    let (near, far) = (file("near.txt"), file("far.txt"));
    lock(&rig.fake.state).network = vec![far.clone()];
    let content = Content::new().with_files(vec![near, far.clone()]);
    for writer in ["p", ""] {
        let request = Write::new(content.clone()).with_unrecorded(false);
        rig.clipboard.write(writer, request).expect("written");
    }
    let traced = lock(&rig.traced);
    assert_eq!(traced.len(), 1);
    assert_eq!(
        (traced[0].plugin.as_str(), traced[0].what, &traced[0].detail),
        ("p", What::OutsideFile, &format!("read {far}"))
    );
}

#[test]
fn a_hush_keeps_changes_to_itself() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.clipboard.hush(Duration::from_millis(150));
    rig.fake.copy_text("copied for a selection");
    assert!(seen.take(&rig.clipboard).is_empty());
    thread::sleep(Duration::from_millis(200));
    rig.fake.copy_text("later");
    assert_eq!(seen.texts(&rig.clipboard), ["later"]);
}

#[test]
fn the_service_answers_each_method_and_names_its_errors() {
    let rig = rig();
    let service = ClipboardService(rig.clipboard.clone());
    let caller = || Caller::of(&Arc::from("p"));
    let write = Write::new(Content::text("by service")).with_unrecorded(false);
    wait(service.write(caller(), write)).expect("written");
    let current = wait(service.read(caller(), Read::default())).expect("read");
    assert_eq!(
        (current.written_by.as_deref(), current.kinds),
        (Some("p"), vec![Kind::Text])
    );
    assert_eq!(
        wait(service.formats(caller(), ())).expect("formats").kinds,
        [Kind::Text]
    );
    assert_eq!(
        wait(service.owner(caller(), ()))
            .expect("owner")
            .written_by
            .as_deref(),
        Some("p")
    );
    let loan = wait(service.borrow(caller(), Borrow::default()))
        .expect("lent")
        .loan;
    let busy = wait(service.borrow(caller(), Borrow::default())).expect_err("busy");
    assert_eq!(busy.code, "busy");
    wait(service.give_back(caller(), GiveBack::new(loan))).expect("given back");
    let gone = wait(service.give_back(caller(), GiveBack::new(loan))).expect_err("gone");
    assert_eq!(gone.code, "not-found");
    let empty = wait(service.write(caller(), Write::default())).expect_err("invalid");
    assert_eq!(empty.code, "bad-params");
    lock(&rig.fake.state).busy = true;
    for code in [
        wait(service.read(caller(), Read::default()))
            .expect_err("busy")
            .code,
        wait(service.formats(caller(), ())).expect_err("busy").code,
        wait(service.owner(caller(), ())).expect_err("busy").code,
    ] {
        assert_eq!(code, "busy");
    }
}

#[test]
fn a_busy_clipboard_is_read_once_it_is_free() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    lock(&rig.fake.state).busy = true;
    rig.fake.copy_text("waited for");
    thread::sleep(Duration::from_millis(250));
    lock(&rig.fake.state).busy = false;
    let started = std::time::Instant::now();
    let mut texts = Vec::new();
    while texts.is_empty() && started.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(20));
        texts = seen.texts(&rig.clipboard);
    }
    assert_eq!(texts, ["waited for"]);
}

#[test]
fn the_fake_of_the_contract_behaves_like_the_real_one() {
    use fuyu_system_input::clipboard::FakeClipboard;
    let fake = FakeClipboard::default();
    let caller = || Caller::of(&Arc::from("p"));
    let empty = wait(fake.write(caller(), Write::default())).expect_err("nothing");
    assert_eq!(empty.code, "bad-params");
    fake.copy(Content::text("theirs"), false);
    let loan = wait(fake.borrow(caller(), Borrow::default()))
        .expect("lent")
        .loan;
    let busy = wait(fake.borrow(caller(), Borrow::default())).expect_err("busy");
    assert_eq!(busy.code, "busy");
    wait(fake.write(
        caller(),
        Write::new(Content::text("mine")).with_unrecorded(true),
    ))
    .expect("written");
    let current = wait(fake.read(caller(), Read::default())).expect("read");
    assert_eq!(
        (current.private, current.written_by.as_deref()),
        (true, Some("p"))
    );
    assert_eq!(current.content, Content::default());
    let asked = Read::new().with_include_private(true);
    let current = wait(fake.read(caller(), asked)).expect("read");
    assert_eq!(current.content, Content::text("mine"));
    wait(fake.give_back(caller(), GiveBack::new(loan))).expect("back");
    assert_eq!(fake.content(), Content::text("theirs"));
    let gone = wait(fake.give_back(caller(), GiveBack::new(loan))).expect_err("gone");
    assert_eq!(gone.code, "not-found");
    assert_eq!(
        wait(fake.formats(caller(), ())).expect("formats").kinds,
        [Kind::Text]
    );
    assert_eq!(
        wait(fake.owner(caller(), ())).expect("owner").written_by,
        None
    );
}

#[test]
fn the_clock_of_a_change_is_the_main_programs() {
    let rig = rig();
    rig.clock.pass(5);
    assert_eq!(rig.clock.wall_ms(), START + 5);
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.copy_text("x");
    let change = seen.take(&rig.clipboard).remove(0);
    assert_eq!(change["atMs"], json!(START + 5));
    assert!(seq_of(&change) > START as u64);
}
