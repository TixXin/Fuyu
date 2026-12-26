use super::command::{Deed, Order};
use super::*;

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

fn read(given: &[&str]) -> Deed {
    Order::read(&words(given)).unwrap().deed
}

fn put_by(given: &[&str]) -> (Value, Option<Option<u64>>) {
    match read(given) {
        Deed::Put { fields, wait, .. } => (Value::Object(fields), wait),
        other => panic!("{other:?}"),
    }
}

#[test]
fn ids_progress_and_buttons_are_looked_at_before_anything_is_sent() {
    assert!(check_id("build-42.main_1").is_ok() && check_id(&"a".repeat(64)).is_ok());
    for id in ["", "../health", "a b", "好", &"a".repeat(65)] {
        assert!(check_id(id).is_err(), "{id}");
    }
    assert_eq!((read_progress("0.6"), read_progress("60%"), read_progress(" 100 % ")), (Ok(0.6), Ok(0.6), Ok(1.0)));
    for progress in ["1.2", "-0.1", "NaN", "inf", "half", ""] {
        assert!(read_progress(progress).is_err(), "{progress}");
    }
    assert_eq!(read_button(" retry = 再试一次 "), Ok(json!({ "id": "retry", "label": "再试一次" })));
    assert!(read_button("retry").is_err() && read_button("=Retry").is_err() && read_button("retry=").is_err());
    assert!(check_state("waiting").is_ok() && check_state("done").is_err());
}

#[test]
fn a_start_sends_what_was_given_under_the_name_of_the_command_line() {
    let given = ["start", "build-42", "--title", "构建 main", "--progress", "40%", "--icon", "build", "--button", "cancel=取消", "--config", "/x/local-api.json"];
    let order = Order::read(&words(&given)).unwrap();
    assert_eq!(order.settings, Some("/x/local-api.json".into()));
    assert!(matches!(&order.deed, Deed::Put { id, .. } if id == "build-42"));
    let (fields, wait) = put_by(&given);
    assert_eq!(fields, json!({ "title": "构建 main", "progress": 0.4, "icon": "build", "buttons": [{ "id": "cancel", "label": "取消" }], "source": "cli" }));
    assert_eq!(wait, None);
    let (fields, wait) = put_by(&["start", "deploy", "--title", "Deploy?", "--state", "waiting", "--source", "ci", "--button", "go=Go", "--wait-button", "--timeout", "90"]);
    assert_eq!((&fields["state"], &fields["source"], wait), (&json!("waiting"), &json!("ci"), Some(Some(90))));
}

#[test]
fn a_change_and_an_end_leave_out_what_was_not_given() {
    assert_eq!(put_by(&["update", "b", "--progress", "0.8", "--body", ""]).0, json!({ "progress": 0.8, "body": null }));
    assert_eq!(put_by(&["update", "b", "--no-buttons"]).0, json!({ "buttons": [] }));
    assert_eq!(put_by(&["end", "b"]).0, json!({ "state": "success", "progress": 1, "buttons": [] }));
    assert_eq!(put_by(&["end", "b", "--failed", "--body", "3 tests failed"]).0, json!({ "state": "failed", "body": "3 tests failed", "buttons": [] }));
    assert_eq!(read(&["end", "b", "--remove"]), Deed::Remove { id: "b".into() });
    assert_eq!(read(&["wait", "b", "--timeout", "30"]), Deed::Wait { id: "b".into(), seconds: Some(30) });
    assert_eq!(read(&["list"]), Deed::List);
}

#[test]
fn what_makes_no_sense_is_refused_with_a_reason() {
    for (given, why) in [
        (vec!["start", "x"], "activity start needs --title"),
        (vec!["start", "x", "--title", "T", "--wait-button"], "--wait-button needs at least one --button id=Label"),
        (vec!["start", "x", "--title", "T", "--timeout", "5"], "--timeout without --wait-button does not go with activity start"),
        (vec!["update", "x", "--wait-button"], "--wait-button goes with activity start; use fuyu activity wait"),
        (vec!["end", "x", "--state", "running"], "activity end takes --failed or --state success|failed"),
        (vec!["end", "x", "--remove", "--title", "T"], "--remove with other options does not go with activity end"),
        (vec!["wait", "x", "--title", "T"], "this option does not go with activity wait"),
        (vec!["list", "--failed"], "options does not go with activity list"),
        (vec!["start", "x", "--title", "T", "--colour", "red"], "unknown option --colour for activity start"),
        (vec!["start", "x", "--title"], "--title needs a value"),
        (vec!["wait", "x", "--timeout", "0"], "--timeout \"0\" must be a whole number of seconds"),
        (vec!["stop", "x"], "unknown activity command stop"),
        (vec!["wait"], "activity wait needs an id"),
    ] {
        assert_eq!(Order::read(&words(&given)), Err(why.to_owned()));
    }
}

#[test]
fn an_outcome_that_is_not_known_is_not_taken_for_one() {
    assert_eq!(outcome(&json!({ "event": "pressed", "button": "retry" })), Ok(Outcome::Pressed("retry".into())));
    assert_eq!(outcome(&json!({ "event": "ended", "state": "failed" })), Ok(Outcome::Ended("failed".into())));
    assert_eq!(outcome(&json!({ "event": "timeout" })), Ok(Outcome::TimedOut(String::new())));
    assert!(outcome(&json!({ "event": "odd" })).is_err());
}
