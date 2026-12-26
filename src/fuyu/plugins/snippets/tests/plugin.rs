use fuyu_contracts_sync::data::{Asked, Entry, LINKS, SNIPPETS, Since, SyncDataV1, Write};
use fuyu_contracts_clipboard::snippets::SnippetsV1;
use fuyu_contracts_search::source::{Run, SearchSourceV1};
use fuyu_plugin::api::{Contract, Inbound, raw};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::Plugin;
use std::sync::atomic::Ordering;
use fuyu_system_input::clipboard::{Change, ClipboardV1, Content, Data, Kind};
use serde_json::{Value, json};
use snippets::{Act, LINK_LIST, PHRASE_LIST, Snippets};

#[allow(dead_code)]
mod support;
use support::*;

fn copied(world: &World) -> Option<String> {
    match world.clipboard.content().text {
        Some(Data::Inline(text)) => Some(text),
        _ => None,
    }
}

fn shown(fake: &mut Fake<Snippets>) -> String {
    fake.texts(&main_page()).join("\n")
}

fn call(fake: &mut Fake<Snippets>, method: &str, body: serde_json::Value) {
    fake.send(Inbound::Call {
        id: 9_000,
        service: SnippetsV1::NAME.to_owned(),
        method: method.to_owned(),
        body: raw(&body).unwrap(),
        caller: vec!["@someone/else".to_owned()],
    });
}

#[test]
fn both_languages_say_the_same_things() {
    assert_texts(Snippets::TEXT);
}

#[test]
fn a_saved_text_is_named_listed_and_still_there_after_a_restart() {
    let world = World::new();
    let mut fake = world.start();
    assert!(shown(&mut fake).contains("还没有保存常用语。"));
    add_phrase(&mut fake, 1, "周报", "{date} 周报");
    add_phrase(&mut fake, 2, "  ", "\n  第一行  \n第二行");
    assert_eq!(phrases(&mut fake), ["周报", "第一行"]);
    assert_eq!(world.search.items("phrases").len(), 2);
    let (_, mut again) = world.restarted();
    assert_eq!(phrases(&mut again), ["周报", "第一行"]);
}

#[test]
fn choosing_a_text_copies_it_filled_in() {
    let world = World::new();
    world.clipboard.copy(Content::text("剪"), false);
    let mut fake = world.start();
    add_phrase(&mut fake, 1, "a", "{date} {time} {weekday} <{clipboard}>");
    let id = ids(&mut fake, PHRASE_LIST).remove(0);
    fake.tap(&main_page(), &id);
    assert_eq!(copied(&world).as_deref(), Some("2027-01-15 16:00 周五 <剪>"));
    assert!(shown(&mut fake).contains("已复制"));
}

#[test]
fn a_text_can_be_searched_changed_and_deleted() {
    let world = World::new();
    let mut fake = world.start();
    add_phrase(&mut fake, 1, "地址", "某某路 1 号");
    add_phrase(&mut fake, 2, "签名", "祝好");
    fake.type_into(&main_page(), "search", "路");
    assert_eq!(phrases(&mut fake), ["地址"]);
    fake.type_into(&main_page(), "search", "没有的");
    assert!(shown(&mut fake).contains("没有匹配的常用语"));
    fake.type_into(&main_page(), "search", "");
    fake.click(&main_page(), "修改「签名」");
    fake.type_into(&main_page(), "text-3", "此致");
    fake.click(&main_page(), "保存");
    assert!(world.kept().values().any(|value| value.contains("此致")));
    fake.click(&main_page(), "删除「地址」");
    assert_eq!(phrases(&mut fake), ["签名"]);
    assert!(world.kept().keys().any(|key| key.starts_with("xp:")));
    assert_eq!(world.search.items("phrases").len(), 1);
    let (_, mut again) = world.restarted();
    assert_eq!(phrases(&mut again), ["签名"]);
}

