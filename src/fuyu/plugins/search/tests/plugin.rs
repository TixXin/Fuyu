use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_plugins::commands::{Command, CommandsV1, FakeCommands, Plugin as Installed};
use fuyu_contracts_search::source::{
    Action, Answer, Asked, Asks, Found, Item, Items, Ran, Source, Who,
};
use fuyu_plugin::api::{BoxFuture, Caller, Contract, Inbound, Outbound, PROTOCOL, Start, UserAct, raw};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{Action as Doing, IconSource};
use fuyu_plugin::{Failure, Node, Plugin, Runtime, Surface};
use fuyu_system_base::blob::BlobV1;
use fuyu_system_base::timer::TimerV1;
use fuyu_system_data::db::{Changes, DbV1, FakeDb, Page, Value};
use fuyu_system_data::text::{Spelling, Text, TextV1, Texts};
use fuyu_system_desktop::apps::{AppsV1, FakeApps, Installed as App, Source as From};
use fuyu_system_image::image::{ImageV1, Made};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use search::{Act, INPUT, LIST, Search};
use serde::Serialize;

const MANIFEST: &str = include_str!("../Cargo.toml");
const NOTES: &str = "@fuyu/notes";
const FILES: &str = "@fuyu/files";

#[derive(Default)]
struct Spells(Mutex<Vec<String>>);

impl Text for Spells {
    fn pinyin(&self, _: Caller, request: Texts) -> BoxFuture<'_, Result<Vec<Spelling>, Failure>> {
        let spell = |text: &String| match text.as_str() {
            "音乐" => Spelling { full: "yinyue".into(), initials: "yy".into() },
            "周报" => Spelling { full: "zhoubao".into(), initials: "zb".into() },
            "打开笔记" => Spelling { full: "dakaibiji".into(), initials: "dkbj".into() },
            _ => Spelling::default(),
        };
        let all = request.texts.iter().map(spell).collect();
        self.0.lock().expect("asked").extend(request.texts);
        Box::pin(std::future::ready(Ok(all)))
    }

    fn simplify(&self, _: Caller, request: Texts) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        Box::pin(std::future::ready(Ok(request.texts)))
    }
}

#[derive(Default)]
struct World {
    db: Arc<FakeDb>,
    text: Arc<Spells>,
    commands: Arc<FakeCommands>,
    apps: Arc<FakeApps>,
    island: Arc<FakeIsland>,
    shell: Arc<FakeShellIntegration>,
    calls: u64,
}

fn page() -> Surface {
    Surface::page("main")
}

fn command(plugin: &str, id: &str, title: &str) -> Command {
    Command { plugin: plugin.into(), id: id.into(), title: title.into(), plugin_title: "笔记".into(), ..Command::default() }
}

fn source(id: &str, asks: Option<Asks>) -> Source {
    Source { id: id.into(), title: "笔记".into(), icon: "notebook".into(), asks, ..Source::default() }
}

impl World {
    fn fake(&self) -> Fake<Search> {
        self.start("zh-CN")
    }

    fn start(&self, locale: &str) -> Fake<Search> {
        self.services().serve::<DbV1>(self.db.clone()).locale(locale).start()
    }

    fn without_a_file(&self) -> Fake<Search> {
        self.services().start()
    }

