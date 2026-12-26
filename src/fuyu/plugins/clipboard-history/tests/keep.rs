use clipboard_history::book::{Book, Incoming, lock};
use clipboard_history::rules::Rules;
use clipboard_history::{Act, History, intake};
use fuyu_plugin::fake::Fake;
use fuyu_system_input::clipboard::{Change, Content, Data, Kind};
use serde_json::json;

#[allow(dead_code)]
mod support;
use support::*;

const KEY: &str = "ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ012345";
const MINUTE: u64 = 60_000;
const DAY: u64 = 24 * 60 * MINUTE;

fn picture(world: &World) -> Change {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend([0, 0, 0, 2, 0, 0, 0, 3, 8, 6, 0, 0, 0]);
    let image = Some(Data::Blob(world.blob.put(OWN, png)));
    Change { kinds: vec![Kind::Image], content: Content { image, ..Content::default() }, ..Change::default() }
}

fn files() -> Change {
    let content = Content { files: vec!["C:/work/report.pdf".to_owned()], ..Content::default() };
    Change { kinds: vec![Kind::Files], content, ..Change::default() }
}

fn rich() -> Change {
    let content = Content {
        text: Some(Data::Inline("rich words".to_owned())),
        html: Some(Data::Inline("<b>rich words</b>".to_owned())),
        ..Content::default()
    };
    Change { kinds: vec![Kind::Text, Kind::Html], content, ..Change::default() }
}

fn turn(fake: &mut Fake<History>, key: &str, on: bool) {
    fake.change_settings([(key.to_owned(), json!(on))].into());
}

#[test]
fn an_entry_goes_when_its_days_are_over_and_a_favorite_stays() {
    let mut world = World::new();
    let mut fake = world.fake().setting("retentionDays", 7).start();
    world.text(&mut fake, "loved");
    let loved = ids(&mut fake).remove(0);
    act(&mut fake, &Act::Favorite(loved), None);
    let copied = fake.now();
    world.text(&mut fake, "old");
    let next = lock(&fake.plugin().book).next_expiry();
    assert_eq!(next, Some(i64::try_from(copied + 7 * DAY + 1).unwrap()), "the oldest entry that is not a favorite");
    assert!(world.timer.set_ids().contains(&"expire".to_owned()));
    fake.pass(3 * DAY);
    world.text(&mut fake, "newer");

    fake.pass(copied + 7 * DAY - fake.now());
    ring(&mut fake, "expire");
    assert_eq!(titles(&mut fake), ["loved", "newer", "old"], "not a moment too early");
    fake.pass(1);
    ring(&mut fake, "expire");
    assert_eq!(titles(&mut fake), ["loved", "newer"]);
    assert!(world.db.ran().iter().any(|statement| statement.sql.starts_with("DELETE FROM items")));
}

#[test]
fn a_secret_goes_after_its_minutes_and_other_text_stays() {
    let mut world = World::new();
    let mut fake = world.fake().setting("secretExpiryMinutes", 10).start();
    let copied = fake.now();
    world.text(&mut fake, KEY);
    world.text(&mut fake, "words");
    fake.pass(copied + 10 * MINUTE - 1 - fake.now());
    ring(&mut fake, "expire");
    assert_eq!(titles(&mut fake).len(), 2);
    fake.pass(1);
    ring(&mut fake, "expire");
    assert_eq!(titles(&mut fake), ["words"]);
}

#[test]
fn what_is_over_is_gone_as_soon_as_the_page_opens_even_without_the_timer() {
    let mut world = World::new();
    let mut fake = world.fake().setting("retentionDays", 1).start();
    world.text(&mut fake, "old");
    fake.pass(2 * DAY);
    fake.show(&page());
    assert!(ids(&mut fake).is_empty());
}

fn words(text: &str) -> Incoming {
    let bytes = text.len() as u64;
    Incoming::Text { hash: intake::text_hash(text), text: text.to_owned(), html: None, truncated: false, bytes }
}

#[test]
fn the_same_thing_written_twice_within_two_seconds_is_recorded_once() {
    let mut book = Book { rules: Rules::default(), loaded: true, ..Book::default() };
    assert!(book.record(words("one"), None, false, 1_000).is_some());
    assert!(book.record(words("one"), None, false, 1_100).is_none(), "written again at once");
    book.last_hash = None;
    assert!(book.record(words("one"), None, false, 3_000).is_none(), "even when it was not the last thing seen");
    assert_eq!((book.items.len(), book.items[0].copied_at), (1, 1_000));
    book.last_hash = None;
    assert!(book.record(words("one"), None, false, 3_001).is_some());
    assert_eq!((book.items.len(), book.items[0].copied_at), (1, 3_001));
}

#[test]
fn pictures_files_and_formatting_are_each_recorded_only_while_wanted() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    for key in ["captureImages", "captureFiles", "captureHtml"] {
        turn(&mut fake, key, false);
    }
    let change = picture(&world);
    let Some(Data::Blob(blob)) = change.content.image else { panic!("a blob") };
    world.copy(&mut fake, change);
    world.copy(&mut fake, files());
    assert!(ids(&mut fake).is_empty());
    assert!(world.released(blob) && world.blob.saved().is_empty());
    world.copy(&mut fake, rich());
    assert_eq!(titles(&mut fake), ["rich words"]);
    assert!(!world.stored().contains("<b>"));

    let mut world = World::new();
    let mut fake = world.fake().start();
    let change = picture(&world);
    world.copy(&mut fake, change);
    world.copy(&mut fake, files());
    world.copy(&mut fake, rich());
    assert_eq!(titles(&mut fake), ["rich words", "report.pdf", "图片 2×3"]);
    assert!(world.stored().contains("<b>rich words</b>"));
}