#[test]
fn a_blank_text_is_refused_and_no_more_than_a_hundred_are_kept() {
    let world = World::new();
    let mut fake = world.start();
    add_phrase(&mut fake, 1, "只有名字", " \n ");
    assert!(shown(&mut fake).contains("常用语要写点内容"));
    fake.click(&main_page(), "取消");
    for number in 0..101 {
        call(&mut fake, "save", json!({ "title": "", "text": format!("第 {number} 条") }));
    }
    assert_eq!(phrases(&mut fake).len(), 100);
    fake.click(&main_page(), "新建常用语");
    fake.type_into(&main_page(), "text-2", "多一条");
    fake.click(&main_page(), "保存");
    assert!(shown(&mut fake).contains("最多 100 条常用语"));
}

#[test]
fn a_copied_link_is_offered_and_bookmarked_with_one_press() {
    let mut world = World::new();
    let mut fake = world.start();
    world.copy(&mut fake, text_change(" Example.org/a "));
    let offer = fake.banner("link").expect("an offer");
    assert_eq!((offer.title.as_str(), offer.body.as_str(), offer.ttl_ms), ("复制了链接", "example.org › a", 6_000));
    fake.click(&banner(), "收藏");
    assert_eq!(fake.banner("link").expect("an answer").title, "已加入书签");
    show_links(&mut fake);
    assert_eq!(titles(&mut fake, LINK_LIST), ["example.org › a"]);
    assert_eq!(world.search.items("links")[0].subtitle, "https://example.org/a");
    world.copy(&mut fake, text_change("https://example.org/a"));
    let again = fake.banner("link").expect("a note");
    assert_eq!((again.title.as_str(), again.buttons.len()), ("已在书签里", 0));
    let (_, mut next) = world.restarted();
    show_links(&mut next);
    assert_eq!(titles(&mut next, LINK_LIST), ["example.org › a"]);
}

#[test]
fn nothing_is_offered_for_what_should_not_be() {
    let mut world = World::new();
    let mut fake = world.start();
    let link = text_change("https://a.com");
    world.copy(&mut fake, Change { private: true, ..link.clone() });
    world.copy(&mut fake, Change { written_by: Some("fuyu".to_owned()), ..link.clone() });
    world.copy(&mut fake, text_change("not a link"));
    world.copy(&mut fake, Change { kinds: vec![Kind::Files], ..Change::default() });
    let old = Change { seq: 100, at_ms: i64::try_from(fake.now()).unwrap() - 120_000, ..link.clone() };
    fake.emit(ClipboardV1::watch(), &old);
    assert!(fake.banner("link").is_none());
    fake.change_settings([("notice".to_owned(), json!(false))].into());
    world.seq = 200;
    world.copy(&mut fake, link);
    assert!(fake.banner("link").is_none());
}

#[test]
fn the_rules_for_sites_come_from_the_settings() {
    let mut world = World::new();
    let mut fake = world.fake().setting("blockedSites", json!(["a.com, b.com"])).setting("matching", "web").start();
    world.copy(&mut fake, text_change("https://x.b.com"));
    world.copy(&mut fake, text_change("c.com/x"));
    assert!(fake.banner("link").is_none());
    world.copy(&mut fake, text_change("https://c.com/x"));
    assert!(fake.banner("link").is_some());
}

#[test]
fn a_copied_picture_is_let_go_of() {
    let mut world = World::new();
    let id = world.blob.put("test-plugin", vec![1, 2, 3]);
    let mut fake = world.start();
    world.copy(&mut fake, blob_change(id));
    let mut size = fuyu_system_base::blob::Blob::size(
        &*world.blob,
        fuyu_plugin::api::Caller::of(&std::sync::Arc::from("test-plugin")),
        fuyu_system_base::blob::Id { id },
    );
    let waker = std::task::Waker::noop();
    let answer = size.as_mut().poll(&mut std::task::Context::from_waker(waker));
    assert!(matches!(answer, std::task::Poll::Ready(Err(_))));
}