    fn services(&self) -> Fake<Search> {
        Fake::new()
            .manifest(MANIFEST)
            .serve::<TextV1>(self.text.clone())
            .serve::<CommandsV1>(self.commands.clone())
            .serve::<AppsV1>(self.apps.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
    }

    fn call(&mut self, fake: &mut Fake<Search>, plugin: &str, method: &str, body: &impl Serialize) {
        self.calls += 1;
        fake.send(Inbound::Call {
            id: 1_000_000 + self.calls,
            service: "search.source/v1".into(),
            method: method.into(),
            body: raw(body).expect("json"),
            caller: vec![plugin.into()],
        });
    }

    fn notes(&mut self, fake: &mut Fake<Search>) {
        self.call(fake, NOTES, "register", &source("notes", None));
        let items = vec![Item::new("n1", "周报"), Item { subtitle: "昨天".into(), ..Item::new("n2", "Budget") }];
        self.call(fake, NOTES, "put", &Items { source: "notes".into(), mark: "1".into(), items });
    }

    fn files(&mut self, fake: &mut Fake<Search>) {
        self.call(fake, FILES, "register", &source("files", Some(Asks::default())));
    }

    fn answer(&mut self, fake: &mut Fake<Search>, query: u64, items: Vec<Found>) {
        self.call(fake, FILES, "answer", &Answer { query, source: "files".into(), items, problem: None });
    }

    fn reopened(&self) -> Self {
        self.reopened_with(|_| {})
    }

    fn reopened_with(&self, change: impl FnOnce(&mut Vec<Vec<Value>>)) -> Self {
        let mut next = Self { calls: self.calls, commands: self.commands.clone(), apps: self.apps.clone(), ..Self::default() };
        let (mut mine, mut sources, mut items) = (Vec::new(), Vec::new(), Vec::new());
        for statement in self.db.ran() {
            let table = |name: &str| statement.sql.starts_with(&format!("INSERT OR REPLACE INTO {name} "));
            if table("mine") {
                mine.push(statement.params);
            } else if table("sources") {
                sources.retain(|known: &Vec<Value>| known[0] != statement.params[0]);
                sources.push(statement.params);
            } else if table("items") {
                let [source, Value::Text(rows)] = &statement.params[..] else { panic!("two parameters") };
                let rows: Vec<(i64, String, String)> = serde_json::from_str(rows).expect("rows");
                items.extend(rows.into_iter().map(|(at, _, body)| vec![source.clone(), Value::Integer(at), Value::Text(body)]));
            }
        }
        change(&mut items);
        next.db = Arc::default();
        mine.push(vec![Value::Text("schema".into()), Value::Text(search::store::VERSION.into())]);
        for rows in [mine, sources, items] {
            next.db.answer(Page { columns: Vec::new(), rows });
        }
        next
    }
}

fn ring(fake: &mut Fake<Search>, millis: u64) -> usize {
    let waits = fake.calls().iter().filter(|call| call.service == TimerV1::NAME && call.body["millis"] == millis);
    let waits: Vec<u64> = waits.map(|call| call.id).collect();
    for id in &waits {
        fake.reply(*id, &());
    }
    waits.len()
}

fn titles(fake: &mut Fake<Search>) -> Vec<String> {
    let rows = fake.rows(&page(), LIST, 0, 60);
    rows.iter().map(|row| row.title.iter().map(|span| span.text.as_str()).collect()).collect()
}

fn results(fake: &mut Fake<Search>) -> Vec<String> {
    let titles = titles(fake);
    titles.into_iter().filter(|title| !title.starts_with("网页搜索")).collect()
}

fn says(fake: &mut Fake<Search>, words: &str) -> bool {
    fake.texts(&page()).iter().any(|text| text.contains(words))
}

fn asked(fake: &Fake<Search>) -> u64 {
    fake.plugin().screen.question.expect("a question is open")
}

fn waits_for_run(fake: &Fake<Search>) -> u64 {
    let book = search::book::lock(&fake.plugin().book);
    *book.runs.keys().next().expect("something is run")
}

#[test]
fn both_languages_say_the_same_things() {
    assert_texts(Search::TEXT);
}

#[test]
fn a_list_is_found_at_once_by_its_title_and_its_pinyin() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    assert!(says(&mut fake, "输入几个字开始搜"));
    world.notes(&mut fake);
    fake.type_into(&page(), INPUT, "zb");
    assert_eq!(titles(&mut fake), ["周报", "网页搜索「zb」"]);
    fake.type_into(&page(), INPUT, "budg");
    assert_eq!(results(&mut fake), ["Budget"]);
    fake.type_into(&page(), INPUT, "nothing");
    assert!(results(&mut fake).is_empty());
    assert!(says(&mut fake, "没有找到「nothing」"));
    assert_eq!(*world.text.0.lock().expect("asked"), ["周报"]);
    assert!(fake.calls().is_empty());
}

#[test]
fn sources_are_asked_after_a_pause_and_a_new_letter_drops_the_question_before() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    world.notes(&mut fake);
    world.files(&mut fake);
    fake.type_into(&page(), INPUT, "b");
    let first = asked(&fake);
    fake.type_into(&page(), INPUT, "bu");
    let second = asked(&fake);
    assert_eq!(ring(&mut fake, 80), 2);
    assert_eq!(ring(&mut fake, 800), 1);
    fake.type_into(&page(), INPUT, "bud");
    let third = asked(&fake);
    ring(&mut fake, 80);
    let found = |id: &str| vec![Found::new(Item::new(id, id), 0.95)];
    world.answer(&mut fake, first, found("first"));
    world.answer(&mut fake, second, found("second"));
    assert_eq!(results(&mut fake), ["Budget"]);
    world.answer(&mut fake, third, found("budget.xlsx"));
    assert_eq!(results(&mut fake), ["budget.xlsx", "Budget"]);
    assert_eq!(ring(&mut fake, 800), 1);
    assert_eq!(search::book::lock(&fake.plugin().book).questions.len(), 1);
}

