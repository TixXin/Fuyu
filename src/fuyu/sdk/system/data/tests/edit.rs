use std::{
    future::Future,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use fuyu_api::{Caller, Failure};
use fuyu_system_data::fs::{
    At, Edit, FakeFs, Fs, Lasts, Step,
    owed::{After, Owed},
};
use serde_json::json;

fn now<T>(future: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
    let mut context = Context::from_waker(Waker::noop());
    match pin!(future).poll(&mut context) {
        Poll::Ready(answer) => answer,
        Poll::Pending => panic!("the fake answers at once"),
    }
}

fn keys(path: &str) -> Vec<String> {
    path.split('.').map(str::to_owned).collect()
}

fn hooks() -> Step {
    Step::CutItems {
        under: keys("hooks"),
        words: "/h/fuyu".into(),
    }
}

fn edit(content: &str, undo: Vec<Step>) -> Edit {
    Edit {
        path: "/c/settings.json".into(),
        content: content.into(),
        undo,
        lasts: Lasts::UntilOff,
        from: None,
    }
}

const OURS: &str = r#"{"a":1,"hooks":{"Stop":[{"hooks":[{"command":"/h/fuyu stop"}]}]}}"#;

fn write(text: &str) -> After {
    After::Write(text.into())
}

#[test]
fn an_untouched_file_comes_back_byte_for_byte() {
    let before = "{\n    \"a\" : 1\n}";
    let owed = Owed::after(None, Some(before), false, &edit(OURS, vec![hooks()])).unwrap();
    assert_eq!(owed.undo(OURS).unwrap(), write(before));
    assert_eq!(owed.undo(before).unwrap(), After::Leave);
}

#[test]
fn what_the_user_changed_in_between_stays() {
    let owed = Owed::after(None, Some(r#"{"a":1}"#), false, &edit(OURS, vec![hooks()])).unwrap();
    let changed = OURS.replace("\"a\":1", "\"a\":2, // two\n\"b\":3");
    let After::Write(text) = owed.undo(&changed).unwrap() else {
        panic!("it is written");
    };
    assert!(text.contains("\"a\":2, // two\n\"b\":3") && !text.contains("fuyu"));
    let commented = OURS.replace("\"a\":1", "\"a\":1 /* mine */");
    assert!(matches!(owed.undo(&commented).unwrap(), After::Write(text) if text.contains("mine")));
    assert!(owed.undo("{ broken").is_err());
}

const OLD: &str = r#"{"hooks":{"Stop":[{"hooks":[{"command":"old"},{"command":"say"}]}]}}"#;
const TAKEN: &str = r#"{"hooks":{"Stop":[{"hooks":[{"command":"say"}]},{"hooks":[{"command":"/h/fuyu stop"}]}]}}"#;

fn taking_over() -> Vec<Step> {
    let item = json!({ "hooks": [{ "command": "old" }] });
    vec![hooks(), Step::PutItem { under: keys("hooks.Stop"), item }]
}

#[test]
fn what_was_taken_comes_back_in_its_own_place_while_the_file_is_as_we_wrote_it() {
    let owed = Owed::after(None, Some(OLD), false, &edit(TAKEN, taking_over())).unwrap();
    assert_eq!(owed.undo(TAKEN).unwrap(), write(OLD));
    let changed = TAKEN.replace("say", "said");
    assert!(matches!(owed.undo(&changed).unwrap(), After::Write(text) if text.contains("said")));
}

#[test]
fn an_old_copy_is_not_written_back_once_someone_else_has_written_the_file() {
    let owed = Owed::after(None, Some(OLD), false, &edit(TAKEN, taking_over())).unwrap();
    let theirs = TAKEN.replace("say", "said");
    let owed = Owed::after(Some(owed), Some(&theirs), false, &edit(&theirs, taking_over())).unwrap();
    assert!(matches!(owed.undo(&theirs).unwrap(), After::Write(text) if text.contains("said")));
}

#[test]
fn a_copy_that_already_held_ours_is_not_written_back() {
    let before = TAKEN.replace("say", "mine");
    let owed = Owed::after(None, Some(&before), false, &edit(TAKEN, taking_over())).unwrap();
    assert!(matches!(owed.undo(TAKEN).unwrap(), After::Write(text) if !text.contains("fuyu")));
}

#[test]
fn a_file_made_for_the_edit_goes_away_again() {
    let bare = OURS.replace("\"a\":1,", "");
    let owed = Owed::after(None, None, true, &edit(&bare, vec![hooks()])).unwrap();
    assert_eq!(owed.undo(&bare).unwrap(), After::Remove { folder: true });
    assert_eq!(owed.undo(OURS).unwrap(), write(r#"{"a":1}"#));
}

#[test]
fn a_key_gets_its_old_value_unless_the_user_changed_it() {
    let put = || {
        vec![
            Step::PutKey { at: keys("s.fuyu") },
            Step::PutKey { at: keys("b") },
        ]
    };
    let new = r#"{"b":2,"s":{"fuyu":{"x":1}}}"#;
    let owed = Owed::after(None, Some(r#"{"b":1}"#), false, &edit(new, put())).unwrap();
    assert_eq!(owed.undo(new).unwrap(), write(r#"{"b":1}"#));
    let After::Write(left) = owed.undo(r#"{"b":5,"s":{"fuyu":{"x":1}}}"#).unwrap() else {
        panic!("it is written");
    };
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&left).unwrap(),
        json!({ "b": 5 })
    );
}

#[test]
fn a_second_edit_keeps_what_the_first_one_remembered() {
    let old = json!({ "hooks": [{ "command": "old" }] });
    let first = vec![
        hooks(),
        Step::PutItem {
            under: keys("hooks.Stop"),
            item: old.clone(),
        },
    ];
    let before = json!({ "a": 1, "hooks": { "Stop": [old] } }).to_string();
    let owed = Owed::after(None, Some(&before), false, &edit(OURS, first)).unwrap();
    let owed = Owed::after(Some(owed), Some(OURS), false, &edit(OURS, vec![hooks()])).unwrap();
    assert_eq!(owed.undo(OURS).unwrap(), write(&before));
}

#[test]
fn a_second_edit_does_not_claim_a_key_the_user_changed_in_between() {
    let first_steps = vec![
        Step::PutKey { at: keys("a") },
        Step::PutKey { at: keys("s.fuyu") },
    ];
    let owed = Owed::after(
        None,
        Some(r#"{"a":1}"#),
        false,
        &edit(r#"{"a":2,"s":{"fuyu":1}}"#, first_steps.clone()),
    )
    .unwrap();
    let user_changed = r#"{"a":5,"s":{"fuyu":1}}"#;
    let second_text = r#"{"a":5,"s":{"fuyu":2}}"#;
    let without_key = Owed::after(
        Some(owed.clone()),
        Some(user_changed),
        false,
        &edit(second_text, vec![Step::PutKey { at: keys("s.fuyu") }]),
    )
    .unwrap();
    let with_key = Owed::after(
        Some(owed),
        Some(user_changed),
        false,
        &edit(second_text, first_steps),
    )
    .unwrap();
    for after_second in [without_key, with_key] {
        let After::Write(left) = after_second.undo(second_text).unwrap() else {
            panic!("the file is written");
        };
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&left).unwrap(),
            json!({ "a": 5 })
        );
    }
}

#[test]
fn an_edit_that_cannot_be_undone_is_refused() {
    let half = vec![Step::CutBlock {
        begin: "# a".into(),
        end: "# b".into(),
    }];
    assert!(Owed::after(None, None, false, &edit("# a\nx\n", half)).is_err());
    assert!(Owed::after(None, None, false, &edit("{}", vec![])).is_err());
    assert!(Owed::after(None, None, false, &edit("no json", vec![hooks()])).is_err());
}

#[test]
fn the_fake_undoes_edits_like_fuyu_does() {
    let fs = FakeFs::default();
    let me = || Caller::of(&Arc::from("a"));
    let at = || At {
        path: "/c/settings.json".into(),
    };
    now(fs.edit(me(), edit(OURS, vec![hooks()]))).unwrap();
    assert!(now(fs.undo(me(), at())).unwrap());
    assert!(!now(fs.undo(me(), at())).unwrap());
    let left = |fs: &FakeFs| String::from_utf8(fs.file("/c/settings.json").unwrap()).unwrap();
    assert_eq!(left(&fs), r#"{"a":1}"#);
    now(fs.edit(me(), edit(OURS, vec![hooks()]))).unwrap();
    fs.turned_off("b").unwrap();
    assert_eq!(left(&fs), OURS);
    fs.turned_off("a").unwrap();
    assert_eq!(left(&fs), r#"{"a":1}"#);
}

#[test]
fn replaced_lines_of_a_text_file_go_back_to_its_end() {
    let before = "model = \"x\"\n\n[hooks]\nold = \"one\"\n";
    let after = "model = \"x\"\n\n# a\nnew = 1\n# b\n";
    let steps = vec![
        Step::CutBlock {
            begin: "# a".into(),
            end: "# b".into(),
        },
        Step::PutText {
            text: "[hooks]\nold = \"one\"\n".into(),
        },
    ];
    let owed = Owed::after(None, Some(before), false, &edit(after, steps)).unwrap();
    let After::Write(left) = owed.undo(&after.replace('\n', "\r\n")).unwrap() else {
        panic!("the file is written back");
    };
    assert_eq!(left, before);
    let again = format!("{after}{}", "[hooks]\nold = \"one\"\n");
    let After::Write(left) = owed.undo(&again).unwrap() else {
        panic!("the block is still cut");
    };
    assert_eq!(left.matches("old = ").count(), 1, "{left:?}");
}

#[test]
fn tables_another_program_added_inside_a_block_stay_when_it_is_cut() {
    let steps = vec![Step::CutBlock { begin: "# BEGIN".into(), end: "# END".into() }];
    let wrote = "a = 1\n# BEGIN\n[ours]\nx = 1\n# END\n";
    let owed = Owed::after(None, Some("a = 1\n"), false, &edit(wrote, steps)).unwrap();
    let grown = "a = 1\n# BEGIN\n[ours]\nx = 1\n[theirs]\ny = 2\n# END\n";
    let After::Write(left) = owed.undo(grown).unwrap() else {
        panic!("the file is written");
    };
    assert_eq!(left, "a = 1\n[theirs]\ny = 2\n");
}