#[test]
fn bookmarks_open_move_and_go() {
    let mut world = World::new();
    let mut fake = world.start();
    for url in ["https://a.com", "https://b.com", "https://c.com"] {
        bookmark(&mut world, &mut fake, url);
    }
    show_links(&mut fake);
    assert_eq!(titles(&mut fake, LINK_LIST), ["c.com", "b.com", "a.com"]);
    let ids = links(&mut fake);
    fake.tap(&main_page(), &ids[1]);
    assert_eq!(world.shell.opened(), ["https://b.com/"]);
    fake.move_row(&main_page(), LINK_LIST, &ids[0], "", None);
    assert_eq!(titles(&mut fake, LINK_LIST), ["b.com", "a.com", "c.com"]);
    fake.move_row(&main_page(), LINK_LIST, &ids[0], "", Some(ids[1].as_str()));
    assert_eq!(titles(&mut fake, LINK_LIST), ["c.com", "b.com", "a.com"]);
    act(&mut fake, &Act::Remove(ids[1].clone()), None);
    assert_eq!(titles(&mut fake, LINK_LIST), ["c.com", "a.com"]);
    let (_, mut again) = world.restarted();
    show_links(&mut again);
    assert_eq!(titles(&mut again, LINK_LIST), ["c.com", "a.com"]);
}

#[test]
fn bookmarks_are_written_to_downloads_and_read_back() {
    let mut world = World::new();
    let mut fake = world.start();
    bookmark(&mut world, &mut fake, "https://a.com/x");
    show_links(&mut fake);
    fake.click(&main_page(), "导出书签");
    let path = format!("{DOWNLOADS}/fuyu-links-2027-01-15-1600.json");
    let file = String::from_utf8(world.fs.file(&path).expect("exported")).unwrap();
    assert!(file.contains("\"app\": \"fuyu-links\"") && file.contains("https://a.com/x"));
    assert!(shown(&mut fake).contains(&path));
    fake.click(&main_page(), "打开所在文件夹");
    assert_eq!(world.shell.opened(), [DOWNLOADS]);
    fake.click(&main_page(), "导出书签");
    assert!(world.fs.file(&format!("{DOWNLOADS}/fuyu-links-2027-01-15-1600 (2).json")).is_some());
    world.fs.put("C:/in/more.txt", "https://b.com\nhttps://a.com/x\nhello\n");
    fake.fill(&main_page(), "import", "C:\\in\\more.txt");
    assert!(shown(&mut fake).contains("导入了 1 个书签"));
    assert_eq!(titles(&mut fake, LINK_LIST), ["b.com", "a.com › x"]);
    fake.drop_files(&main_page(), LINK_LIST, &["C:/in/more.txt"]);
    assert!(shown(&mut fake).contains("没有新的书签"));
    world.fs.put("C:/in/none.txt", "hello");
    fake.drop_files(&main_page(), LINK_LIST, &["C:/in/none.txt"]);
    assert!(shown(&mut fake).contains("这个文件里没有找到网址"));
}

#[test]
fn search_copies_a_text_and_opens_a_bookmark() {
    let mut world = World::new();
    let mut fake = world.start();
    add_phrase(&mut fake, 1, "签名", "祝好");
    bookmark(&mut world, &mut fake, "https://a.com");
    let run = |source: &str, item: String| Run {
        run: 7,
        plugin: "@fuyu/snippets".to_owned(),
        source: source.to_owned(),
        item,
        ..Run::default()
    };
    let phrase = world.search.items("phrases")[0].id.clone();
    let link = world.search.items("links")[0].id.clone();
    fake.emit(SearchSourceV1::run(), &run("phrases", phrase));
    assert_eq!(copied(&world).as_deref(), Some("祝好"));
    fake.emit(SearchSourceV1::run(), &run("links", link));
    assert_eq!(world.shell.opened(), ["https://a.com/"]);
    fake.emit(SearchSourceV1::run(), &run("links", "gone".to_owned()));
    let ran = world.search.ran();
    assert_eq!(ran.len(), 3);
    assert!(ran[0].problem.is_none() && ran[2].problem.is_some());
}

