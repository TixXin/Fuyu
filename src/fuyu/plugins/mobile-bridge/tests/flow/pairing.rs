use mobile_bridge::services::LanV1;
use mobile_bridge::wanted::lan::Here;
use serde_json::json;

use crate::world::phone::{Phone, With};
use crate::world::{NOW, PORT_TAKEN, World, page};

const FIVE_MINUTES: u64 = 5 * 60 * 1000;

#[test]
fn a_phone_pairs_with_the_code_and_comes_back_without_it() {
    let mut world = World::new();
    let mut phone = Phone::new("phone-0001", "Pocket");
    let link = world.paired(&mut phone);
    assert!(world.fake.plugin().shown_code().is_none());
    let about = world.ask(link, &mut phone, "desktop.about", json!({}));
    assert_eq!((about["ok"].as_bool(), about["r"]["name"].as_str(), about["r"]["protocol"].as_u64()), (Some(true), Some("DESK"), Some(1)));
    world.drops(link);
    let link = world.joins(&phone);
    let welcome = world.greets(link, &mut phone, With::Nothing).unwrap();
    assert_eq!(welcome["t"], "welcome");
    assert_eq!(welcome["desktop"], json!({ "id": world.desktop_id(), "name": "DESK" }));
    assert_eq!(welcome["endpoints"]["lan"], json!(["ws://192.168.1.5:47821/ws"]));
    assert_eq!(welcome["endpoints"]["tailscale"], json!(["ws://100.101.2.3:47821/ws"]));
    assert_eq!(welcome["wake"], json!([{ "mac": "0A:1B:2C:3D:4E:5F", "broadcast": "192.168.1.255" }]));
    assert_eq!(world.ask(link, &mut phone, "desktop.about", json!({}))["ok"], true);
}

#[test]
fn the_code_holds_what_the_phone_needs_and_nothing_of_the_cards() {
    let mut world = World::new();
    world.token();
    let code = world.shown_code();
    let keys: Vec<&String> = code.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["exp", "id", "lan", "nm", "pk", "tk", "ts", "v"]);
    assert_eq!((code["exp"].as_u64(), code["pk"].as_str()), (Some(NOW + FIVE_MINUTES), Some(world.desktop_public().as_str())));
}

#[test]
fn a_token_works_once() {
    let mut world = World::new();
    let token = world.token();
    let mut first = Phone::new("phone-0001", "A");
    let link = world.joins(&first);
    world.greets(link, &mut first, With::Token(&token)).unwrap();
    let mut second = Phone::new("phone-0002", "B");
    let link = world.joins(&second);
    assert_eq!(world.greets(link, &mut second, With::Token(&token)).unwrap_err(), "pairing-expired");
    assert_eq!(world.last_closed(), (4403, "pairing-expired".to_owned()));
}

#[test]
fn a_token_ends_with_its_time_a_discard_or_a_new_code() {
    let mut world = World::new();
    let refused = |world: &mut World, token: &str| {
        let mut phone = Phone::new("phone-0001", "A");
        let link = world.joins(&phone);
        world.greets(link, &mut phone, With::Token(token)).unwrap_err()
    };
    let token = world.token();
    world.fake.pass(FIVE_MINUTES);
    assert_eq!(refused(&mut world, &token), "pairing-expired");
    world.waits(FIVE_MINUTES);
    assert!(world.fake.plugin().shown_code().is_none());
    let token = world.token();
    world.fake.click(&page(), "作废");
    assert_eq!(refused(&mut world, &token), "pairing-expired");
    let mut fresh = World::new();
    let token = fresh.token();
    fresh.reopen(&[]);
    assert_eq!(refused(&mut fresh, &token), "pairing-expired");
}

#[test]
fn no_code_is_made_when_a_phone_could_not_connect() {
    let mut world = World::new();
    world.fake.emit(LanV1::here(), &Here { host: "DESK".into(), cards: Vec::new() });
    world.fake.click(&page(), "生成配对二维码");
    assert!(world.fake.plugin().shown_code().is_none());
    assert!(world.fake.texts(&page()).iter().any(|text| text.starts_with("暂时没找到局域网地址")));
}

#[test]
fn a_seventeenth_phone_is_refused_but_a_known_one_pairs_again() {
    let mut world = World::new();
    for at in 1..=16 {
        let mut phone = Phone::new(&format!("phone-{at:04}"), "P");
        let link = world.paired(&mut phone);
        world.drops(link);
    }
    let token = world.token();
    let mut extra = Phone::new("phone-0017", "Q");
    let link = world.joins(&extra);
    assert_eq!(world.greets(link, &mut extra, With::Token(&token)).unwrap_err(), "too-many-devices");
    let token = world.token();
    let mut again = Phone::new("phone-0003", "New name").other_key();
    let link = world.joins(&again);
    assert!(world.greets(link, &mut again, With::Token(&token)).is_ok());
}