#[test]
fn nothing_is_called_missing_before_everybody_answered_or_ran_out_of_time() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    world.files(&mut fake);
    fake.type_into(&page(), INPUT, "report");
    assert!(says(&mut fake, "还在找"));
    ring(&mut fake, 80);
    let question = asked(&fake);
    assert!(!says(&mut fake, "没有找到"));
    ring(&mut fake, 800);
    assert!(says(&mut fake, "没有找到「report」"));
    world.answer(&mut fake, question, vec![Found::new(Item::new("late", "report"), 1.0)]);
    assert!(results(&mut fake).is_empty());
}

#[test]
fn a_picked_row_is_run_by_its_source_and_the_island_folds() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    world.notes(&mut fake);
    fake.type_into(&page(), INPUT, "budget");
    let row = fake.rows(&page(), LIST, 0, 1).remove(0).id;
    fake.tap(&page(), &row);
    let run = waits_for_run(&fake);
    world.call(&mut fake, FILES, "ran", &Ran { run, ..Ran::default() });
    assert!(world.island.asked().is_empty(), "another plugin cannot answer for it");
    world.call(&mut fake, NOTES, "ran", &Ran { run, ..Ran::default() });
    assert_eq!(world.island.asked(), [None]);
    assert_eq!(fake.plugin().screen.text, "");
    assert_eq!(titles(&mut fake), ["Budget"]);
}

#[test]
fn a_run_that_fails_says_why_and_stays() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    world.notes(&mut fake);
    for (problem, words) in [(Some("文件被占用"), "没能执行：文件被占用"), (None, "没能执行：等了 10 秒没有回应")] {
        fake.submit(&page(), INPUT, "budget");
        match problem {
            Some(problem) => {
                let ran = Ran { run: waits_for_run(&fake), problem: Some(problem.into()), ..Ran::default() };
                world.call(&mut fake, NOTES, "ran", &ran);
            }
            None => assert!(ring(&mut fake, 10_000) > 0),
        }
        assert!(says(&mut fake, words), "{words}");
    }
    assert!(world.island.asked().is_empty());
    assert_eq!(results(&mut fake), ["Budget"]);
}

#[test]
fn a_source_can_have_its_page_shown_or_keep_search_open() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    world.notes(&mut fake);
    fake.submit(&page(), INPUT, "budget");
    let ran = Ran { run: waits_for_run(&fake), message: "已复制".into(), ..Ran::default() };
    world.call(&mut fake, NOTES, "ran", &ran);
    assert!(says(&mut fake, "已复制"));
    fake.submit(&page(), INPUT, "budget");
    let ran = Ran { run: waits_for_run(&fake), page: "main".into(), ..Ran::default() };
    world.call(&mut fake, NOTES, "ran", &ran);
    assert_eq!(world.island.asked(), [Some("@fuyu/notes/main".to_owned())]);
}

#[test]
fn commands_and_programs_are_found_and_started() {
    let world = World::default();
    let selects = Command { takes_selection: true, ..command(NOTES, "quote", "打开引用") };
    let opens = Command { opens_island: true, key: Some("Ctrl+N".into()), ..command(NOTES, "open", "打开笔记") };
    world.commands.set_commands(vec![opens, selects, command("@fuyu/search", "open", "统一搜索"), command(NOTES, "sync", "Sync")]);
    let path = r"C:\Start\Paint.lnk";
    let app = App { name: "画图".into(), path: path.into(), folder: "附件".into(), source: From::StartMenu, aliases: vec!["Paint".into()] };
    world.apps.set_installed(vec![app]);
    let mut fake = world.fake();
    fake.show(&page());
    fake.type_into(&page(), INPUT, "dkbj");
    assert_eq!(results(&mut fake), ["打开笔记"]);
    assert!(says(&mut fake, "笔记 · Ctrl+N"));
    fake.submit(&page(), INPUT, "dkbj");
    assert_eq!(world.commands.ran().len(), 1);
    assert!(world.island.asked().is_empty(), "the command opens the island by itself");
    fake.submit(&page(), INPUT, "paint");
    assert_eq!(world.apps.launched(), [path]);
    assert_eq!(world.island.asked(), [None]);
    fake.submit(&page(), INPUT, "sync");
    assert_eq!(world.island.asked(), [None, None]);
    fake.type_into(&page(), INPUT, "统一搜索");
    assert!(results(&mut fake).is_empty());
}

