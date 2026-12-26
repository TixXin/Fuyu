use clipboard_history::History;
use clipboard_history::book::lock;
use fuyu_plugin::api::{Contract, Failure, Inbound, raw};
use fuyu_plugin::Plugin;
use fuyu_plugin::fake::Fake;
use fuyu_system_data::db::{Changes, DbV1, Opened, Page, Value};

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

fn woken() -> Fake<History> {
    Fake::<History>::new().manifest(MANIFEST).start()
}

fn paused(fake: &Fake<History>) -> bool {
    lock(&fake.plugin().book).paused(i64::try_from(fake.now()).unwrap())
}

fn kept_paused(sql: &str) -> Vec<Vec<Value>> {
    if sql.contains("pausedUntil") { vec![vec![Value::Text(i64::MAX.to_string())]] } else { Vec::new() }
}

#[test]
fn the_first_press_after_a_rest_turns_recording_back_on() {
    let mut fake = woken();
    fake.command("pause");
    read_the_file(&mut fake, kept_paused);
    assert!(!paused(&fake));
    fake.command("pause");
    assert!(paused(&fake));
}

#[test]
fn every_press_before_the_file_is_read_counts() {
    let mut fake = woken();
    fake.command("pause");
    read_the_file(&mut fake, |_| Vec::new());
    assert!(paused(&fake));
    let mut fake = woken();
    fake.command("pause");
    fake.command("pause");
    read_the_file(&mut fake, kept_paused);
    assert!(paused(&fake));
}

#[test]
fn a_press_still_pauses_when_the_file_cannot_be_read() {
    let mut fake = woken();
    fake.command("pause");
    refuse_the_file(&mut fake);
    assert!(paused(&fake));
}
