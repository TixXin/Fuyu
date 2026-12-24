use notes::book::{Book, Key};
use notes::day::{Clock, date_of, days_of};
use notes::note::{Note, image_line, image_paths, normalize_title, remove_image, sort, summary, with_line};

const NOON: i64 = 1_800_014_400_000;
const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;
const D: &str = "2027-01-15";

fn book(now: i64) -> Book {
    let mut book = Book::default();
    book.roll(now);
    book
}

#[test]
fn a_date_reads_and_writes_as_year_month_day() {
    assert_eq!(date_of(0), "1970-01-01");
    assert_eq!(date_of(days_of(D).unwrap() + 17), "2027-02-01");
    assert_eq!(days_of("2028-02-29").map(date_of), Some("2028-02-29".to_owned()));
    for wrong in ["2027-02-29", "2027-13-01", "2027-1-5", "today", "", "2027-01-15-1"] {
        assert_eq!(days_of(wrong), None, "{wrong}");
    }
}

#[test]
fn the_day_starts_at_the_chosen_hour_in_the_local_zone() {
    let late = 1_800_054_000_000;
    assert_eq!(Clock { offset_minutes: 0, start_hour: 0 }.today(late), D);
    assert_eq!(Clock { offset_minutes: 480, start_hour: 0 }.today(late), "2027-01-16");
    assert_eq!(Clock { offset_minutes: 480, start_hour: 6 }.today(late), "2027-01-16");
    let early = Clock { offset_minutes: 480, start_hour: 0 }.next_day_ms(late);
    assert_eq!(early - late, 17 * HOUR);
    let four = Clock { offset_minutes: 0, start_hour: 4 };
    assert_eq!(four.today(late + 4 * HOUR), D);
    assert_eq!(four.next_day_ms(late + 4 * HOUR), late + 5 * HOUR);
}

#[test]
fn a_day_that_is_over_keeps_its_own_copy() {
    let mut book = book(NOON);
    book.append_today("first", NOON);
    assert!(book.roll(NOON + DAY));
    assert_eq!(book.today(NOON + DAY), "2027-01-16");
    let id = book.daily(D).unwrap().id.clone();
    book.edit_body(&id, Some(D), book.revision(&id), "changed later", NOON + DAY);
    assert_eq!(book.day_note(D, NOON + DAY).note, "first");
    assert_eq!(book.find(&id).unwrap().content, "changed later");
    assert!(book.day_note(D, NOON + DAY).archived);
    assert_eq!(book.day_note("2027-01-16", NOON + DAY).note, "");
}

#[test]
fn a_clock_put_forward_and_back_loses_nothing_and_writes_under_the_real_day() {
    let mut book = book(NOON);
    book.append_today("before", NOON);
    let ahead = NOON + 5 * DAY;
    book.roll(ahead);
    book.append_today("while ahead", ahead);
    book.roll(NOON);
    assert_eq!(book.today(NOON), D);
    assert_eq!(book.content_for(D), "before");
    assert!(!book.day_note(D, NOON).archived);
    book.append_today("after", NOON);
    assert_eq!(book.content_for(D), "before\nafter");
    assert_eq!(book.daily("2027-01-20").unwrap().content, "while ahead");
    assert_eq!(book.notes.len(), 2);
    book.roll(NOON + DAY);
    assert_eq!(book.day_note(D, NOON + DAY).note, "before\nafter");
}

#[test]
fn another_time_zone_can_be_a_day_earlier_and_nothing_stays_behind() {
    let midnight = NOON + 12 * HOUR;
    let mut book = book(midnight);
    book.append_today("east", midnight);
    book.clock.offset_minutes = -480;
    book.roll(midnight);
    assert_eq!(book.today(midnight), D);
    book.append_today("west", midnight);
    assert_eq!(book.content_for(D), "west");
    assert_eq!(book.daily("2027-01-16").unwrap().content, "east");
    book.clock.offset_minutes = 0;
    book.roll(midnight);
    assert_eq!(book.content_for("2027-01-16"), "east");
    assert_eq!(book.day_note(D, midnight).note, "west");
}

#[test]
fn only_the_template_counts_as_nothing_written() {
    let mut book = Book::default();
    book.template = "## Today".to_owned();
    book.roll(NOON);
    assert_eq!(book.content_for(D), "## Today");
    book.replace_today("## Today", NOON);
    assert!(book.notes.is_empty());
    let id = book.daily_id(D);
    book.edit_title(&id, Some(D), "Plans", NOON);
    assert_eq!(book.find(&id).unwrap().content, "## Today");
    assert!(!book.has_written(D));
    book.template = "## Changed".to_owned();
    assert_eq!(book.content_for("2027-01-15"), "## Today");
    book.roll(NOON + DAY);
    assert_eq!(book.day_note(D, NOON + DAY).note, "");
    assert!(book.days_written(D, "2027-01-16", NOON + DAY).is_empty());
    assert_eq!(book.content_for("2027-01-16"), "## Changed");
}

#[test]
fn the_days_with_something_written_are_listed() {
    let mut book = book(NOON);
    book.append_today("a", NOON);
    book.roll(NOON + 2 * DAY);
    book.append_today("b", NOON + 2 * DAY);
    let days = book.days_written("2027-01-01", "2027-01-31", NOON + 2 * DAY);
    let seen: Vec<(&str, bool)> = days.iter().map(|day| (day.date.as_str(), day.archived)).collect();
    assert_eq!(seen, [(D, true), ("2027-01-17", false)]);
    assert!(book.days_written("2027-01-16", "2027-01-16", NOON + 2 * DAY).is_empty());
}

