use mobile_bridge::rooms::room_of;
use mobile_bridge::wire::b64;
use serde_json::json;

use crate::world::phone::{Phone, With};
use crate::world::{World, page};

const HOME: &str = "C:/old";
const DIR: &str = "C:/old/plugins-v3/data/@fuyu/mobile-bridge";
const DESK: &str = "desk-abcdefgh";
const RETRY: u64 = 15_000;

fn devices(phone: &Phone) -> String {
    let device = json!({ "id": phone.id, "name": phone.name, "publicKey": phone.public(), "pairedAt": 5, "lastSeenAt": 6, "push": { "token": "t" } });
    json!({ "desktopId": DESK, "room": "room-abcdefgh", "devices": [device] }).to_string()
}

fn moved(book: &str) -> World {
    World::with(|world| {
        world.legacy.set_home(HOME);
        world.fs.put(&format!("{DIR}/devices.json"), book);
        world.fake = std::mem::take(&mut world.fake).setting("enabled", true);
    })
}

fn says(world: &mut World, text: &str) -> bool {
    world.fake.texts(&page()).iter().any(|shown| shown.starts_with(text))
}

#[test]
fn a_phone_of_the_old_app_needs_no_new_pairing() {
    let mut phone = Phone::new("phone-0001", "Pocket");
    let mut world = moved(&devices(&phone));
    assert_eq!(world.desktop_id(), DESK);
    let link = world.joins(&phone);
    assert!(world.greets(link, &mut phone, With::Nothing).is_ok());
}

#[test]
fn the_old_settings_and_rooms_come_along() {
    let phone = Phone::new("phone-0001", "Pocket");
    let bytes = [7; 96];
    let public = [&[4][..], &bytes[32..]].concat();
    let room = room_of(&public);
    let mut world = World::with(|world| {
        world.legacy.set_home(HOME);
        world.fs.put(&format!("{DIR}/devices.json"), devices(&phone));
        let config = json!({ "configVersion": 2, "enabled": true, "relayMode": "custom", "relayUrl": "wss://relay.example/ws", "port": 50000 });
        world.fs.put(&format!("{DIR}/config.json"), config.to_string());
        let kept = json!({ "active": { "room": room, "secret": b64(&bytes) }, "retiring": [] });
        world.secrets.put("test-plugin", "relayRooms", &kept.to_string());
        world.fake = std::mem::take(&mut world.fake).setting("enabled", true);
    });
    let carried = world.legacy.carried();
    assert_eq!((&carried["port"], &carried["relay"], &carried["relayUrl"]), (&json!(50000), &json!(true), &json!("wss://relay.example/ws")));
    assert_eq!(world.fake.saved().unwrap()["rooms"]["active"]["id"], json!(room));
    let asked = world.legacy.asked();
    assert!(world.secret("relayRooms").is_some() && world.secret(&format!("room.{room}")).is_some());
    world.reopen(&[]);
    assert_eq!(world.legacy.asked(), asked);
    assert!(world.secret("relayRooms").is_none());
    assert_eq!(world.fake.saved().unwrap()["rooms"]["active"]["id"], json!(room));
}

#[test]
fn a_revoked_phone_does_not_come_back_from_the_old_list() {
    for opened_again in [true, false] {
        let mut phone = Phone::new("phone-0001", "Pocket");
        let mut world = moved(&devices(&phone));
        world.fake.click(&page(), "吊销");
        world.fake.click(&page(), "确定吊销");
        if opened_again {
            world.reopen(&[]);
        }
        world.loses_everything();
        let link = world.accept("192.168.1.20");
        let room = world.desktop_id();
        assert_ne!(room, DESK);
        world.message(link, &phone.join(&room));
        assert_eq!(world.greets(link, &mut phone, With::Nothing).unwrap_err(), "not-paired");
    }
}

