mod common;

use std::sync::Arc;

use common::{World, page, printed, rows};
use file_search::FileSearch;
use fuyu_contracts_search::source::{Asked, FakeSources, Look, Run, SearchSourceV1, Stop, Who};
use fuyu_plugin::fake::Fake;
use fuyu_system_machine::process::Output;
use serde_json::{Value, json};

const ME: &str = "@fuyu/file-search";

fn call_of(fake: &Fake<FileSearch>, service: &str, method: &str) -> Option<u64> {
    fake.calls().iter().find(|call| call.service == service && call.method == method).map(|call| call.id)
}

fn runs(fake: &Fake<FileSearch>) -> Vec<Vec<String>> {
    let pending = fake.calls().iter().filter(|call| call.method == "run");
    pending.map(|call| serde_json::from_value::<Vec<String>>(call.body["args"].clone()).unwrap_or_default()).collect()
}

fn answer(fake: &mut Fake<FileSearch>, output: &Output) {
    let id = call_of(fake, "process/v1", "run").expect("a pending run");
    fake.reply(id, output);
}

fn no_path(fake: &mut Fake<FileSearch>) {
    let id = call_of(fake, "process/v1", "which").expect("a pending which");
    fake.reply(id, &Value::Null);
}

#[test]
fn a_new_letter_cancels_the_run_before_it() {
    let world = World::windows();
    let mut fake = world.without_process().start();
    fake.show(&page());
    fake.type_into(&page(), "q", "abc");
    no_path(&mut fake);
    assert_eq!(runs(&fake).len(), 1);
    fake.type_into(&page(), "q", "abcd");
    no_path(&mut fake);
    let pending = runs(&fake);
    assert_eq!(pending.len(), 1, "{pending:?}");
    assert_eq!(pending[0][4], "abcd");
    fake.hide(&page());
    assert!(runs(&fake).is_empty());
}

#[test]
fn a_row_of_the_search_before_cannot_be_opened() {
    let world = World::windows();
    world.file("C:/w/rep.txt");
    let mut fake = world.without_process().start();
    fake.show(&page());
    fake.type_into(&page(), "q", "rep");
    no_path(&mut fake);
    answer(&mut fake, &printed(&["C:\\w\\rep.txt"]));
    fake.type_into(&page(), "q", "repo");
    assert_eq!(rows(&mut fake), ["C:/w/rep.txt"]);
    fake.tap(&page(), "C:/w/rep.txt");
    assert!(world.shell.opened().is_empty());
    answer(&mut fake, &printed(&["C:\\w\\rep.txt"]));
    fake.tap(&page(), "C:/w/rep.txt");
    assert_eq!(world.shell.opened(), ["C:/w/rep.txt"]);
}

#[test]
fn a_run_that_takes_too_long_is_said() {
    let world = World::windows();
    let mut fake = world.without_process().start();
    fake.show(&page());
    fake.type_into(&page(), "q", "a");
    no_path(&mut fake);
    let id = call_of(&fake, "process/v1", "run").expect("a pending run");
    fake.fail(id, "timeout", "took too long");
    assert!(fake.texts(&page()).join("\n").contains("搜索太久没有结果"));
}

#[test]
fn a_program_is_shown_in_its_folder_and_not_run() {
    let world = World::windows();
    world.file("C:/w/setup.exe");
    world.es(&["C:\\w\\setup.exe"]);
    let mut fake = world.without_shell().start();
    fake.show(&page());
    fake.type_into(&page(), "q", "setup");
    fake.tap(&page(), "C:/w/setup.exe");
    let open = call_of(&fake, "shell-integration/v1", "open").expect("an open");
    fake.fail(open, "invalid", "it would run a program");
    let reveal = fake.calls().iter().find(|call| call.method == "reveal").expect("a reveal");
    assert_eq!(reveal.body, json!({ "paths": ["C:/w/setup.exe"] }));
    let id = reveal.id;
    fake.reply(id, &());
    assert!(fake.texts(&page()).join("\n").contains("浮屿不直接运行它"));
    assert_eq!(world.process.runs().len(), 1);
}

#[test]
fn a_file_that_went_away_is_said_and_leaves_the_list() {
    let world = World::windows();
    world.file("C:/w/a.txt");
    world.es(&["C:\\w\\a.txt"]);
    let mut fake = world.without_shell().start();
    fake.show(&page());
    fake.type_into(&page(), "q", "a");
    fake.tap(&page(), "C:/w/a.txt");
    let open = call_of(&fake, "shell-integration/v1", "open").expect("an open");
    fake.fail(open, "not-found", "it is not there");
    assert!(rows(&mut fake).is_empty());
    assert!(fake.texts(&page()).join("\n").contains("这个文件已经不在了。"));
}

