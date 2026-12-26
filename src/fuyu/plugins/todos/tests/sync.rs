use fuyu_contracts_sync::data::{Entry, UNKNOWN_AT};
use serde_json::{Value, json};
use todos::book::{Book, New};
use todos::repeat::Marks;
use todos::settings::Rules;
use todos::synced::{pages, write};

const NOW: i64 = 1_800_000_000_000;

fn entry(id: &str, value: Value) -> Entry {
    Entry::new().with_id(id.to_owned()).with_at_ms(UNKNOWN_AT).with_deleted(value.is_null()).with_value(value)
}

#[test]
fn what_another_computer_wrote_is_kept_once_and_a_removal_is_said() {
    let (rules, marks) = (Rules::default(), Marks::default());
    let mut book = Book { today: "2027-01-15".into(), ..Book::default() };
    let added = New { title: "Mine".into(), ..New::default() };
    let mine = book.add(added, &rules, &marks, NOW).unwrap();
    let theirs = json!({
        "title": "Theirs",
        "completed": true,
        "priority": "high",
        "note": "milk",
        "focusMinutes": 25,
    });
    let entries = [entry("t-b", theirs.clone())];
    write(&mut book, &entries, &rules, &marks, NOW);
    write(&mut book, &entries, &rules, &marks, NOW);

    let said = pages(&book, 1).remove(0).entries;
    assert_eq!(said.len(), 2);
    let kept = said.iter().find(|one| one.id == "t-b").unwrap();
    for field in ["title", "completed", "priority", "note", "focusMinutes"] {
        assert_eq!(kept.value[field], theirs[field], "{field}");
    }

    book.remove(&mine);
    write(&mut book, &[entry("t-b", Value::Null)], &rules, &marks, NOW);
    write(&mut book, &entries, &rules, &marks, NOW);

    let said = pages(&book, 2).remove(0).entries;
    assert!(said.iter().all(|one| one.deleted), "{said:?}");
    assert!(said.iter().any(|one| one.id == "t-b"));
    assert!(said.iter().any(|one| one.id == mine));
}