#[test]
fn pins_and_uses_are_there_after_a_restart_without_spelling_again() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    world.notes(&mut fake);
    fake.type_into(&page(), INPUT, "zb");
    fake.click(&page(), "固定到快捷栏");
    fake.submit(&page(), INPUT, "budget");
    let run = waits_for_run(&fake);
    world.call(&mut fake, NOTES, "ran", &Ran { run, ..Ran::default() });
    assert_eq!(fake.stop(), serde_json::json!({}));

    let mut world = world.reopened();
    let mut fake = world.fake();
    fake.show(&page());
    assert_eq!(titles(&mut fake), ["Budget"]);
    assert!(says(&mut fake, "快捷固定"));
    fake.type_into(&page(), INPUT, "zhoubao");
    assert_eq!(results(&mut fake), ["周报"]);
    assert!(world.text.0.lock().expect("asked").is_empty());
    fake.click(&page(), "清空");
    fake.click(&page(), "周报");
    let run = waits_for_run(&fake);
    world.call(&mut fake, NOTES, "ran", &Ran { run, ..Ran::default() });
    assert_eq!(world.island.asked(), [None]);
}

#[test]
fn pinyin_kept_by_an_older_version_is_worked_out_again_once() {
    let text = |text: &str| Value::Text(text.into());
    let kept = |version: &str| {
        let world = World::default();
        let source = serde_json::to_string(&source("notes", None)).expect("json");
        let item = r#"{"item":{"id":"m","title":"音乐"},"spelled":[["yinle","yl"]]}"#;
        let mine = vec![vec![text("schema"), text(version)]];
        let sources = vec![vec![Value::Integer(7), text(NOTES), text("1"), text(&source)]];
        for rows in [mine, sources, vec![vec![Value::Integer(7), Value::Integer(0), text(item)]]] {
            world.db.answer(Page { columns: Vec::new(), rows });
        }
        world
    };
    let find = |world: &World, wanted: &str| {
        let mut fake = world.fake();
        fake.show(&page());
        fake.type_into(&page(), INPUT, wanted);
        results(&mut fake)
    };
    let old = kept("1");
    assert_eq!(find(&old, "yinyue"), ["音乐"]);
    assert_eq!(*old.text.0.lock().expect("asked"), ["音乐"]);
    let wrote = old.db.ran();
    let at = |part: &str| wrote.iter().position(|one| format!("{:?}", one.params).contains(part)).expect("written");
    assert!(at("yinyue") < at("schema"), "the version is written after the pinyin");
    assert!(!wrote.iter().any(|one| format!("{:?}", one.params).contains("yinle")));
    assert_eq!(wrote[at("schema")].params, [text("schema"), text(search::store::VERSION)]);
    assert!(find(&kept("1"), "yinle").is_empty());
    let new = kept(search::store::VERSION);
    assert_eq!(find(&new, "yinyue"), Vec::<String>::new());
    assert!(new.text.0.lock().expect("asked").is_empty());
}

#[test]
fn a_plugin_that_is_turned_off_takes_its_results_along() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    world.notes(&mut fake);
    fake.type_into(&page(), INPUT, "budget");
    let told = |on| vec![Installed { id: NOTES.into(), title: "笔记".into(), on }];
    world.commands.set_plugins(told(false));
    fake.emit(CommandsV1::changed(), &());
    assert!(results(&mut fake).is_empty());
    world.commands.set_plugins(told(true));
    fake.emit(CommandsV1::changed(), &());
    assert_eq!(results(&mut fake), ["Budget"]);
}

#[test]
fn a_plugin_that_is_removed_takes_its_answers_and_its_kept_list_along() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    world.notes(&mut fake);
    world.files(&mut fake);
    fake.type_into(&page(), INPUT, "budg");
    ring(&mut fake, 80);
    let question = asked(&fake);
    world.answer(&mut fake, question, vec![Found::new(Item::new("x", "budget.xlsx"), 0.95)]);
    assert_eq!(results(&mut fake), ["budget.xlsx", "Budget"]);
    let left = |id: &str| Installed { id: id.into(), title: String::new(), on: true };
    world.commands.set_plugins(vec![left(NOTES)]);
    fake.emit(CommandsV1::changed(), &());
    assert_eq!(results(&mut fake), ["Budget"]);
    let deleted = |world: &World| world.db.ran().iter().filter(|one| one.sql.starts_with("DELETE FROM sources")).count();
    let before = deleted(&world);
    world.commands.set_plugins(vec![left("@fuyu/other")]);
    fake.emit(CommandsV1::changed(), &());
    assert!(results(&mut fake).is_empty());
    assert_eq!(deleted(&world), before + 1);
    let kept = search::book::lock(&fake.plugin().book).sources.iter().all(|kept| search::own::is_own(&kept.who));
    assert!(kept);
}