#[test]
fn a_list_that_cannot_be_read_turns_no_phone_away() {
    let mut phone = Phone::new("phone-0001", "Pocket");
    let mut world = World::with(|world| {
        world.legacy.set_home(HOME);
        world.fs_silent = true;
        world.fake = std::mem::take(&mut world.fake).setting("enabled", true).setting("relay", true).setting("relayUrl", "wss://relay.example/ws");
    });
    let (read, _) = world.pending("read").pop().unwrap();
    world.fake.fail(read, "failed", "the disk is away");
    assert!(says(&mut world, "暂时读不到已配对手机的记录"));
    let link = world.accept("192.168.1.20");
    world.message(link, &phone.join(DESK));
    assert_eq!(world.greets(link, &mut phone, With::Nothing).unwrap_err(), "records-unreadable");
    assert!(world.links.seen().dials.is_empty());
    assert!(world.fake.saved().is_none_or(|saved| saved["imported"] != true));
    world.waits(RETRY);
    let (read, _) = world.pending("read").pop().unwrap();
    world.fake.reply(read, &json!({ "content": { "text": devices(&phone) }, "size": 1 }));
    let (read, _) = world.pending("read").pop().unwrap();
    world.fake.fail(read, "not-found", "no settings");
    assert_eq!(world.desktop_id(), DESK);
    let link = world.joins(&phone);
    assert!(world.greets(link, &mut phone, With::Nothing).is_ok());
}

#[test]
fn a_damaged_list_is_left_alone_until_the_next_start() {
    let mut phone = Phone::new("phone-0001", "Pocket");
    let mut world = moved("{");
    assert!(says(&mut world, "已配对手机的记录损坏了"));
    let link = world.accept("192.168.1.20");
    world.message(link, &phone.join(DESK));
    assert_eq!(world.greets(link, &mut phone, With::Nothing).unwrap_err(), "records-unreadable");
    assert_eq!(world.fs.file(&format!("{DIR}/devices.json")).unwrap(), b"{");
    world.reopen(&[]);
    assert!(says(&mut world, "运行中"));
    world.paired(&mut phone);
}

#[test]
fn keys_that_cannot_be_read_are_asked_for_again_and_never_made_anew() {
    let mut world = World::with(|world| {
        world.crypto.all().unreadable = true;
        world.fake = std::mem::take(&mut world.fake).setting("enabled", true);
    });
    assert!(says(&mut world, "暂时读不到系统里存的密钥"));
    assert!(world.links.seen().listening.is_none() && world.crypto.all().kept.is_empty());
    world.crypto.all().unreadable = false;
    world.waits(RETRY);
    assert!(says(&mut world, "运行中"));
    let mut refused = World::with(|world| {
        world.crypto.all().refused = true;
        world.fake = std::mem::take(&mut world.fake).setting("enabled", true);
    });
    assert!(says(&mut refused, "没读到密钥"));
    assert!(refused.pending("wait").is_empty() && refused.crypto.all().kept.is_empty());
    refused.fake.click(&page(), "再试一次");
    assert!(says(&mut refused, "没读到密钥"));
    refused.crypto.all().refused = false;
    refused.fake.click(&page(), "再试一次");
    assert!(says(&mut refused, "运行中"));
    let mut unanswered = World::with(|world| {
        world.secrets_silent = true;
        world.fake = std::mem::take(&mut world.fake).setting("enabled", true);
    });
    let (read, _) = unanswered.pending("get").pop().unwrap();
    unanswered.fake.fail(read, "timeout", "nobody answered");
    assert!(says(&mut unanswered, "没读到密钥") && unanswered.pending("wait").is_empty());
    let mut damaged = World::with(|world| {
        world.crypto.all().damaged = true;
        world.fake = std::mem::take(&mut world.fake).setting("enabled", true);
    });
    assert!(says(&mut damaged, "系统里存的手机远控密钥损坏了"));
    assert!(damaged.pending("wait").is_empty());
}

#[test]
fn a_locked_keychain_puts_the_move_off() {
    let mut world = World::with(|world| {
        world.legacy.set_home(HOME);
        world.legacy.set_refusing(true);
        world.fake = std::mem::take(&mut world.fake).setting("enabled", true);
    });
    assert!(says(&mut world, "没读到密钥"));
    assert!(world.pending("wait").is_empty() && world.crypto.all().kept.is_empty());
    world.legacy.set_refusing(false);
    world.fake.click(&page(), "再试一次");
    assert!(says(&mut world, "运行中"));
}