#[test]
fn only_a_phone_on_the_list_with_its_own_key_gets_in() {
    let mut world = World::new();
    let mut phone = Phone::new("phone-0001", "A");
    world.paired(&mut phone);
    let mut stranger = Phone::new("phone-0002", "B");
    let link = world.joins(&stranger);
    assert_eq!(world.greets(link, &mut stranger, With::Nothing).unwrap_err(), "not-paired");
    let mut thief = Phone::new("phone-0001", "A").other_key();
    let link = world.joins(&thief);
    assert_eq!(world.greets(link, &mut thief, With::Nothing).unwrap_err(), "not-paired");
    assert_eq!(world.last_closed(), (4403, "not-paired".to_owned()));
}

#[test]
fn a_greeting_or_a_frame_sent_again_does_nothing() {
    let mut world = World::new();
    let mut phone = Phone::new("phone-0001", "A");
    world.paired(&mut phone);
    let hello = phone.hello(&world.desktop_public(), With::Nothing, NOW);
    let link = world.joins(&phone);
    phone.link = link;
    world.sent();
    world.message(link, &hello);
    let welcome = world.ciphers().remove(0);
    phone.welcomed(&welcome).unwrap();
    let (id, frame) = phone.request("desktop.about", json!({}));
    world.message(link, &frame);
    assert!(world.answer(&mut phone, id).is_some());
    world.message(link, &frame);
    assert!(world.ciphers().is_empty());
    let other = world.joins(&phone);
    world.sent();
    world.message(other, &hello);
    assert_eq!(world.last_closed(), (4403, "replayed".to_owned()));
}

#[test]
fn a_revoked_phone_is_cut_off_and_stays_out() {
    let mut world = World::new();
    let mut phone = Phone::new("phone-0001", "A");
    let link = world.paired(&mut phone);
    world.fake.click(&page(), "吊销");
    assert!(world.closed().is_empty());
    world.fake.click(&page(), "确定吊销");
    assert_eq!(world.last_closed(), (4403, "revoked".to_owned()));
    let (_, frame) = phone.request("desktop.about", json!({}));
    world.sent();
    world.message(link, &frame);
    assert!(world.ciphers().is_empty());
    let link = world.joins(&phone);
    assert_eq!(world.greets(link, &mut phone, With::Nothing).unwrap_err(), "not-paired");
    assert_eq!(world.fake.saved().unwrap()["book"]["devices"], json!([]));
}

#[test]
fn a_phone_that_unpairs_hears_the_answer_first() {
    let mut world = World::new();
    let mut phone = Phone::new("phone-0001", "A");
    let link = world.paired(&mut phone);
    let answer = world.ask(link, &mut phone, "device.unpair", json!({}));
    assert_eq!(answer["r"], json!({ "unpaired": true }));
    assert_eq!(world.last_closed(), (4403, "revoked".to_owned()));
    let link = world.joins(&phone);
    assert_eq!(world.greets(link, &mut phone, With::Nothing).unwrap_err(), "not-paired");
}

#[test]
fn numbers_go_on_when_the_plugin_is_opened_again() {
    let mut world = World::new();
    let mut phone = Phone::new("phone-0001", "A");
    let link = world.paired(&mut phone);
    assert_eq!(world.ask(link, &mut phone, "desktop.about", json!({}))["ok"], true);
    world.reopen(&[]);
    assert!(world.closed().is_empty());
    assert_eq!(world.net.net().listened, 1);
    assert_eq!(world.ask(link, &mut phone, "desktop.about", json!({}))["ok"], true);
    world.reopen(&[]);
    assert_eq!(world.ask(link, &mut phone, "todos.nothing", json!({}))["e"]["code"], "UNKNOWN_METHOD");
}

#[test]
fn only_the_keys_in_use_outlive_a_crash() {
    let mut world = World::new();
    let mut phone = Phone::new("phone-0001", "A");
    world.paired(&mut phone);
    let identity_and_talk = 3;
    assert_eq!(world.crypto.count(), identity_and_talk);
    let lost = fuyu_system_machine::crypto::Crypto::make(&*world.crypto, Default::default(), ());
    drop(lost);
    assert_eq!(world.crypto.count(), identity_and_talk + 1);
    world.reopen(&[]);
    assert_eq!(world.crypto.count(), identity_and_talk);
}

#[test]
fn an_identity_the_main_program_no_longer_holds_is_read_again() {
    let mut world = World::new();
    let mut phone = Phone::new("phone-0001", "A");
    let link = world.paired(&mut phone);
    let before = world.desktop_public();
    world.crypto.turn_off();
    world.drops(link);
    let link = world.joins(&phone);
    assert!(world.greets(link, &mut phone, With::Nothing).is_err());
    let link = world.joins(&phone);
    assert!(world.greets(link, &mut phone, With::Nothing).is_ok());
    assert_eq!(world.desktop_public(), before);
}

