use super::*;

#[test]
fn a_change_that_could_not_be_saved_can_still_be_asked_for() {
    let rig = rig();
    fs::write(rig.dir.join("kept"), b"in the way").expect("write");
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.copy_text("unsaved");
    let seq = seq_of(&seen.take(&rig.clipboard)[0]);
    let found = rig.clipboard.read(PLUGIN, &kept_change(seq)).expect("kept");
    assert_eq!(found.content.text, Some(Data::Inline("unsaved".into())));
    let late = Seen::of(&rig.clipboard, "late", Some(0));
    assert_eq!(late.texts(&rig.clipboard), ["unsaved"]);
}

#[test]
fn a_kept_change_comes_back_whole_and_one_whose_file_is_gone_is_only_announced() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    let mut copied = Vec::new();
    for text in ["gone", "there"] {
        rig.fake.copy(&[
            (WIN_TEXT, &payload::wide_text(text)),
            (WIN_HTML, &payload::cf_html("<b>浮屿</b>")),
        ]);
        copied.append(&mut seen.take(&rig.clipboard));
    }
    let gone = seq_of(&copied[0]);
    fs::remove_file(rig.dir.join("kept").join(format!("{gone}.clip"))).expect("remove");
    let late = Seen::of(&rig.clipboard, PLUGIN, Some(0));
    let changes = late.take(&rig.clipboard);
    assert_eq!(changes[1], copied[1]);
    assert_eq!(seq_of(&changes[0]), gone);
    assert_eq!(changes[0]["missing"], json!(["text", "html"]));
    assert_eq!(changes[0]["text"], Value::Null);
    assert_eq!(
        code(rig.clipboard.read(PLUGIN, &kept_change(gone))),
        Code::NotFound
    );
}
