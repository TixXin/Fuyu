use crate::book::{Book, Item, Kind, Marks};
use crate::feed::{DAY_MS, bucket, buckets, threads};

const MINUTE: i64 = 60_000;

fn item(source: &str, id: &str, title: &str, at_ms: i64) -> Item {
    Item {
        id: id.into(),
        source: source.into(),
        title: title.into(),
        body: format!("body of {id}"),
        at_ms,
        seen: false,
        code: None,
        kind: Kind::Words,
        mark: None,
        handed: false,
    }
}

fn book(items: impl IntoIterator<Item = Item>) -> Book {
    let mut book = Book::default();
    items.into_iter().for_each(|item| assert!(book.put(item)));
    book
}

#[test]
fn joins_one_chat_within_ten_minutes() {
    let book = book([
        item("qq", "1", "小林", 0),
        item("qq", "2", "小林", 9 * MINUTE),
        item("line", "3", "小林", 10 * MINUTE),
        item("qq", "4", "小林", 18 * MINUTE),
        item("qq", "5", "阿远", 19 * MINUTE),
        item("qq", "6", "小林", 20 * MINUTE),
        item("qq", "7", "小林", 31 * MINUTE),
    ]);
    let ids = |only| -> Vec<Vec<String>> {
        let threads = threads(&book, only);
        threads
            .iter()
            .map(|thread| thread.items.iter().map(|item| item.id.clone()).collect())
            .collect()
    };
    assert_eq!(
        ids(None),
        [
            vec!["7"],
            vec!["6"],
            vec!["5"],
            vec!["4", "2", "1"],
            vec!["3"]
        ]
    );
    assert_eq!(ids(Some("line")), [vec!["3"]]);
}

#[test]
fn a_thread_keeps_its_id_when_it_grows() {
    let mut book = book([item("qq", "1", "小林", 0)]);
    let before = threads(&book, None)[0].id();
    book.put(item("qq", "2", "小林", MINUTE));
    assert_eq!(threads(&book, None)[0].id(), before);
}

#[test]
fn groups_by_how_long_ago() {
    let now = 10 * DAY_MS + 60 * MINUTE;
    assert_eq!(bucket(now - 14 * MINUTE, now, 0), "bucket.recent");
    assert_eq!(bucket(now - 15 * MINUTE, now, 0), "bucket.today");
    assert_eq!(bucket(now - 61 * MINUTE, now, 0), "bucket.yesterday");
    assert_eq!(bucket(now - 2 * DAY_MS, now, 0), "bucket.earlier");
    assert_eq!(
        bucket(now - 61 * MINUTE, now, 8 * 60 * MINUTE),
        "bucket.today",
        "it goes by the local day"
    );
    let book = book([
        item("qq", "1", "甲", now),
        item("qq", "2", "乙", now - MINUTE),
        item("qq", "3", "丙", now - DAY_MS),
    ]);
    assert_eq!(
        buckets(&threads(&book, None), now, 0),
        [("bucket.recent", 2), ("bucket.yesterday", 1)]
    );
}

#[test]
fn keeps_twenty_of_each_source() {
    let mut book = Book::default();
    for at in 0..25 {
        book.put(item("qq", &at.to_string(), "小林", at));
        book.put(item("line", &at.to_string(), "阿远", at));
    }
    assert_eq!(book.of("qq").len(), 20);
    assert_eq!(book.of("line").len(), 20);
    assert_eq!(book.of("qq")[0].id, "24");
    assert!(book.find("qq", "4").is_none());
}

#[test]
fn a_count_is_taken_as_it_is_and_not_added_up() {
    let mut book = Book::default();
    for count in [3, 5, 4] {
        book.remove("qq", |_| false);
        book.put(Item {
            kind: Kind::Count(count),
            ..item("qq", "count", "", 0)
        });
    }
    assert_eq!(book.all_unread().count, 4);
    book.put(Item {
        kind: Kind::Hint,
        ..item("wechat", "hint", "", 0)
    });
    assert_eq!(
        (book.all_unread().count, book.all_unread().pending),
        (4, true)
    );
}

#[test]
fn never_stored_is_not_the_same_as_stored_empty() {
    let mut marks = Marks::default();
    assert!(
        marks.news("qq", vec![(1, 10)]).is_empty(),
        "the first look is only where to start"
    );
    assert_eq!(marks.news("qq", vec![(1, 10), (2, 20)]), [(2, 20)]);
    assert_eq!(
        marks.news("qq", vec![(1, 30)]),
        [(1, 30)],
        "the number was used again"
    );
    assert!(marks.news("line", Vec::new()).is_empty());
    assert_eq!(
        marks.news("line", vec![(7, 70)]),
        [(7, 70)],
        "the empty look was stored"
    );
    assert_eq!(
        serde_json::to_string(&marks).unwrap(),
        r#"{"line":[[7,70]],"qq":[[1,30]]}"#
    );
}

#[test]
fn a_look_takes_what_was_there_and_leaves_what_came_after() {
    let mut book = book([
        item("qq", "1", "A", 100),
        item("qq", "2", "A", 200),
        item("qq", "3", "A", 201),
        item("wechat", "4", "A", 100),
    ]);
    book.looked_at("qq", 200);
    let left: Vec<&str> = book.newest_first(None).iter().map(|item| item.id.as_str()).collect();
    assert_eq!(left, ["3", "4"]);
}

#[test]
fn enormous_counts_do_not_overflow() {
    let huge = |source: &str| Item {
        kind: Kind::Count(u32::MAX),
        ..item(source, "count", "", 1)
    };
    let book = book([huge("qq"), huge("wechat")]);
    assert_eq!(book.all_unread().count, u32::MAX);
}
