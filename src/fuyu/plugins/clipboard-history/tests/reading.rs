use clipboard_history::{Act, LIST};
use fuyu_system_image::Source;
use fuyu_system_image::ocr::Recognized;
use fuyu_system_input::clipboard::{Change, Content, Data, Kind};

#[allow(dead_code)]
mod support;
use support::*;

const KEY: &str = "ghp_16C7e42F292c6912E7710c838347Ae178B4a";

fn picture(world: &World, side: u8) -> Change {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend([0, 0, 0, side, 0, 0, 0, 3, 8, 6, 0, 0, 0]);
    let content = Content { image: Some(Data::Blob(world.blob.put(OWN, png))), ..Content::default() };
    Change { kinds: vec![Kind::Image], content, ..Change::default() }
}

fn says(world: &World, text: &str) {
    world.ocr.set_text(Recognized { text: text.to_owned(), ..Recognized::default() });
}

fn detail(fake: &mut fuyu_plugin::fake::Fake<clipboard_history::History>) -> String {
    let id = ids(fake).remove(0);
    act(fake, &Act::Show(id), None);
    serde_json::to_string(&fake.render(&page())).unwrap()
}

#[test]
fn a_copied_picture_is_found_by_its_words_and_they_can_be_copied() {
    let mut world = World::new();
    says(&world, "Meeting at nine\n会议室 302");
    let mut fake = world.fake().start();
    let copied = picture(&world, 2);
    world.copy(&mut fake, copied);
    let asked = world.ocr.asked();
    assert_eq!(asked.len(), 1);
    assert!(matches!(&asked[0].source, Source::Path(path) if path.starts_with("images/")), "{asked:?}");
    world.text(&mut fake, "something else");

    act(&mut fake, &Act::Search, Some("302"));
    assert_eq!(titles(&mut fake), ["图片 2×3"]);
    assert!(detail(&mut fake).contains("Meeting at nine"));
    fake.audit(&page());
    act(&mut fake, &Act::Back, None);
    let id = ids(&mut fake).remove(0);
    act(&mut fake, &Act::CopyWords(id), None);
    assert_eq!(world.clipboard.content(), Content::text("Meeting at nine\n会议室 302"));
}

#[test]
fn a_picture_that_holds_a_secret_is_masked_and_what_was_read_is_not_kept() {
    let mut world = World::new();
    says(&world, &format!("the token is\n{KEY}"));
    let mut fake = world.fake().start();
    let copied = picture(&world, 2);
    world.copy(&mut fake, copied);
    let row = fake.rows(&page(), LIST, 0, 1).remove(0);
    let row = serde_json::to_string(&row).unwrap();
    assert!(row.contains("疑似密钥") && !row.contains("data:images"), "{row}");
    assert!(!detail(&mut fake).contains("ghp_"));
    assert!(!world.stored().contains(KEY));

    let mut world = World::new();
    says(&world, KEY);
    let mut fake = world.fake().setting("secrets", "keep").start();
    let copied = picture(&world, 2);
    world.copy(&mut fake, copied);
    act(&mut fake, &Act::Search, Some("ghp_"));
    assert_eq!(titles(&mut fake).len(), 1, "the user keeps such things as they are");
}

#[test]
fn a_picture_is_read_once_and_not_at_all_when_switched_off_or_when_the_system_cannot() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    let copied = picture(&world, 2);
    world.copy(&mut fake, copied);
    fake.show(&page());
    assert_eq!(world.ocr.asked().len(), 1, "a picture without words is not read again");

    let mut world = World::new();
    let mut fake = world.fake().setting("ocr", false).start();
    let copied = picture(&world, 2);
    world.copy(&mut fake, copied);
    fake.show(&page());
    assert!(world.ocr.asked().is_empty());

    let mut world = World::new();
    world.ocr.set_failure(Some(fuyu_system_image::Error::unsupported("no language")));
    let mut fake = world.fake().start();
    for side in 2..5 {
        let copied = picture(&world, side);
        world.copy(&mut fake, copied);
    }
    fake.show(&page());
    assert_eq!(world.ocr.asked().len(), 1);
}

#[test]
fn the_words_are_carried_on_disk_and_a_cannot_is_tried_again_after_the_settings_change() {
    let mut world = World::new();
    world.ocr.set_failure(Some(fuyu_system_image::Error::unsupported("no language")));
    let mut fake = world.fake().start();
    let copied = picture(&world, 2);
    world.copy(&mut fake, copied);
    world.ocr.set_failure(None);
    says(&world, "later on");
    fake.change_settings([("maxItems".to_owned(), 40.into())].into());
    assert!(world.stored().contains("later on"));
}

#[test]
fn a_copied_picture_file_is_read_and_read_again_when_it_is_copied_again() {
    let mut world = World::new();
    says(&world, "first");
    let mut fake = world.fake().start();
    let file = || Change {
        kinds: vec![Kind::Files],
        content: Content { files: vec!["C:/shots/one.png".to_owned()], ..Content::default() },
        ..Change::default()
    };
    world.copy(&mut fake, file());
    assert_eq!(world.ocr.asked()[0].source, Source::Path("C:/shots/one.png".to_owned()));
    world.text(&mut fake, "between");
    says(&world, "second");
    world.copy(&mut fake, file());
    act(&mut fake, &Act::Search, Some("second"));
    assert_eq!(titles(&mut fake), ["one.png"]);
}