#[test]
fn the_last_resorts_can_be_changed_and_restored() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    world.notes(&mut fake);
    fake.type_into(&page(), INPUT, "budget");
    let row = fake.rows(&page(), LIST, 0, 1).remove(0).id;
    fake.pick_row(&page(), LIST, &[&row], "加入兜底项");
    assert!(says(&mut fake, "已将「Budget」加入兜底搜索"));
    fake.type_into(&page(), INPUT, "天气 今天");
    assert_eq!(titles(&mut fake), ["网页搜索「天气 今天」", "Budget"]);
    for title in ["builtin:web".to_owned(), fake.rows(&page(), LIST, 1, 2).remove(0).id] {
        fake.pick_row(&page(), LIST, &[&title], "移出兜底项");
    }
    fake.type_into(&page(), INPUT, "天气");
    assert!(titles(&mut fake).is_empty());
    fake.click(&page(), "恢复默认兜底项");
    fake.submit(&page(), INPUT, "天气");
    assert_eq!(world.shell.opened(), ["https://www.bing.com/search?q=%E5%A4%A9%E6%B0%94"]);
    assert_eq!(world.island.asked(), [None]);
}

#[test]
fn the_shortcut_folds_search_when_it_is_already_there() {
    let world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    fake.command("open");
    assert!(world.island.asked().is_empty(), "the island has just opened for this very command");
    fake.pass(1_000);
    fake.command("open");
    assert_eq!(world.island.asked(), [None]);
    fake.hide(&page());
    fake.pass(1_000);
    fake.command("open");
    assert_eq!(world.island.asked(), [None]);
}

fn programs(world: &World, names: impl IntoIterator<Item = String>) {
    let app = |name: String| App {
        path: format!("C:/Start/{name}.lnk"),
        name,
        folder: String::new(),
        source: From::StartMenu,
        aliases: Vec::new(),
    };
    world.apps.set_installed(names.into_iter().map(app).collect());
}

fn wanted_icons(fake: &Fake<Search>) -> Vec<(u64, String)> {
    let asked = fake.calls().iter().filter(|call| call.service == ImageV1::NAME);
    asked.map(|call| (call.id, call.body["path"].as_str().expect("a path").to_owned())).collect()
}

fn released(fake: &Fake<Search>) -> Vec<u64> {
    let gone = fake.calls().iter().filter(|call| call.service == BlobV1::NAME && call.method == "release");
    gone.map(|call| call.body["id"].as_u64().expect("an id")).collect()
}

fn hand_over(fake: &mut Fake<Search>, call: u64, blob: u64) {
    fake.reply(call, &Made { blob: Some(blob), ..Made::default() });
}

fn drawn_icons(fake: &mut Fake<Search>) -> Vec<Option<String>> {
    let rows = fake.rows(&page(), LIST, 0, 60);
    let lead = |row: fuyu_plugin::Row| match row.lead.as_deref() {
        Some(Node::Image(made)) => Some(made.asset.clone()),
        _ => None,
    };
    rows.into_iter().map(lead).collect()
}

#[test]
fn icons_are_asked_for_the_rows_that_are_seen_once_the_keys_rest() {
    let world = World::default();
    programs(&world, (0..30).map(|at| format!("Paint {at:02}")).chain(["Other".to_owned()]));
    let mut fake = world.fake();
    fake.show(&page());
    fake.type_into(&page(), INPUT, "pai");
    fake.type_into(&page(), INPUT, "paint");
    let seen = results(&mut fake);
    assert_eq!(seen.len(), 8);
    assert!(wanted_icons(&fake).is_empty(), "the words come first");
    ring(&mut fake, 80);
    let mut asked = Vec::new();
    for blob in 1..=8 {
        let open = wanted_icons(&fake);
        assert_eq!(open.len(), 1);
        let (call, path) = open.first().cloned().expect("another icon is asked for");
        hand_over(&mut fake, call, blob);
        asked.push(path);
    }
    assert!(wanted_icons(&fake).is_empty());
    let paths: Vec<String> = seen.iter().map(|name| format!("C:/Start/{name}.lnk")).collect();
    assert_eq!(asked, paths);
    fake.type_into(&page(), INPUT, "paint 0");
    ring(&mut fake, 80);
    let again: Vec<String> = wanted_icons(&fake).into_iter().map(|(_, path)| path).collect();
    assert!(again.iter().all(|path| !asked.contains(path)), "{again:?}");
}

