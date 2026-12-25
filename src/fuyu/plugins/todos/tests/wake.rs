use fuyu_contracts_planner::todos::TodosV1;
use fuyu_plugin::api::{Contract, Failure, Inbound, raw};
use fuyu_plugin::Plugin;
use fuyu_plugin::fake::Fake;
use fuyu_system_data::db::{Changes, DbV1, Opened, Page, Value};
use serde_json::{Value as Json, json};
use todos::{Todos, lock};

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

fn titles(fake: &Fake<Todos>) -> Vec<String> {
    lock(&fake.plugin().core).book.live.iter().map(|todo| todo.title.clone()).collect()
}

#[test]
fn a_todo_sent_by_another_plugin_waits_for_the_file() {
    let mut fake = Fake::<Todos>::new().manifest(MANIFEST).start();
    call(&mut fake, TodosV1::NAME, "add", &json!({ "title": "from outside" }));
    read_the_file(&mut fake, |_| Vec::new());
    assert_eq!(titles(&fake), ["from outside"]);
}

#[test]
fn a_todo_is_not_kept_waiting_by_a_file_that_cannot_be_read() {
    let mut fake = Fake::<Todos>::new().manifest(MANIFEST).start();
    call(&mut fake, TodosV1::NAME, "add", &json!({ "title": "lost" }));
    refuse_the_file(&mut fake);
    assert!(!lock(&fake.plugin().core).reading);
    assert!(titles(&fake).is_empty());
}
