use fuyu_api::{decode, encode};
use fuyu_contracts_planner::todos::{Listing, Priority, Todo};

#[test]
fn old_and_future_priorities_round_trip_without_losing_the_rest_of_a_day() {
    let listing: Listing = decode(br#"{"todos":[
        {"id":"a","priority":"high"},
        {"id":"b","priority":"urgent","title":"keep"},
        {"id":"broken","priority":23},
        {"id":"c","title":"legacy"}
    ]}"#).unwrap();
    assert_eq!(listing.todos.len(), 3);
    assert_eq!(listing.todos[0].priority, Some(Priority::High));
    let future = &listing.todos[1];
    assert_eq!(future.title, "keep");
    assert!(matches!(&future.priority, Some(Priority::Unknown(raw)) if raw == "urgent"));
    let json: fuyu_api::Json = decode(&encode(future).unwrap()).unwrap();
    assert_eq!(json["priority"], "urgent");
    assert_eq!(listing.todos[2].priority, None);
}

#[test]
fn build_with_only_required_fields_and_set_optional_fields_by_name() {
    let todo = Todo::new("id".into(), "work".into()).with_note(Some("note".into()));
    assert_eq!(todo.id, "id");
    assert_eq!(todo.note.as_deref(), Some("note"));
    assert!(!todo.completed);
}
