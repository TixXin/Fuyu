use fuyu_system_net::links::Happened;
use serde_json::{Value, json};

use crate::world::phone::{Phone, With};
use crate::world::{NOW, World, page};

fn active(world: &World) -> String {
    world.fake.saved().unwrap()["rooms"]["active"]["id"].as_str().unwrap().to_owned()
}

fn rooms(world: &World) -> Vec<String> {
    let mut rooms: Vec<String> = world.links.seen().dials.iter().map(|dial| dial.name.clone()).collect();
    rooms.sort();
    rooms
}

fn sorted(mut rooms: Vec<String>) -> Vec<String> {
    rooms.sort();
    rooms
}

fn over_relay(id: &str) -> Phone {
    let mut phone = Phone::new(id, "Pocket");
    phone.shared = true;
    phone
}

fn pairs(world: &mut World, phone: &mut Phone) -> Value {
    world.fake.click(&page(), "生成配对二维码");
    let before = active(world);
    let room = rooms(world).into_iter().find(|room| *room != before && !kept_rooms(world).contains(room)).unwrap();
    let link = world.dialed(&room);
    let token = world.shown_code()["tk"].as_str().unwrap().to_owned();
    let welcome = world.greets(link, phone, With::Token(&token)).unwrap();
    world.says_ready(link, phone);
    welcome
}

fn kept_rooms(world: &World) -> Vec<String> {
    let rooms = world.fake.saved().unwrap()["rooms"]["retiring"].as_array().cloned().unwrap_or_default();
    rooms.iter().map(|one| one["room"]["id"].as_str().unwrap().to_owned()).collect()
}

fn says(world: &mut World, text: &str) -> bool {
    format!("{:?}", world.fake.render(&page())).contains(text)
}

#[test]
fn it_enters_its_room_with_a_proof_and_the_access_code() {
    let mut world = World::with(|world| {
        world.secrets.put("test-plugin", "relayAccessCode", "let me in");
        world.fake = std::mem::take(&mut world.fake).setting("enabled", true).setting("relay", true).setting("relayUrl", "wss://relay.example/ws");
    });
    let room = active(&world);
    let dial = world.links.seen().dials[0].clone();
    assert_eq!((dial.name.as_str(), dial.url.as_str(), dial.ping_ms), (room.as_str(), "wss://relay.example/ws", 25_000));
    assert!(world.crypto.all().kept.contains_key(&format!("room.{room}")));
    assert!(says(&mut world, "正在连接中继…"));
    world.dialed(&room);
    let join = world.sent().remove(0).1;
    let id = world.desktop_id();
    assert_eq!((&join["type"], &join["roomId"], &join["deviceId"], &join["role"]), (&json!("join"), &json!(room), &json!(id), &json!("desktop")));
    assert_eq!(join["accessCode"], "let me in");
    assert_eq!((join["roomProof"]["v"].as_u64(), join["roomProof"]["ts"].as_u64()), (Some(2), Some(NOW)));
    assert!(says(&mut world, "中继已连上"));
}

#[test]
fn a_code_brings_the_phone_through_a_room_of_its_own() {
    let mut world = World::relayed();
    let mut phone = over_relay("phone-0001");
    let own = active(&world);
    world.dialed(&own);
    world.fake.click(&page(), "生成配对二维码");
    assert!(world.fake.plugin().shown_code().is_none());
    let room = rooms(&world).into_iter().find(|room| *room != own).unwrap();
    let link = world.dialed(&room);
    let code = world.shown_code();
    assert_eq!(code["rl"], json!({ "u": "wss://relay.example/ws", "r": room }));
    let welcome = world.greets(link, &mut phone, With::Token(code["tk"].as_str().unwrap())).unwrap();
    assert_eq!(welcome["endpoints"]["relay"], json!({ "url": "wss://relay.example/ws", "room": own }));
    world.says_ready(link, &mut phone);
    assert_eq!(world.ask(link, &mut phone, "desktop.about", json!({}))["ok"], true);
    assert_eq!(rooms(&world).len(), 2);
    world.message(link, &json!({ "type": "peer-left", "deviceId": "phone-0001" }));
    assert_eq!(rooms(&world), [own]);
}

#[test]
fn a_code_shows_even_when_the_relay_does_not_answer() {
    let mut world = World::relayed();
    world.fake.click(&page(), "生成配对二维码");
    world.waits(300);
    assert!(world.shown_code()["rl"]["r"].is_string());
    let own = active(&world);
    world.fake.click(&page(), "作废");
    assert_eq!(rooms(&world), [own]);
}