#[test]
fn another_plugin_can_keep_a_text_and_bookmark_an_address() {
    let world = World::new();
    let mut fake = world.start();
    assert!(fake.serves().iter().any(|name| name == SnippetsV1::NAME));
    call(&mut fake, "save", json!({ "title": "", "text": "来自剪贴板" }));
    call(&mut fake, "bookmark", json!({ "url": "a.com", "title": "  A  站 " }));
    call(&mut fake, "bookmark", json!({ "url": "https://a.com/", "title": "" }));
    assert_eq!(phrases(&mut fake), ["来自剪贴板"]);
    show_links(&mut fake);
    assert_eq!(titles(&mut fake, LINK_LIST), ["A 站"]);
}

#[test]
fn what_is_marked_private_is_not_filled_in() {
    let world = World::new();
    world.clipboard.copy(Content::text("密"), true);
    let mut fake = world.start();
    add_phrase(&mut fake, 1, "a", "<{clipboard}>");
    let id = ids(&mut fake, PHRASE_LIST).remove(0);
    fake.tap(&main_page(), &id);
    assert_eq!(copied(&world).as_deref(), Some("<>"));
}

#[test]
fn long_names_and_texts_are_cut_and_search_ignores_case() {
    let world = World::new();
    let mut fake = world.start();
    call(&mut fake, "save", json!({ "title": "N".repeat(50), "text": "x".repeat(20_010) }));
    assert_eq!(phrases(&mut fake), ["N".repeat(40)]);
    let kept = world.kept();
    let body = kept.iter().find(|(key, _)| key.starts_with("p:")).unwrap().1;
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(body["text"].as_str().unwrap().len(), 20_000);
    fake.type_into(&main_page(), "search", "nnn");
    assert_eq!(phrases(&mut fake).len(), 1);
}

#[test]
fn no_more_than_a_thousand_bookmarks_are_kept() {
    let world = World::new();
    let many: String = (0..1_001).map(|number| format!("https://a.com/{number}\n")).collect();
    world.fs.put("C:/in/many.txt", many);
    let mut fake = world.start();
    show_links(&mut fake);
    fake.drop_files(&main_page(), LINK_LIST, &["C:/in/many.txt"]);
    assert!(shown(&mut fake).contains("导入了 1000 个书签"));
    world.fs.put("C:/in/one.txt", "https://b.com");
    fake.drop_files(&main_page(), LINK_LIST, &["C:/in/one.txt"]);
    assert!(shown(&mut fake).contains("最多 1000 个书签"));
}

#[test]
fn a_deletion_is_forgotten_after_ninety_days() {
    let world = World::new();
    let mut fake = world.start();
    add_phrase(&mut fake, 1, "a", "1");
    add_phrase(&mut fake, 2, "b", "2");
    fake.click(&main_page(), "删除「a」");
    let stones = |world: &World| world.kept().keys().filter(|key| key.starts_with("xp:")).count();
    assert_eq!(stones(&world), 1);
    fake.pass(91 * 24 * 60 * 60 * 1000);
    fake.click(&main_page(), "删除「b」");
    assert_eq!(stones(&world), 1);
}

fn long_clipboard(world: &World, text: String) {
    let id = world.blob.put("test-plugin", text.into_bytes());
    world.clipboard.copy(Content { text: Some(Data::Blob(id)), ..Content::default() }, false);
}

fn use_text(text: &str, clipboard: String) -> (World, Fake<Snippets>) {
    let world = World::new();
    long_clipboard(&world, clipboard);
    let mut fake = world.start();
    add_phrase(&mut fake, 1, "a", text);
    let id = ids(&mut fake, PHRASE_LIST).remove(0);
    fake.tap(&main_page(), &id);
    (world, fake)
}

#[test]
fn a_two_megabyte_clipboard_is_filled_in_whole() {
    let big = "字".repeat((2 << 20) / 3);
    let (world, mut fake) = use_text("{clipboard}", big.clone());
    assert!(copied(&world) == Some(big));
    assert!(shown(&mut fake).contains("已复制"));
}

#[test]
fn a_clipboard_too_large_to_fill_is_said_and_nothing_is_copied() {
    for big in ["a".repeat(3 << 20), "a".repeat(8 << 20), "\n".repeat(2 << 20)] {
        let (world, mut fake) = use_text("{clipboard}", big);
        assert!(copied(&world).is_none());
        assert!(shown(&mut fake).contains("太长了"));
    }
}