#[test]
fn an_icon_that_comes_late_changes_nothing_but_the_icon() {
    let world = World::default();
    programs(&world, ["Paint".to_owned(), "Painter".to_owned()]);
    let mut fake = world.fake();
    fake.show(&page());
    fake.type_into(&page(), INPUT, "pain");
    ring(&mut fake, 80);
    let ids = |fake: &mut Fake<Search>| fake.rows(&page(), LIST, 0, 9).into_iter().map(|row| row.id).collect::<Vec<_>>();
    let before = ids(&mut fake);
    assert_eq!(drawn_icons(&mut fake), [None, None, None]);
    let first = wanted_icons(&fake)[0].0;
    hand_over(&mut fake, first, 6);
    assert_eq!(drawn_icons(&mut fake), [Some("blob:6".into()), None, None]);
    let second = wanted_icons(&fake)[0].0;
    fake.type_into(&page(), INPUT, "painter");
    assert_eq!(drawn_icons(&mut fake), [None, None]);
    hand_over(&mut fake, second, 7);
    assert_eq!(drawn_icons(&mut fake), [Some("blob:7".into()), None]);
    fake.type_into(&page(), INPUT, "pain");
    assert_eq!(ids(&mut fake), before);
    assert_eq!(drawn_icons(&mut fake), [Some("blob:6".into()), Some("blob:7".into()), None]);
    assert!(wanted_icons(&fake).is_empty() && released(&fake).is_empty());
}

#[test]
fn an_icon_that_cannot_be_had_is_asked_for_once_until_the_programs_change() {
    let world = World::default();
    programs(&world, ["Paint".to_owned()]);
    let mut fake = world.fake();
    fake.show(&page());
    let find = |fake: &mut Fake<Search>, text: &str| {
        fake.type_into(&page(), INPUT, text);
        ring(fake, 80);
        wanted_icons(fake)
    };
    let asked = find(&mut fake, "paint");
    fake.fail(asked[0].0, Failure::NOT_FOUND, "gone");
    assert_eq!(drawn_icons(&mut fake), [None, None]);
    assert!(find(&mut fake, "pain").is_empty());
    fake.emit(AppsV1::changed(), &());
    let asked = wanted_icons(&fake);
    assert_eq!(asked.len(), 1);
    fake.emit(AppsV1::changed(), &());
    let newer = wanted_icons(&fake).into_iter().find(|(call, _)| *call != asked[0].0).expect("asked again");
    hand_over(&mut fake, asked[0].0, 3);
    assert_eq!(released(&fake), [3], "an icon from before the change is let go");
    assert_eq!(drawn_icons(&mut fake), [None, None]);
    hand_over(&mut fake, newer.0, 4);
    assert_eq!(drawn_icons(&mut fake), [Some("blob:4".into()), None]);
    fake.stop();
    assert_eq!(released(&fake), [3, 4]);
}

#[test]
fn an_item_can_have_actions_of_its_own() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    let action = |id: &str, title: &str| Action { id: id.into(), title: title.into(), icon: "copy".into() };
    world.call(&mut fake, NOTES, "register", &Source { actions: vec![action("copy", "复制全文")], ..source("notes", None) });
    let items = vec![Item::new("a", "alpha"), Item { actions: vec![action("bin", "删掉")], ..Item::new("b", "beta") }];
    world.call(&mut fake, NOTES, "put", &Items { source: "notes".into(), mark: String::new(), items });
    fake.type_into(&page(), INPUT, "alpha");
    let row = fake.rows(&page(), LIST, 0, 1).remove(0);
    let labels: Vec<String> = row.menu.expect("a menu").groups[0].items.iter().map(|item| item.label.clone()).collect();
    assert_eq!(labels, ["执行", "复制全文"]);
    fake.pick_row(&page(), LIST, &[&row.id], "复制全文");
    let who = search::book::lock(&fake.plugin().book).runs.values().next().map(|(who, _)| who.clone());
    assert_eq!(who, Some(Who::new(NOTES, "notes")));
}

fn slot_icons(fake: &mut Fake<Search>) -> Vec<Option<IconSource>> {
    fn collect(node: &serde_json::Value, found: &mut Vec<Option<IconSource>>) {
        if node["shortcut"].as_str().is_some_and(|key| key.starts_with("Alt+")) {
            found.push(serde_json::from_value(node["icon"].clone()).expect("an icon"));
        }
        let inside: Vec<_> = match node {
            serde_json::Value::Array(all) => all.iter().collect(),
            serde_json::Value::Object(all) => all.values().collect(),
            _ => Vec::new(),
        };
        inside.into_iter().for_each(|one| collect(one, found));
    }
    let mut found = Vec::new();
    collect(&serde_json::to_value(fake.render(&page())).expect("json"), &mut found);
    found
}

