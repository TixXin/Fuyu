use file_shelf::item::{Item, Target, extension, key, name, native, parent, size_text, tidy};
use file_shelf::shelf::{Found, Rules, Shared, Shelf};
use fuyu_contracts_clipboard::shelf::State;
use serde_json::{Value, json};

const DAY: i64 = 24 * 60 * 60 * 1_000;

fn found(path: &str) -> Found {
    Found { path: path.to_owned(), state: State::Present, folder: false, size: 1, remote: false }
}

fn shelf(paths: &[&str]) -> Shelf {
    let mut shelf = Shelf::default();
    for (at, path) in paths.iter().enumerate() {
        shelf.put(vec![found(path)], i64::try_from(at).unwrap());
    }
    shelf
}

fn paths(shelf: &Shelf) -> Vec<&str> {
    shelf.items.iter().map(|item| item.path.as_str()).collect()
}

fn read(value: Value) -> Shared {
    serde_json::from_value(value).unwrap()
}

#[test]
fn one_bad_entry_does_not_cost_the_others_and_is_kept_as_it_was() {
    let bad = json!({ "id": "f1", "path": 7, "note": "from later" });
    let stored = json!({ "items": [
        { "id": "f3", "path": "C:/a.txt", "addedMs": 5, "extra": true },
        bad,
        { "id": "f2" },
        { "id": "f9", "path": "c:\\A.TXT" },
        { "id": "f4", "path": "C:/b.txt", "pinned": true },
    ] });
    let shared = read(stored);
    assert_eq!(paths(&shared.lock()), ["C:/b.txt", "C:/a.txt"]);
    let again = serde_json::to_value(&shared).unwrap();
    assert_eq!(again["unread"], json!([bad, { "id": "f2" }]));
    let put = shared.lock().put(vec![found("C:/new.txt")], 9);
    assert_eq!(put.ids, ["f10"], "an id is never used twice");
    assert_eq!(serde_json::to_value(read(again)).unwrap()["unread"].as_array().unwrap().len(), 2);
}

#[test]
fn a_list_that_cannot_be_read_is_not_taken_for_an_empty_one() {
    assert!(serde_json::from_value::<Shared>(json!({ "items": "gone" })).is_err());
    assert!(serde_json::from_value::<Shared>(json!({})).is_err());
}

#[test]
fn a_known_file_moves_up_whatever_its_case_and_slashes_and_keeps_its_pin() {
    let mut shelf = shelf(&["C:/one.txt", "C:/two.txt", "C:/three.txt"]);
    let id = shelf.items[2].id.clone();
    shelf.pin(std::slice::from_ref(&id), true);
    let put = shelf.put(vec![found("C:/ONE.txt"), found("C:/one.TXT")], 10);
    assert_eq!((put.fresh, put.ids), (0, vec![id]));
    assert!(shelf.items[0].pinned);
    shelf.put(vec![found("C:/two.txt")], 11);
    assert_eq!(paths(&shelf), ["C:/ONE.txt", "C:/two.txt", "C:/three.txt"]);
}

#[test]
fn several_dropped_together_keep_their_order() {
    let mut shelf = shelf(&["C:/old.txt"]);
    shelf.put(vec![found("C:/a.txt"), found("C:/b.txt")], 5);
    assert_eq!(paths(&shelf), ["C:/a.txt", "C:/b.txt", "C:/old.txt"]);
}

#[test]
fn the_oldest_give_way_at_the_cap_and_pinned_ones_do_not_count() {
    let mut shelf = shelf(&["C:/1", "C:/2", "C:/3"]);
    shelf.rules = Rules { max: 2, ..Rules::default() };
    let first = shelf.items[2].id.clone();
    shelf.pin(&[first], true);
    assert_eq!(shelf.trim(), []);
    let put = shelf.put(vec![found("C:/4")], 9);
    assert_eq!(paths(&shelf), ["C:/1", "C:/4", "C:/3"]);
    assert_eq!(put.pushed_out.len(), 1);
    assert_eq!(put.pushed_out[0].path, "C:/2");
}