#[test]
fn a_text_that_repeats_the_clipboard_is_measured_filled_in() {
    let (world, mut fake) = use_text("{clipboard}{clipboard}", "a".repeat(3 << 19));
    assert!(copied(&world).is_none());
    assert!(shown(&mut fake).contains("太长了"));
}

#[test]
fn a_text_that_only_names_the_variable_does_not_read_the_clipboard() {
    let (world, _) = use_text("{{clipboard}}", "a".repeat(8 << 20));
    assert_eq!(copied(&world).as_deref(), Some("{clipboard}"));
}

#[test]
fn nothing_is_written_when_what_is_kept_cannot_be_read() {
    let world = World::new();
    world.broken.reads.store(true, Ordering::SeqCst);
    let mut fake = world.start();
    assert!(shown(&mut fake).contains("短语和书签没能读出来"));
    call(&mut fake, "save", json!({ "title": "a", "text": "1" }));
    call(&mut fake, "bookmark", json!({ "url": "https://a.com", "title": "" }));
    assert!(world.kept().is_empty());
}

#[test]
fn what_could_not_be_saved_is_tried_again() {
    let world = World::new();
    let mut fake = world.start();
    world.broken.writes.store(true, Ordering::SeqCst);
    add_phrase(&mut fake, 1, "a", "1");
    assert!(shown(&mut fake).contains("稍后会再试"));
    assert!(world.kept().is_empty());
    assert_eq!(world.timer.set_for("save"), Some(5_000));
    ring(&mut fake);
    assert!(world.kept().is_empty());
    assert_eq!(world.timer.set_for("save"), Some(10_000));
    world.broken.writes.store(false, Ordering::SeqCst);
    ring(&mut fake);
    assert!(world.kept().keys().any(|key| key.starts_with("p:")));
    assert!(!shown(&mut fake).contains("稍后会再试"));
}

fn entry(id: &str, at_ms: u64, value: Value) -> Entry {
    Entry { id: id.to_owned(), at_ms, deleted: value.is_null(), value }
}

#[test]
fn what_another_computer_wrote_is_kept_and_told_back() {
    let world = World::default();
    let mut fake = world.start();
    let stores: Vec<String> = world.sync.offers().into_iter().map(|offer| offer.store).collect();
    assert_eq!(stores, [SNIPPETS, LINKS]);

    let now = fake.now();
    let hello = json!({ "id": "a", "title": "Hello", "text": "hello there" });
    let gone = entry("b", now, Value::Null);
    let write = Write {
        ask: 1,
        store: SNIPPETS.to_owned(),
        entries: vec![entry("a", now, hello.clone()), gone.clone()],
    };
    assert_eq!(fake.emit(SyncDataV1::asked(), &Asked::Write(write)), 1);
    assert_eq!(world.sync.written()[0].failed, None);
    assert!(world.kept().contains_key("p:a"));

    let older = entry("a", now - 1, json!({ "id": "a", "title": "Old", "text": "old" }));
    let stale = Write { ask: 2, store: SNIPPETS.to_owned(), entries: vec![older] };
    fake.emit(SyncDataV1::asked(), &Asked::Write(stale));

    let ask = Since { ask: 3, store: SNIPPETS.to_owned(), since: 0 };
    fake.emit(SyncDataV1::asked(), &Asked::Changes(ask));
    let page = world.sync.pages().pop().unwrap();
    assert_eq!(page.ask, 3);
    assert_eq!(page.mark, now);
    assert!(!page.more);
    let mut ids: Vec<(String, bool)> = page.entries.iter().map(|e| (e.id.clone(), e.deleted)).collect();
    ids.sort();
    assert_eq!(ids, [("a".to_owned(), false), ("b".to_owned(), true)]);
    assert_eq!(page.entries.iter().find(|e| e.id == "a").unwrap().value, hello);

    let later = Since { ask: 4, store: SNIPPETS.to_owned(), since: now };
    fake.emit(SyncDataV1::asked(), &Asked::Changes(later));
    assert!(world.sync.pages().pop().unwrap().entries.is_empty());
}