#[test]
fn a_pinned_program_shows_its_own_icon_and_the_common_one_until_then() {
    let mut world = World::default();
    programs(&world, ["Paint".to_owned(), "Notes".to_owned()]);
    let mut fake = world.fake();
    fake.show(&page());
    world.notes(&mut fake);
    for text in ["paint", "notes", "budget"] {
        fake.type_into(&page(), INPUT, text);
        fake.click(&page(), "固定到快捷栏");
    }
    fake.click(&page(), "清空");
    let common = || Some(IconSource::Name("app-window".into()));
    let note = || Some(IconSource::Name("notebook".into()));
    assert_eq!(slot_icons(&mut fake), [common(), common(), note()]);
    ring(&mut fake, 80);
    let (call, path) = wanted_icons(&fake).remove(0);
    assert_eq!(path, "C:/Start/Paint.lnk");
    hand_over(&mut fake, call, 6);
    let (call, path) = wanted_icons(&fake).remove(0);
    assert_eq!(path, "C:/Start/Notes.lnk");
    fake.fail(call, Failure::NOT_FOUND, "gone");
    assert!(wanted_icons(&fake).is_empty());
    let own = Some(IconSource::Asset("blob:6".into()));
    assert_eq!(slot_icons(&mut fake), [own, common(), note()]);
}

#[test]
fn a_file_that_cannot_be_opened_is_told_and_search_goes_on() {
    let mut world = World::default();
    let mut fake = world.without_a_file();
    fake.show(&page());
    assert!(says(&mut fake, "正在打开…"));
    let open = fake.calls().iter().find(|call| call.service == DbV1::NAME).map(|call| call.id);
    fake.fail(open.expect("the file is opened"), "io", "locked");
    assert!(says(&mut fake, "搜索的数据文件打不开"));
    world.notes(&mut fake);
    fake.type_into(&page(), INPUT, "budget");
    assert_eq!(results(&mut fake), ["Budget"]);
    fake.click(&page(), "固定到快捷栏");
    assert!(search::book::lock(&fake.plugin().book).writes.is_empty(), "nothing waits for a file that is not there");
}

#[test]
fn what_could_not_be_saved_is_told_and_the_lists_are_asked_for_again() {
    let mut world = World::default();
    let mut fake = world.without_a_file();
    fake.show(&page());
    search::book::lock(&fake.plugin().book).loaded = true;
    search::book::lock(&fake.plugin().book).db = Some(1);
    world.notes(&mut fake);
    let mark = |fake: &Fake<Search>| search::book::lock(&fake.plugin().book).sources[0].mark.clone();
    assert_eq!(mark(&fake), "1");
    let mut written = Vec::new();
    for failed in [true, false, false, false] {
        let call = fake.calls().iter().find(|call| call.service == DbV1::NAME && call.method == "transaction");
        let Some((id, body)) = call.map(|call| (call.id, call.body.to_string())) else { break };
        written.push(body);
        if failed {
            fake.fail(id, "io", "the disk is full");
        } else {
            fake.reply(id, &Vec::<Changes>::new());
        }
    }
    assert!(says(&mut fake, "没存下来"));
    assert!(written.last().is_some_and(|last| last.contains("SET mark = ''")), "{written:?}");
    assert_eq!(mark(&fake), "");
}

#[test]
fn a_source_that_fails_leaves_the_others_alone() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    world.notes(&mut fake);
    world.files(&mut fake);
    fake.type_into(&page(), INPUT, "budget");
    let query = asked(&fake);
    ring(&mut fake, 80);
    let answer = Answer { query, source: "files".into(), items: Vec::new(), problem: Some("no network".into()) };
    world.call(&mut fake, FILES, "answer", &answer);
    assert_eq!(results(&mut fake), ["Budget"]);
    assert!(!says(&mut fake, "还在找"));
}

#[test]
fn every_state_reads_well_in_both_languages_and_in_a_narrow_window() {
    for locale in LOCALES {
        let mut world = World::default();
        programs(&world, (0..12).map(|at| format!("{} {at:02}", "A very long program name ".repeat(8))));
        let mut fake = world.start(locale);
        fake.audit(&page());
        fake.show(&page());
        world.files(&mut fake);
        fake.type_into(&page(), INPUT, "long");
        fake.audit(&page());
        let rows: Vec<String> = fake.rows(&page(), LIST, 0, 8).into_iter().map(|row| row.id).collect();
        let (pin, fall) = if locale == "en" { ("Pin to quick bar", "Add to fallbacks") } else { ("固定到快捷栏", "加入兜底项") };
        for row in &rows {
            fake.pick_row(&page(), LIST, &[row], pin);
        }
        fake.pick_row(&page(), LIST, &[&rows[0]], fall);
        fake.audit(&page());
        fake.type_into(&page(), INPUT, &"nothing like this ".repeat(40));
        fake.audit(&page());
        fake.type_into(&page(), INPUT, "");
        fake.audit(&page());
    }
}