#[test]
fn appending_adds_a_line_without_leaving_an_empty_one() {
    assert_eq!(with_line("", "x"), "x");
    assert_eq!(with_line("  \n", "x"), "x");
    assert_eq!(with_line("早上开会", "买牛奶"), "早上开会\n买牛奶");
    assert_eq!(with_line("早上开会\n", "买牛奶"), "早上开会\n买牛奶");
    assert_eq!(with_line("早上开会", ""), "早上开会");
}

#[test]
fn what_is_added_from_elsewhere_survives_an_older_edit() {
    let mut book = book(NOON);
    let id = book.daily_id(D);
    book.edit_body(&id, Some(D), 0, "typed", NOON);
    book.append_today("from a screenshot", NOON);
    book.edit_body(&id, Some(D), 0, "typed more", NOON);
    assert_eq!(book.content_for(D), "typed more\nfrom a screenshot");
    let seen = book.revision(&id);
    book.edit_body(&id, Some(D), seen, "typed more", NOON);
    assert_eq!(book.content_for(D), "typed more");
}

#[test]
fn a_deleted_note_leaves_a_mark_until_it_is_restored_or_old() {
    let mut book = book(NOON);
    book.append_today("x", NOON);
    let id = book.daily_id(D);
    let note = book.delete(&id, NOON).unwrap();
    assert!(book.gone.contains_key(&id));
    assert_eq!(book.daily_id(D), format!("{id}-2"));
    book.edit_body(&id, Some(D), 0, "late", NOON);
    assert!(book.notes.is_empty());
    book.restore(note);
    assert!(book.gone.is_empty() && book.find(&id).is_some());
    book.delete(&id, NOON);
    book.dirty.clear();
    book.expire_gone(NOON + 91 * DAY);
    assert!(book.gone.is_empty());
    assert!(book.dirty.contains(&Key::Gone(id)));
}

#[test]
fn a_picture_still_used_by_any_note_or_archived_day_is_kept() {
    let mut book = Book::default();
    book.data_dir = r"C:\data\notes".to_owned();
    book.roll(NOON);
    let kept = format!("{}/kept.png", book.image_folder());
    let free = format!("{}/free.png", book.image_folder());
    let outside = "C:/Users/someone/photo.png".to_owned();
    book.append_today(&image_line("shot", &kept, "image"), NOON);
    book.roll(NOON + DAY);
    let id = book.daily(D).unwrap().id.clone();
    book.delete(&id, NOON + DAY);
    let paths = [kept, free.clone(), outside, format!("{}/../up.png", book.image_folder())];
    assert_eq!(book.unused_images(&paths, None), [free]);
}

#[test]
fn image_lines_are_found_and_removed() {
    let note = "a ![截图](<C:/x/1.png>) b\n![x](<C:/x/2.png>)\n![no](<C:/x/3.txt>) ![also](C:/x/4.png)";
    assert_eq!(image_paths(note), ["C:/x/1.png", "C:/x/2.png"]);
    assert_eq!(
        remove_image(note, "C:/x/2.png"),
        "a ![截图](<C:/x/1.png>) b\n![no](<C:/x/3.txt>) ![also](C:/x/4.png)"
    );
    assert!(remove_image(note, "C:/x/1.png").starts_with("a b\n"));
    assert_eq!(image_line("]\n", "C:/<a>.png", "image"), "![image](<C:/a.png>)");
}

#[test]
fn a_row_shows_the_title_or_the_first_line() {
    let got = summary("  - 项目备忘 \n- 第二行细节\n![截图](</kept/a.png>)\n第三行", None);
    assert_eq!((got.title.as_str(), got.preview.as_str(), got.images), ("项目备忘", "第二行细节 · 第三行", 1));
    let titled = summary("# 标题\n1. 一\n2、 二\n3月", Some("  自定义   标题 "));
    assert_eq!((titled.title.as_str(), titled.preview.as_str()), ("自定义 标题", "标题 · 一 · 二 · 3月"));
    let picture = summary("![截图](</kept/a.png>)", None);
    assert_eq!((picture.title.as_str(), picture.images), ("", 1));
    assert_eq!(normalize_title(&"长".repeat(200)).unwrap().chars().count(), 120);
    assert_eq!(normalize_title(" \n "), None);
}

#[test]
fn pinned_notes_come_first_then_the_last_changed() {
    let note = |id: &str, pinned: bool, modified_at: i64| Note {
        id: id.to_owned(),
        pinned,
        modified_at,
        ..Note::default()
    };
    let all = [note("old", false, 1), note("new", false, 5), note("pin", true, 2), note("ahead", false, 900)];
    let mut shown: Vec<&Note> = all.iter().collect();
    sort(&mut shown, 10);
    let ids: Vec<&str> = shown.iter().map(|note| note.id.as_str()).collect();
    assert_eq!(ids, ["pin", "ahead", "new", "old"]);
    let mut book = book(NOON);
    book.append_today("x", NOON);
    let id = book.daily_id(D);
    book.pin(&id);
    assert_eq!(book.find(&id).map(|note| (note.pinned, note.modified_at)), Some((true, NOON)));
}
