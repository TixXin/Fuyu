use clipboard_history::book::{Book, Incoming, Writes};
use clipboard_history::find::{Query, Shape, shape};
use clipboard_history::item::{Item, files_preview, head, preview};
use clipboard_history::secrets::{looks_like_secret, mask};
use clipboard_history::store::Batch;

#[test]
fn keys_cards_and_id_numbers_are_taken_for_secrets() {
    for secret in [
        "ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ012345",
        "  sk-proj0123456789abcdef  ",
        "-----BEGIN RSA PRIVATE KEY-----\nabc\n-----END RSA PRIVATE KEY-----",
        "4111 1111 1111 1111",
        "11010519491231002X",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.sig_value-here",
        "0123456789abcdef0123456789abcdef.AbCdEfGh12345678",
        "Zx9Qm2Lp7Rt4Vw8Yb3Nc6Hd1Jf5Kg0SaQq",
    ] {
        assert!(looks_like_secret(secret), "{secret}");
    }
    for plain in [
        "hello world",
        "4111 1111 1111 1112",
        "1111111111111111",
        "https://example.com/Path/With1234/Digits5678/AndUPPER",
        "/usr/local/Lib/Python3.12/site-packages/ABC123",
        "sk-short",
        "internationalization-and-localization-notes",
        "",
    ] {
        assert!(!looks_like_secret(plain), "{plain}");
    }
    assert_eq!(mask("  ghp_abcdef"), "ghp_••••••••");
}

#[test]
fn text_is_shaped_as_link_color_or_json() {
    for link in ["https://example.com/a?b=1", "http://localhost:3000", "example.com/path"] {
        assert_eq!(shape(link), Some(Shape::Link), "{link}");
    }
    for color in ["#fff", "#1A2b3C", "rgb(1, 2, 3)", "hsla(10, 20%, 30%, 0.5)"] {
        assert_eq!(shape(color), Some(Shape::Color), "{color}");
    }
    assert_eq!(shape("{\"a\": 1}"), Some(Shape::Json));
    for none in ["notes.txt", "a sentence with example.com", "#12345", "{not json}"] {
        assert_eq!(shape(none), None, "{none}");
    }
}

#[test]
fn a_rule_being_typed_is_ignored_and_an_unknown_one_is_a_word() {
    assert_eq!(Query::read("/to"), Query::default());
    assert_eq!(Query::read("/img"), Query::read("/images"));
    assert_ne!(Query::read("/nonsense"), Query::default());
}

#[test]
fn previews_are_one_line_and_cut_on_characters() {
    assert_eq!(preview("a\n\t b  "), "a b");
    let long = "字".repeat(200);
    assert_eq!(preview(&long).chars().count(), 143);
    assert_eq!(head("中文", 4), "中");
    let files = ["C:/a/one.txt".to_owned(), "C:/a/two.txt".to_owned()];
    assert_eq!(files_preview(&files), "one.txt +1");
}

fn copied(text: &str) -> Incoming {
    Incoming::Text { hash: format!("hash of {text}"), text: text.to_owned(), html: None, truncated: false, bytes: 4 }
}

#[test]
fn what_was_copied_while_the_file_was_closed_is_merged_with_what_it_held() {
    let mut book = Book::default();
    book.record(copied("same"), None, false, 5_000);
    let stored = Item {
        id: "old".to_owned(),
        hash: "hash of same".to_owned(),
        created_at: 1,
        copied_at: 1,
        favorite: true,
        note: "mine".to_owned(),
        ..Item::default()
    };
    book.load(vec![stored], None);
    assert_eq!(book.items.len(), 1);
    let kept = &book.items[0];
    assert!(kept.favorite && kept.note == "mine" && kept.created_at == 1);
    assert!(book.writes.gone.contains("old"));
}

#[test]
fn a_delete_waiting_to_be_written_is_dropped_once_the_entry_is_back() {
    let mut book = Book::default();
    let recorded = book.record(copied("text"), None, false, 5_000).unwrap();
    book.writes = Writes::default();
    book.writes.gone.insert(recorded.id.clone());
    book.writes.gone.insert("really gone".to_owned());
    assert_eq!(Batch::next(&mut book).statements.len(), 1);
}

#[test]
fn an_import_is_called_finished_only_when_nothing_else_is_being_written() {
    let mut book = Book::default();
    book.writes.upgraded = true;
    book.writes.files.push("clipboard-images/a.png".to_owned());
    book.writing = 1;
    assert!(Batch::next(&mut book).writes.is_empty() && book.writes.upgraded);
    book.writing = 0;
    let last = Batch::next(&mut book);
    assert!(last.writes.upgraded && last.statements.len() == 1 && last.writes.files.len() == 1);
    assert!(book.writes.is_empty());
}
