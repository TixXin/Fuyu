mod desk;

use desk::{Desk, area, display, entry};
use fuyu_system_capture::pick::{Chosen, Shot, What};
use fuyu_system_capture::screen::Rect;
use screenshot::history::{CUT, Entry, TEXT_ROOM, make_room};
use screenshot::last::Last;
use serde_json::{Value, json};

fn at(x: i32) -> Rect {
    Rect { x, y: 10, width: 200, height: 100 }
}

fn read(value: Value) -> Last {
    serde_json::from_value(value).expect("last")
}

#[test]
fn each_display_keeps_its_own_area_and_the_newest_that_still_fits_is_taken() {
    let (left, right) = (display("left", 0), display("right", 1920));
    let mut last = Last::default();
    assert!(last.is_empty());
    last.remember("left", at(30));
    last.remember("right", at(2000));
    assert_eq!(last.on(&[left.clone(), right.clone()]), Some(at(2000)));
    assert_eq!(last.on(std::slice::from_ref(&left)), Some(at(30)));
    assert_eq!(last.on(&[display("third", 0)]), None);
    last.remember("left", at(1800));
    assert_eq!(last.newest(), Some(at(1800)));
    assert_eq!(last.on(&[left, right]), Some(at(2000)), "an area that sticks out is passed over");
}

#[test]
fn eight_displays_are_remembered_and_older_forms_can_be_read() {
    let mut last = Last::default();
    for number in 0..12 {
        last.remember(&format!("d{number}"), at(number));
    }
    let stored = serde_json::to_value(&last).expect("stored");
    assert_eq!(stored.as_array().map(Vec::len), Some(8));
    assert_eq!(stored[0]["display"], "d11");
    assert_eq!(read(stored), last);

    assert!(read(Value::Null).is_empty());
    let mut old = read(json!({ "x": 30, "y": 10, "width": 200, "height": 100 }));
    assert_eq!(old.on(&[display("any", 0)]), Some(at(30)));
    old.remember("1", at(5));
    assert_eq!(serde_json::to_value(&old).expect("stored").as_array().map(Vec::len), Some(1));
}

#[test]
fn a_display_that_was_unplugged_is_passed_over() {
    let desk = Desk::new();
    desk.screen.set_displays(vec![display("1", 0), display("2", 1920)]);
    let mut fake = desk.start();
    fake.command("region");
    desk.done(&mut fake);
    fake.command("region");
    let far = Shot { area: at(2000), display: "2".to_owned(), ..desk.shot() };
    desk.tell(&mut fake, What::Done(far));
    fake.command("last");
    assert_eq!(desk.pick.opens()[2].chosen, Some(Chosen::Area(at(2000))));
    desk.tell(&mut fake, What::Cancelled);

    desk.screen.set_displays(vec![display("1", 0)]);
    fake.command("last");
    assert_eq!(desk.pick.opens()[3].chosen, Some(Chosen::Area(area())));
    desk.tell(&mut fake, What::Cancelled);

    desk.screen.set_displays(vec![display("3", 0)]);
    fake.command("last");
    assert_eq!(desk.pick.opens().len(), 4);
    assert_eq!(fake.banner("card").expect("banner").title, "这块屏幕上还没有上次的区域");
}

#[test]
fn hundreds_of_favourites_full_of_text_fit_in_what_a_plugin_may_keep() {
    let long = "字".repeat(1_000);
    let mut entries: Vec<Entry> = (0..600)
        .map(|number| Entry { name: format!("{number}.png"), text: Some(long.clone()), kept: true, ..Entry::default() })
        .collect();
    entries.push(Entry { name: "short.png".to_owned(), text: Some("短".to_owned()), kept: true, ..Entry::default() });
    make_room(&mut entries);
    assert_eq!(entries.len(), 601);
    let texts: Vec<&str> = entries.iter().filter_map(|entry| entry.text.as_deref()).collect();
    assert!(texts.iter().map(|text| text.len()).sum::<usize>() <= TEXT_ROOM);
    assert!(texts[..600].iter().all(|text| text.starts_with("字字字") && text.ends_with(CUT)));
    assert_eq!(texts[600], "短");
    let again: Vec<Entry> = entries.clone();
    make_room(&mut entries);
    assert_eq!(entries, again);
}

#[test]
fn a_history_that_grew_too_large_is_made_smaller_at_the_start() {
    let long = "字".repeat(1_000);
    let history: Vec<Value> = (0..600)
        .map(|number| {
            let mut one = entry(&format!("{number}.png"), 1, Some(&long));
            one["kept"] = Value::Bool(true);
            one
        })
        .collect();
    let desk = Desk::new();
    let fake = desk.fake().state(json!({ "history": history, "imported": true })).start();
    let state = serde_json::to_string(fake.saved().expect("saved")).expect("state");
    assert!(state.len() < 700_000, "{}", state.len());
    assert_eq!(serde_json::from_str::<Value>(&state).expect("state")["history"].as_array().map(Vec::len), Some(600));
}