#[test]
fn phones_share_one_link_and_leave_it_alone() {
    let mut world = World::relayed();
    let (mut one, mut two) = (over_relay("phone-0001"), over_relay("phone-0002"));
    pairs(&mut world, &mut one);
    pairs(&mut world, &mut two);
    let room = active(&world);
    let link = world.dialed(&room);
    for phone in [&mut one, &mut two] {
        world.greets(link, phone, With::Nothing).unwrap();
        world.says_ready(link, phone);
    }
    assert_eq!(world.ask(link, &mut one, "desktop.about", json!({}))["ok"], true);
    assert_eq!(world.ask(link, &mut two, "desktop.about", json!({}))["ok"], true);
    world.message(link, &json!({ "type": "peer-left", "deviceId": "phone-0001" }));
    assert_eq!(world.ask(link, &mut two, "desktop.about", json!({}))["ok"], true);
    let (_, frame) = one.request("desktop.about", json!({}));
    world.sent();
    world.message(link, &frame);
    assert!(world.ciphers().is_empty());
    let mut stranger = over_relay("phone-0003");
    assert_eq!(world.greets(link, &mut stranger, With::Nothing).unwrap_err(), "not-paired");
    assert!(world.closed().is_empty());
}

#[test]
fn a_greeting_without_proof_leaves_the_session_on_the_relay_alone() {
    let mut world = World::relayed();
    let mut phone = over_relay("phone-0001");
    pairs(&mut world, &mut phone);
    let room = active(&world);
    let link = world.dialed(&room);
    world.greets(link, &mut phone, With::Nothing).unwrap();
    world.says_ready(link, &mut phone);
    let keys = world.crypto.count();
    let mut twin = phone.twin();
    for _ in 0..5 {
        world.greets(link, &mut twin, With::Nothing).unwrap();
        assert_eq!(world.ask(link, &mut phone, "desktop.about", json!({}))["ok"], true);
    }
    assert_eq!(world.crypto.count(), keys + 4);
    world.reopen(&[("relay", json!(true)), ("relayUrl", json!("wss://relay.example/ws"))]);
    assert_eq!(world.ask(link, &mut phone, "desktop.about", json!({}))["ok"], true);
    world.waits(10_000);
    assert_eq!(world.crypto.count(), keys);
    assert_eq!(world.ask(link, &mut phone, "desktop.about", json!({}))["ok"], true);

    world.greets(link, &mut twin, With::Nothing).unwrap();
    world.says_ready(link, &mut twin);
    assert_eq!(world.crypto.count(), keys);
    let (_, frame) = phone.request("desktop.about", json!({}));
    world.sent();
    world.message(link, &frame);
    assert!(world.ciphers().is_empty());
    assert_eq!(world.ask(link, &mut twin, "desktop.about", json!({}))["ok"], true);
}

#[test]
fn a_revoked_phone_costs_everyone_the_room() {
    let mut world = World::relayed();
    let (mut stays, mut goes) = (over_relay("phone-0001"), over_relay("phone-0002"));
    pairs(&mut world, &mut stays);
    pairs(&mut world, &mut goes);
    let old = active(&world);
    let link = world.dialed(&old);
    let gone_answer = {
        world.greets(link, &mut goes, With::Nothing).unwrap();
        world.says_ready(link, &mut goes);
        world.ask(link, &mut goes, "device.unpair", json!({}))
    };
    assert_eq!(gone_answer["r"]["unpaired"], true);
    let new = active(&world);
    assert_ne!(new, old);
    assert_eq!(rooms(&world), sorted(vec![new.clone(), old.clone()]));
    assert_eq!(world.greets(link, &mut goes, With::Nothing).unwrap_err(), "not-paired");
    let welcome = world.greets(link, &mut stays, With::Nothing).unwrap();
    assert_eq!(welcome["endpoints"]["relay"]["room"], json!(new));
    world.says_ready(link, &mut stays);
    assert!(kept_rooms(&world).is_empty());
    world.message(link, &json!({ "type": "peer-left", "deviceId": "phone-0001" }));
    world.waits(200);
    assert_eq!(rooms(&world), [new]);
    let left = world.pending("remove");
    assert!(left.is_empty());
}

#[test]
fn a_phone_can_be_revoked_while_the_plugin_is_off() {
    let mut world = World::relayed();
    let (mut stays, mut goes) = (over_relay("phone-0001"), over_relay("phone-0002"));
    pairs(&mut world, &mut stays);
    pairs(&mut world, &mut goes);
    let old = active(&world);
    world.fake.change_settings([("enabled".to_owned(), json!(false))].into());
    world.fake.audit(&page());
    world.fake.click(&page(), "吊销");
    world.fake.click(&page(), "确定吊销");
    assert_ne!(active(&world), old);
    assert_eq!(kept_rooms(&world), std::slice::from_ref(&old));
    assert!(world.links.seen().dials.is_empty());
    world.fake.change_settings([("enabled".to_owned(), json!(true))].into());
    let link = world.dialed(&old);
    assert_eq!(world.greets(link, &mut stays, With::Nothing).unwrap_err(), "not-paired");
    assert!(world.greets(link, &mut goes, With::Nothing).is_ok());
}