fn begin() -> Start {
    Start {
        id: 1,
        protocol: PROTOCOL,
        settings: BTreeMap::new(),
        state: None,
        locale: "zh-CN".into(),
        utc_offset_min: 0,
        data_dir: String::new(),
        system: "windows".into(),
    }
}

#[test]
fn a_source_is_told_when_its_answer_is_no_longer_wanted() {
    let mut runtime = Runtime::<Search>::default();
    let mut turn = |message: Inbound| runtime.turn(vec![Ok(message)]);
    let asked = |out: &[Outbound]| -> Vec<Asked> {
        let told = out.iter().filter_map(|message| match message {
            Outbound::Publish { body, .. } => serde_json::from_str(body.get()).ok(),
            _ => None,
        });
        told.collect()
    };
    let waits = |out: &[Outbound]| {
        out.iter().find_map(|message| match message {
            Outbound::Call { id, service, .. } if service == TimerV1::NAME => Some(*id),
            _ => None,
        })
    };
    let out = turn(Inbound::Start(Box::new(begin())));
    let open = out.iter().find_map(|message| match message {
        Outbound::Call { id, service, .. } if service == DbV1::NAME => Some(*id),
        _ => None,
    });
    turn(Inbound::Failed { id: open.expect("the file is opened"), failure: Failure::new("io", "locked") });
    let register = raw(&source("files", Some(Asks::default()))).expect("json");
    turn(Inbound::Call { id: 7, service: "search.source/v1".into(), method: "register".into(), body: register, caller: vec![FILES.into()] });
    let typed = |text: &str| Inbound::Act {
        seq: 0,
        surface: page(),
        act: UserAct { action: Doing::of(&Act::Typed), list: None, row: None, value: Some(text.into()) },
    };
    turn(Inbound::Visible { surface: page(), visible: true });
    let pause = waits(&turn(typed("a"))).expect("a pause");
    let out = turn(Inbound::Done { id: pause, body: raw(&()).expect("json") });
    let [Asked::Look(look)] = &asked(&out)[..] else { panic!("nobody was asked") };
    let out = turn(typed("ab"));
    assert!(matches!(&asked(&out)[..], [Asked::Stop(stop)] if stop.query == look.query));
}

#[test]
fn a_second_press_waits_for_the_first_one() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    world.notes(&mut fake);
    fake.submit(&page(), INPUT, "budget");
    fake.submit(&page(), INPUT, "budget");
    assert_eq!(search::book::lock(&fake.plugin().book).runs.len(), 1);
    let ran = Ran { run: waits_for_run(&fake), keep_open: true, ..Ran::default() };
    world.call(&mut fake, NOTES, "ran", &ran);
    assert_eq!(fake.plugin().screen.text, "budget", "it asked to stay open");
    assert!(world.island.asked().is_empty());
    fake.submit(&page(), INPUT, "budget");
    assert_eq!(search::book::lock(&fake.plugin().book).runs.len(), 1);
}

#[test]
fn a_kept_list_with_a_line_that_cannot_be_read_is_asked_for_again() {
    let mut world = World::default();
    let mut fake = world.fake();
    fake.show(&page());
    world.notes(&mut fake);
    for (broken, mark) in [(false, "1"), (true, "")] {
        let world = world.reopened_with(|items| {
            if broken {
                items[0][2] = Value::Text("{".into());
            }
        });
        let fake = world.fake();
        let book = search::book::lock(&fake.plugin().book);
        let kept = book.find(&Who::new(NOTES, "notes")).expect("the list");
        assert_eq!((kept.mark.as_str(), kept.entries.len()), (mark, 2 - usize::from(broken)));
    }
}

#[test]
fn the_quick_bar_says_its_keys_for_the_system() {
    for (system, key) in [("windows", "Alt+1"), ("macos", "Ctrl+1")] {
        let mut world = World::default();
        let mut fake = world.services().serve::<DbV1>(world.db.clone()).system(system).start();
        fake.show(&page());
        world.notes(&mut fake);
        fake.type_into(&page(), INPUT, "budget");
        fake.click(&page(), "固定到快捷栏");
        fake.click(&page(), "清空");
        let tree = serde_json::to_string(&fake.render(&page())).expect("json");
        assert!(tree.contains(&format!("\"shortcut\":\"{key}\"")), "{system}");
    }
}
