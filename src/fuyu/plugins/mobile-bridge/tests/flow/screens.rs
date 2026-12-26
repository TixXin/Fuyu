use fuyu_plugin::fake::{LOCALES, assert_texts};
use fuyu_plugin::{Plugin, Point, Surface};
use fuyu_system_net::links::codes::TAKEN;
use mobile_bridge::MobileBridge;
use mobile_bridge::pairing::commit;
use mobile_bridge::wire::{b64, sha256};
use serde_json::{Value, json};

use crate::world::phone::{Phone, With};
use crate::world::{NOW, World, page};

const RELAY: [(&str, &str); 1] = [("relayUrl", "wss://relay.example/ws")];

fn world(locale: &str, settings: Value) -> World {
    World::with(|world| {
        let mut fake = std::mem::take(&mut world.fake).locale(locale);
        for (key, value) in settings.as_object().unwrap() {
            fake = fake.setting(key, value.clone());
        }
        world.fake = fake;
    })
}

fn asked(world: &mut World) {
    let mut phone = Phone::new("phone-0009", "Pocket");
    let nonce = b64(&sha256("nonce"));
    let link = world.joins(&phone);
    let promise = commit("phone", &phone.public(), &nonce);
    world.greets(link, &mut phone, With::Ask(&promise)).unwrap();
    world.ask(link, &mut phone, "pair.reveal", json!({ "n": nonce }));
}

#[test]
fn every_page_passes_the_checks_in_both_languages() {
    assert_texts(MobileBridge::TEXT);
    for locale in LOCALES {
        world(locale, json!({ "enabled": false })).fake.audit(&page());
        world(locale, json!({ "enabled": true, "lan": false })).fake.audit(&page());
        world(locale, json!({ "enabled": true, "relay": true })).fake.audit(&page());
        let mut open = world(locale, json!({ "enabled": true, "discoverable": true }));
        open.fake.audit(&page());
        asked(&mut open);
        open.fake.audit(&page());
        open.fake.audit(&Surface::new(Point::Banner, "pair"));
        let mut relayed = world(locale, json!({ "enabled": true, "lan": false, "relay": true, RELAY[0].0: RELAY[0].1 }));
        relayed.fake.audit(&page());
        relayed.fake.fill(&page(), "access", json!("code"));
        relayed.fake.audit(&page());
        let mut taken = World::with(|world| {
            world.links.seen().refuses = Some(TAKEN);
            world.fake = std::mem::take(&mut world.fake).locale(locale).setting("enabled", true).setting("discoverable", true);
        });
        taken.fake.audit(&page());
        let mut refused = World::with(|world| {
            world.crypto.all().refused = true;
            world.fake = std::mem::take(&mut world.fake).locale(locale).setting("enabled", true);
        });
        refused.fake.audit(&page());
        let mut unread = World::with(|world| {
            world.secrets_silent = true;
            let fake = std::mem::take(&mut world.fake).system("macos").locale(locale).setting("enabled", true);
            world.fake = fake.setting("relay", true).setting("relayUrl", RELAY[0].1);
        });
        unread.fake.audit(&page());
        let (taken_over, _) = unread.pending("get").remove(0);
        unread.fake.fail(taken_over, "not-found", "nothing yet");
        while let Some((read, body)) = unread.pending("get").pop() {
            let code = if body["name"] == "relayAccessCode" { "os-permission" } else { "not-found" };
            unread.fake.fail(read, code, "no");
        }
        unread.fake.audit(&page());
    }
}

#[test]
fn a_paired_phone_shows_how_it_is_connected() {
    let mut world = World::new();
    let mut phone = Phone::new("phone-0001", "Pocket");
    let link = world.paired(&mut phone);
    world.fake.audit(&page());
    let texts = world.fake.texts(&page());
    assert!(texts.contains(&"Pocket #NE0001".to_owned()) && texts.contains(&"局域网".to_owned()));
    world.drops(link);
    assert!(world.fake.texts(&page()).contains(&"离线".to_owned()));
    phone.name = "New name".into();
    let link = world.accept("100.64.0.9");
    let room = world.desktop_id();
    world.message(link, &phone.join(&room));
    world.greets(link, &mut phone, With::Nothing).unwrap();
    assert!(!world.fake.texts(&page()).iter().any(|text| text.starts_with("New name")));
    world.says_ready(link, &mut phone);
    let texts = world.fake.texts(&page());
    assert!(texts.contains(&"Tailscale".to_owned()) && texts.contains(&"配对时叫「Pocket」".to_owned()));
}

#[test]
fn the_code_is_copied_without_a_trace() {
    let mut world = World::new();
    world.token();
    world.fake.audit(&page());
    let code = world.fake.plugin().shown_code().unwrap().to_owned();
    assert!(!format!("{:?}", world.fake.render(&page())).contains(&code));
    assert!(!world.fake.saved().unwrap().to_string().contains(&code));
    assert!(!world.fake.in_memory().unwrap().to_string().contains(&code));
    world.fake.click(&page(), "复制配对码");
    let (call, written) = world.pending("write").pop().unwrap();
    assert_eq!(written["unrecorded"], true);
    assert!(written.to_string().contains(&code));
    world.fake.reply(call, &());
    assert!(world.fake.texts(&page()).contains(&"已复制".to_owned()));
}

#[test]
fn no_secret_is_kept_with_the_plugin() {
    let mut world = World::relayed();
    world.token_over_relay();
    let mut phone = Phone::new("phone-0001", "A");
    let link = world.joins(&phone);
    let token = world.shown_code()["tk"].as_str().unwrap().to_owned();
    world.greets(link, &mut phone, With::Token(&token)).unwrap();
    world.says_ready(link, &mut phone);
    let kept = format!("{}{}", world.fake.saved().unwrap(), world.fake.in_memory().unwrap());
    assert!(!kept.contains(&token));
    let held: Vec<Vec<u8>> = world.crypto.all().kept.values().cloned().collect();
    assert!(!held.is_empty());
    for secret in held {
        assert!(!kept.contains(&b64(&secret)));
    }
    assert_eq!(world.fake.now(), NOW);
}