#[test]
fn cleaning_takes_the_old_and_the_missing_but_never_the_pinned_or_the_unreachable() {
    let mut shelf = shelf(&["C:/pinned", "C:/old", "C:/missing", "Z:/silent", "C:/new"]);
    let pinned = shelf.items[4].id.clone();
    shelf.pin(&[pinned], true);
    for item in &mut shelf.items {
        item.added_ms = if item.path == "C:/old" { 0 } else { 5 * DAY };
        item.state = match item.path.as_str() {
            "C:/pinned" | "C:/missing" => State::Missing,
            "Z:/silent" => State::Unreachable,
            _ => State::Present,
        };
    }
    assert!(shelf.clean(9 * DAY).is_empty(), "nothing is cleaned unless asked");
    assert_eq!(shelf.next_clean(), None);
    shelf.rules = Rules { days: 7, drops_missing: false, ..Rules::default() };
    assert_eq!(shelf.next_clean(), Some(7 * DAY + 1));
    assert_eq!(shelf.clean(7 * DAY).len(), 0);
    assert_eq!(shelf.clean(7 * DAY + 1)[0].path, "C:/old");
    shelf.rules = Rules { days: 0, drops_missing: true, ..Rules::default() };
    assert_eq!(shelf.clean(9 * DAY)[0].path, "C:/missing");
    assert_eq!(shelf.items.len(), 3);
    assert!(paths(&shelf).contains(&"Z:/silent") && paths(&shelf).contains(&"C:/pinned"));
}

#[test]
fn paths_are_kept_one_way_and_shown_the_systems_way() {
    assert_eq!(tidy("C:\\a\\b.txt").as_deref(), Some("C:/a/b.txt"));
    assert_eq!(tidy("\\\\nas\\share\\x\\").as_deref(), Some("//nas/share/x"));
    assert_eq!(tidy("/Users/me/a\\b").as_deref(), Some("/Users/me/a\\b"));
    assert_eq!(tidy("D:\\").as_deref(), Some("D:/"));
    for relative in ["a.txt", "", "C:a.txt", "../x", "é:/x"] {
        assert_eq!(tidy(relative), None, "{relative}");
    }
    assert_eq!(native("//nas/share/x"), "\\\\nas\\share\\x");
    assert_eq!(native("/Users/me/a"), "/Users/me/a");
    assert_eq!(key("C:\\A"), key("c:/a"));
    assert_eq!((parent("C:/a.txt"), parent("C:/d/a.txt"), parent("/a"), name("C:/d/a.txt")), ("C:/", "C:/d", "/", "a.txt"));
}

#[test]
fn endings_and_sizes_read_like_the_old_version() {
    assert_eq!(extension("C:/A.PNG").as_deref(), Some("png"));
    assert_eq!((extension("C:/.gitignore"), extension("C:/x.y/file"), extension("C:/file.")), (None, None, None));
    let sizes = [0, 512, 1_536, 10 * 1024, 5 * 1024 * 1024 * 1024].map(size_text);
    assert_eq!(sizes, ["0 B", "512 B", "1.5 KB", "10 KB", "5.0 GB"]);
}

#[test]
fn a_picture_turns_into_every_format_but_its_own() {
    let targets = |path: &str, folder: bool| {
        let item = Item { path: path.to_owned(), folder, ..Item::default() };
        Target::ALL.into_iter().filter(|target| target.takes(&item)).map(Target::extension).collect::<Vec<_>>()
    };
    assert_eq!(targets("C:/a.JPEG", false), ["png", "webp"]);
    assert_eq!(targets("C:/a.gif", false), ["png", "jpg", "webp"]);
    assert!(targets("C:/a.svg", false).is_empty());
    assert!(targets("C:/a.png", true).is_empty());
}

#[test]
fn renaming_trims_resets_own_name_caps_at_two_hundred_and_matches_search() {
    let mut shelf = shelf(&["C:/docs/report.pdf"]);
    let id = shelf.items[0].id.clone();
    shelf.call(&id, "  Project\\Alpha  ");
    assert_eq!(shelf.items[0].title(), "Project\\Alpha");
    assert!(shelf.items[0].matches("project/alpha"));
    assert!(shelf.items[0].matches("REPORT.PDF"));

    let huge = "x".repeat(260);
    shelf.call(&id, &huge);
    assert_eq!(shelf.items[0].label.chars().count(), 200);

    shelf.call(&id, "report.pdf");
    assert!(shelf.items[0].label.is_empty());

    assert!(tidy(&format!("C:/{}", "a".repeat(3100))).is_none());
    assert!(tidy("C:/bad\npath.txt").is_none());
    assert!(tidy("C:/bad\0path.txt").is_none());
}