#[test]
fn the_old_room_stays_when_the_new_one_cannot_be_kept() {
    let mut world = World::relayed();
    let (mut stays, mut goes) = (over_relay("phone-0001"), over_relay("phone-0002"));
    pairs(&mut world, &mut stays);
    pairs(&mut world, &mut goes);
    let old = active(&world);
    let link = world.dialed(&old);
    world.greets(link, &mut goes, With::Nothing).unwrap();
    world.says_ready(link, &mut goes);
    world.crypto.all().refuses_to_keep = true;
    world.ask(link, &mut goes, "device.unpair", json!({}));
    for millis in [0, 300, 1500] {
        world.waits(millis);
    }
    assert_eq!(active(&world), old);
    assert_eq!(world.fake.saved().unwrap()["turn_due"], true);
    assert!(says(&mut world, "新的房间没换成，先继续用旧的，过一会儿再试。"));
    world.crypto.all().refuses_to_keep = false;
    world.beats();
    assert_ne!(active(&world), old);
    assert_eq!(kept_rooms(&world), [old]);
}

#[test]
fn what_the_relay_says_is_shown() {
    let mut world = World::relayed();
    let room = active(&world);
    let link = world.reaches(&room);
    world.message(link, &json!({ "type": "error", "code": "ROOM_PROOF_CLOCK" }));
    assert!(says(&mut world, "电脑时间不准：和中继服务器差了 5 分钟以上，所以连不上。请在系统设置里打开自动校准时间。"));
    world.message(link, &json!({ "type": "error", "code": "ACCESS_DENIED" }));
    world.drops(link);
    assert!(says(&mut world, "中继拒绝连接"));
    let link = world.dialed(&room);
    assert!(says(&mut world, "中继已连上"));
    world.message(link, &json!({ "type": "error", "code": "PEER_NOT_FOUND", "to": "phone-0001" }));
    assert!(says(&mut world, "中继已连上"));
    world.drops(link);
    assert!(says(&mut world, "中继断开，正在重连"));
    world.happens(&Happened::Failed { name: room });
    assert!(says(&mut world, "中继断开，正在重连"));
}

#[test]
fn a_new_access_code_dials_again() {
    let mut world = World::relayed();
    let room = active(&world);
    world.dialed(&room);
    world.fake.fill(&page(), "access", json!("  open sesame "));
    let link = world.dialed(&room);
    let join = world.sent().into_iter().rfind(|(on, _)| *on == link).unwrap().1;
    assert_eq!(join["accessCode"], "open sesame");
    assert!(!format!("{:?}", world.fake.render(&page())).contains("open sesame"));
}

#[test]
fn a_phone_goes_on_over_the_relay_when_the_plugin_opens_again() {
    let mut world = World::relayed();
    let mut phone = over_relay("phone-0001");
    pairs(&mut world, &mut phone);
    let room = active(&world);
    let link = world.dialed(&room);
    world.greets(link, &mut phone, With::Nothing).unwrap();
    world.says_ready(link, &mut phone);
    let dials = world.links.seen().dials.len();
    world.reopen(&[("relay", json!(true)), ("relayUrl", json!("wss://relay.example/ws"))]);
    assert_eq!(world.links.seen().dials.len(), dials);
    assert_eq!(world.ask(link, &mut phone, "desktop.about", json!({}))["ok"], true);
}

#[test]
fn reading_the_access_code_late_and_twice_does_not_cut_the_relay() {
    let mut world = World::relayed();
    let mut phone = over_relay("phone-0001");
    pairs(&mut world, &mut phone);
    let room = active(&world);
    let link = world.dialed(&room);
    world.greets(link, &mut phone, With::Nothing).unwrap();
    world.says_ready(link, &mut phone);
    let dials = world.links.seen().dials.len();
    world.secrets_silent = true;
    world.reopen(&[("relay", json!(true)), ("relayUrl", json!("wss://relay.example/ws"))]);
    let reads = world.pending("get");
    assert!(reads.len() > 1, "{reads:?}");
    for (read, _) in reads {
        world.fake.fail(read, "not-found", "no code");
    }
    assert_eq!(world.links.seen().dials.len(), dials);
    assert_eq!(world.ask(link, &mut phone, "desktop.about", json!({}))["ok"], true);
}
