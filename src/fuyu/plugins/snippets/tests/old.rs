use fuyu_plugin::fake::Fake;
use serde_json::json;
use snippets::{LINK_LIST, PHRASE_LIST, Snippets};

#[allow(dead_code)]
mod support;
use support::*;

const LINKS: &str = r#"{
  "version": 2,
  "settings": { "notice": false, "matching": "web", "blockedSites": ["WWW.X.com"], "onlySites": [] },
  "links": [
    { "id": "1762300000000-0", "url": "https://a.com", "title": "A", "addedAt": 1762300000000, "sortKey": "a" },
    { "id": "bad", "url": "nothing" },
    { "id": "b", "url": "b.com" }
  ],
  "tombstones": [{ "id": "gone", "deletedAt": "001800000000000-000000-dev1", "deviceId": "dev1" }]
}"#;
const PHRASES: &str = r#"[
  { "id": "1762300000000-snippet0", "title": "周报", "text": "{date} 周报", "updatedAt": "001762300000000-000000-dev1" },
  { "id": "s2", "title": "", "text": "祝好" }
]"#;

fn old_home(world: &World) {
    world.legacy.set_home(HOME);
    world.fs.put(&format!("{HOME}/clipboard-links.json"), LINKS);
    world.fs.put(&format!("{HOME}/clipboard-history.db"), "database");
    let meta = [("schema", "1"), ("snippets", PHRASES), ("snippetTombstones", "[]")];
    let meta = meta.iter().map(|(key, value)| vec![(*key).to_owned(), (*value).to_owned()]).collect();
    world.db.answer(page(&["key", "value"], Vec::new()));
    world.db.answer(page(&["key", "value"], meta));
}

fn both(fake: &mut Fake<Snippets>) -> (Vec<String>, Vec<String>) {
    let phrases = titles(fake, PHRASE_LIST);
    show_links(fake);
    (phrases, titles(fake, LINK_LIST))
}

#[test]
fn what_the_old_app_kept_is_taken_over_once() {
    let world = World::new();
    old_home(&world);
    let mut fake = world.start();
    assert_eq!(both(&mut fake), (vec!["周报".to_owned(), "祝好".to_owned()], vec!["A".to_owned(), "b.com".to_owned()]));
    let carried = world.legacy.carried();
    assert_eq!(carried["notice"], json!(false));
    assert_eq!(carried["matching"], json!("web"));
    assert_eq!(carried["blockedSites"], json!(["x.com"]));
    let kept = world.kept();
    assert_eq!(kept["imported"], "1");
    assert_eq!(kept["xl:gone"], "1800000000000");
    assert_eq!(world.fs.file(&format!("{HOME}/clipboard-links.json")).unwrap(), LINKS.as_bytes());
    let (next, mut again) = world.restarted();
    next.legacy.set_home(HOME);
    assert_eq!(both(&mut again).1, ["A", "b.com"]);
    assert!(next.legacy.carried().is_empty());
}

#[test]
fn the_history_file_is_read_when_there_is_no_database() {
    let world = World::new();
    world.legacy.set_home(HOME);
    let file = format!(r#"{{ "version": 2, "items": [], "snippets": {PHRASES} }}"#);
    world.fs.put(&format!("{HOME}/clipboard-history.json"), file);
    let mut fake = world.start();
    assert_eq!(titles(&mut fake, PHRASE_LIST), ["周报", "祝好"]);
    assert_eq!(world.kept()["imported"], "1");
}

#[test]
fn an_old_file_that_cannot_be_read_is_tried_again_and_never_written() {
    let world = World::new();
    old_home(&world);
    world.fs.put(&format!("{HOME}/clipboard-links.json"), "not json");
    let mut fake = world.start();
    assert!(fake.texts(&main_page()).join("\n").contains("旧版的短语或书签没读全"));
    assert_eq!(titles(&mut fake, PHRASE_LIST), ["周报", "祝好"]);
    assert!(!world.kept().contains_key("imported"));
    assert_eq!(world.fs.file(&format!("{HOME}/clipboard-links.json")).unwrap(), b"not json");
}

#[test]
fn what_was_deleted_stays_deleted_when_the_old_files_are_read_again() {
    let world = World::new();
    old_home(&world);
    world.fs.put(&format!("{HOME}/clipboard-links.json"), "not json");
    let mut fake = world.start();
    fake.click(&main_page(), "删除「周报」");
    let next = World::new();
    let rows = world.kept().into_iter().map(|(key, value)| vec![key, value]).collect();
    next.db.answer(page(&["key", "value"], rows));
    next.legacy.set_home(HOME);
    next.fs.put(&format!("{HOME}/clipboard-links.json"), LINKS);
    next.fs.put(&format!("{HOME}/clipboard-history.db"), "database");
    let meta = vec![vec!["schema".to_owned(), "1".to_owned()], vec!["snippets".to_owned(), PHRASES.to_owned()]];
    next.db.answer(page(&["key", "value"], meta));
    let mut again = next.start();
    assert_eq!(both(&mut again), (vec!["祝好".to_owned()], vec!["A".to_owned(), "b.com".to_owned()]));
    assert_eq!(next.kept()["imported"], "1");
}