#[test]
fn a_link_that_closed_meanwhile_is_forgotten_and_an_unknown_one_is_closed() {
    let mut world = World::new();
    let mut phone = Phone::new("phone-0001", "A");
    let link = world.paired(&mut phone);
    let keys = world.crypto.count();
    world.net.net().open = vec![77];
    world.reopen(&[]);
    assert_eq!(world.closed(), [(77, 1001, "bridge stopped".to_owned())]);
    assert!(world.crypto.count() < keys);
    world.sent();
    let (_, frame) = phone.request("desktop.about", json!({}));
    world.message(link, &frame);
    assert!(world.ciphers().is_empty());
}

#[test]
fn a_link_has_to_say_who_it_is_before_anything_else() {
    let mut world = World::new();
    let link = world.accept("192.168.1.20");
    world.message(link, &json!({ "type": "ping" }));
    assert_eq!(world.last_closed(), (4400, "join required".to_owned()));
    let phone = Phone::new("phone-0001", "A");
    let link = world.accept("192.168.1.20");
    world.message(link, &phone.join("desk-another"));
    assert_eq!(world.last_closed(), (4400, "join required".to_owned()));
    let link = world.joins(&phone);
    let id = world.desktop_id();
    let joined = json!({ "type": "joined", "deviceId": "phone-0001", "role": "mobile", "peers": [{ "deviceId": id, "role": "desktop" }] });
    assert_eq!(world.sent().last().unwrap(), &(link, joined));
    assert_eq!(world.net.net().holds.last(), Some(&(link, 10_000)));
    world.message(link, &json!({ "type": "ping", "ts": 1 }));
    assert_eq!(world.sent().last().unwrap().1, json!({ "type": "pong", "ts": NOW }));
}

#[test]
fn the_port_is_the_one_phones_know() {
    let mut world = World::new();
    let listen = world.net.net().listening.clone().unwrap();
    assert_eq!((listen.port, listen.path.as_str(), listen.most, listen.max_bytes), (47821, "/ws", 16, 262_144));
    assert_eq!((listen.hold_ms, listen.ping_ms), (10_000, 30_000));
    assert_eq!(listen.health, r#"{"ok":true,"service":"fuyu-mobile-bridge"}"#);
    world.fake.change_settings([("port".to_owned(), json!(50_000))].into());
    assert_eq!(world.net.net().listening.as_ref().unwrap().port, 50_000);
}

#[test]
fn nothing_starts_when_the_port_is_taken() {
    let mut world = World::with(|world| {
        world.net.net().refuses = Some(PORT_TAKEN);
        let fake = std::mem::take(&mut world.fake).setting("enabled", true).setting("relay", true);
        world.fake = fake.setting("relayUrl", "wss://relay.example/ws").setting("discoverable", true);
    });
    assert!(world.fake.texts(&page()).contains(&"端口被别的程序占用了，换一个端口再试。".to_owned()));
    assert!(world.net.net().dials.is_empty() && world.net.net().announced.is_none());
    world.net.net().refuses = None;
    world.fake.change_settings([("port".to_owned(), json!(50_000))].into());
    assert!(world.net.net().announced.is_some());
    assert_eq!(world.net.net().dials.len(), 1);
}

#[test]
fn turned_off_it_leaves_nothing_behind() {
    let mut world = World::relayed();
    let mut phone = Phone::new("phone-0001", "A");
    world.token_over_relay();
    let token = world.shown_code()["tk"].as_str().unwrap().to_owned();
    let link = world.joins(&phone);
    world.greets(link, &mut phone, With::Token(&token)).unwrap();
    world.says_ready(link, &mut phone);
    world.fake.change_settings([("enabled".to_owned(), json!(false))].into());
    assert_eq!(world.last_closed(), (1001, "bridge stopped".to_owned()));
    let net = world.net.net();
    assert!(net.listening.is_none() && net.dials.is_empty() && net.announced.is_none());
    drop(net);
    assert_eq!(world.crypto.count(), 0);
    assert!(!world.awake.phones().last().unwrap().connected);
    world.fake.change_settings([("enabled".to_owned(), json!(true))].into());
    let link = world.joins(&phone);
    assert!(world.greets(link, &mut phone, With::Nothing).is_ok());
}

#[test]
fn a_phone_keeps_the_computer_awake_only_while_it_is_there() {
    let mut world = World::new();
    let mut phone = Phone::new("phone-0001", "A");
    let link = world.paired(&mut phone);
    let told = world.awake.phones();
    assert_eq!(told.iter().map(|one| (one.connected, one.keep_awake)).collect::<Vec<_>>(), [(true, true)]);
    world.fake.change_settings([("keepAwake".to_owned(), json!(false))].into());
    assert!(!world.awake.phones().last().unwrap().keep_awake);
    world.drops(link);
    assert!(!world.awake.phones().last().unwrap().connected);
}
