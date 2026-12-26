use fuyu_plugin::api::Contract;
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::IconSource;
use fuyu_plugin::{Failure, Node};
use fuyu_system_base::blob::BlobV1;
use fuyu_system_desktop::apps::AppsV1;
use fuyu_system_image::image::{ImageV1, Made};
use search::{INPUT, LIST, Search};

use crate::{World, page, programs, results, ring};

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
    let stop = fake.begin_stop();
    assert_eq!(released(&fake), [3, 4]);
    assert!(fake.take_stopped(stop).is_none());
    let release = fake.calls().iter().find(|call| call.during == Some(stop) && call.method == "release").unwrap().id;
    fake.reply(release, &true);
    assert!(fake.take_stopped(stop).is_some());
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
