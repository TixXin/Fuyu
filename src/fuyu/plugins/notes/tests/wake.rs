use std::sync::Arc;

use fuyu_contracts_planner::notes::NotesV1;
use fuyu_plugin::api::{Contract, Failure, Inbound, raw};
use fuyu_plugin::Plugin;
use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{FakeTimer, Now, TimerV1};
use fuyu_system_data::db::{Changes, DbV1, Opened, Page, Value};
use notes::Notes;
use notes::book::lock;
use serde_json::{Value as Json, json};

const MANIFEST: &str = include_str!("../Cargo.toml");

fn read_the_file<P: Plugin>(fake: &mut Fake<P>, rows: impl Fn(&str) -> Vec<Vec<Value>>) {
    while let Some(call) = fake.calls().iter().find(|call| call.service == DbV1::NAME).cloned() {
        match call.method.as_str() {
            "open" => fake.reply(call.id, &Opened { db: 1, set_aside: None }),
            "query" => {
                let page = Page { columns: Vec::new(), rows: rows(call.body["sql"].as_str().unwrap()) };
                fake.send(Inbound::Part { id: call.id, body: raw(&page).unwrap() });
                fake.reply(call.id, &());
            }
            "transaction" => {
                let count = call.body["statements"].as_array().unwrap().len();
                fake.reply(call.id, &vec![Changes { changes: 1, last_insert_rowid: 1 }; count]);
            }
            _ => fake.reply(call.id, &Changes { changes: 1, last_insert_rowid: 1 }),
        }
    }
}

fn refuse_the_file<P: Plugin>(fake: &mut Fake<P>) {
    let open = fake.calls().iter().find(|call| call.service == DbV1::NAME).map(|call| call.id).unwrap();
    fake.fail(open, Failure::NOT_READY, "the disk said no");
}

fn call<P: Plugin>(fake: &mut Fake<P>, service: &str, method: &str, body: &Json) {
    let (service, method, body) = (service.to_owned(), method.to_owned(), raw(body).unwrap());
    fake.send(Inbound::Call { id: 9_000, service, method, body, caller: vec!["@someone/else".to_owned()] });
}

fn woken() -> Fake<Notes> {
    let timer = Arc::new(FakeTimer::default());
    let fake = Fake::<Notes>::new().manifest(MANIFEST).serve::<TimerV1>(timer.clone()).start();
    timer.set_now(Now { unix_ms: i64::try_from(fake.now()).unwrap(), utc_offset_minutes: 480 });
    fake
}

fn contents(fake: &Fake<Notes>) -> Vec<String> {
    lock(&fake.plugin().book).notes.iter().map(|note| note.content.clone()).collect()
}

#[test]
fn the_first_press_after_a_rest_opens_the_note_of_the_day() {
    let mut fake = woken();
    fake.command("today");
    assert!(fake.plugin().open.is_none());
    read_the_file(&mut fake, |_| Vec::new());
    assert!(fake.plugin().open.as_ref().is_some_and(|open| open.daily.is_some()));
}

#[test]
fn the_last_of_two_early_presses_counts() {
    let mut fake = woken();
    fake.command("today");
    fake.command("open");
    read_the_file(&mut fake, |_| Vec::new());
    assert!(fake.plugin().open.is_none());
}

#[test]
fn a_line_sent_by_another_plugin_waits_for_the_file() {
    let mut fake = woken();
    call(&mut fake, NotesV1::NAME, "set", &json!({ "append": "from outside" }));
    read_the_file(&mut fake, |_| Vec::new());
    assert_eq!(contents(&fake), ["from outside"]);
}

#[test]
fn nothing_waits_for_a_file_that_cannot_be_read() {
    let mut fake = woken();
    fake.command("today");
    call(&mut fake, NotesV1::NAME, "set", &json!({ "append": "lost" }));
    refuse_the_file(&mut fake);
    fake.send(Inbound::Settings { values: Default::default() });
    assert!(fake.plugin().open.is_none() && contents(&fake).is_empty());
}