fn sources() -> (World, Arc<FakeSources>) {
    (World::windows(), Arc::new(FakeSources::default()))
}

fn look(query: u64, text: &str) -> Asked {
    let who = vec![Who { plugin: ME.into(), source: "files".into() }];
    Asked::Look(Look { query, text: text.into(), who })
}

fn run(item: &str) -> Run {
    Run { run: 9, plugin: ME.into(), source: "files".into(), item: item.into(), ..Run::default() }
}

#[test]
fn the_search_box_asks_and_gets_six_files_with_their_scores() {
    let (world, search) = sources();
    let names = ["report.pdf", "report-old.pdf", "my report.txt", "a.txt", "b.txt", "c.txt", "d.txt"];
    for name in names {
        world.file(&format!("C:/W/{name}"));
    }
    let lines: Vec<String> = names.iter().map(|name| format!("C:\\W\\{name}")).collect();
    world.es(&lines.iter().map(String::as_str).collect::<Vec<_>>());
    let mut fake = world.fake().serve::<SearchSourceV1>(search.clone()).start();
    let source = search.sources().pop().expect("a source");
    assert_eq!((source.id.as_str(), source.keyword.as_str(), source.order), ("files", "f", 70));
    assert_eq!(source.asks.map(|asks| asks.min_chars), Some(2));
    fake.emit(SearchSourceV1::asked(), &look(4, "report"));
    let answer = search.answers().pop().expect("an answer");
    assert_eq!((answer.query, answer.items.len()), (4, 6));
    let scores: Vec<f32> = answer.items.iter().take(3).map(|found| found.score).collect();
    assert_eq!(scores, [0.85, 0.7, 0.5]);
    let first = &answer.items[0].item;
    assert_eq!((first.id.as_str(), first.title.as_str(), first.subtitle.as_str()), ("C:/W/report.pdf", "report.pdf", "C:\\W"));
    assert_eq!((first.icon.as_str(), first.same_as.as_str()), ("file:pdf", "c:/w/report.pdf"));
    assert_eq!(world.process.runs()[0].args[1], "7");
    assert!(world.timer.waits().contains(&150));
    fake.emit(SearchSourceV1::run(), &run(&first.id));
    assert_eq!(world.shell.opened(), ["C:/W/report.pdf"]);
    assert_eq!(search.ran().pop().map(|ran| (ran.run, ran.problem)), Some((9, None)));
}

#[test]
fn a_search_that_is_no_longer_wanted_stops_its_run() {
    let (world, search) = sources();
    let mut fake = world.without_process().serve::<SearchSourceV1>(search.clone()).start();
    fake.emit(SearchSourceV1::asked(), &look(1, "ab"));
    no_path(&mut fake);
    assert_eq!(runs(&fake).len(), 1);
    fake.emit(SearchSourceV1::asked(), &Asked::Stop(Stop::default()));
    assert!(runs(&fake).is_empty());
    assert!(search.answers().is_empty());
}

#[test]
fn a_very_long_path_can_be_run_after_a_restart() {
    let (world, search) = sources();
    let long = format!("C:/{}/a.txt", "深".repeat(220));
    world.file(&long);
    world.es(&[&long.replace('/', "\\")]);
    let mut fake = world.fake().serve::<SearchSourceV1>(search.clone()).start();
    fake.emit(SearchSourceV1::asked(), &look(1, "a.txt"));
    let id = search.answers().pop().expect("an answer").items[0].item.id.clone();
    assert!(id.len() <= 200);
    let state = fake.stop();
    let mut fake = world.fake().serve::<SearchSourceV1>(search.clone()).state(state).start();
    fake.emit(SearchSourceV1::run(), &run(&id));
    assert_eq!(world.shell.opened(), [long]);
    fake.emit(SearchSourceV1::run(), &run("long:0000000000000000"));
    assert!(search.ran().pop().is_some_and(|ran| ran.problem.is_some()));
}

#[test]
fn an_answer_is_empty_when_everything_is_missing() {
    let world = World::bare();
    let search = Arc::new(FakeSources::default());
    let mut fake = world.fake().serve::<SearchSourceV1>(search.clone()).start();
    fake.emit(SearchSourceV1::asked(), &look(2, "ab"));
    let answer = search.answers().pop().expect("an answer");
    assert!(answer.items.is_empty() && answer.problem.is_none());
    assert_eq!(world.process.runs().pop().map(|run| run.program), Some("es.exe".to_owned()));
}
