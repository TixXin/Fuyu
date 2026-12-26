use fuyu_plugin::{Closed, Point, Surface};
use mobile_bridge::pairing::commit;
use serde_json::{Value, json};

use crate::world::phone::{Phone, With};
use crate::world::{World, page};

const ALLOW: &str = "码一致，允许";
const DENY: &str = "拒绝";

fn world() -> World {
    World::with(|world| world.fake = std::mem::take(&mut world.fake).setting("enabled", true).setting("discoverable", true))
}

fn nonce(phone: &Phone) -> String {
    mobile_bridge::wire::b64(&mobile_bridge::wire::sha256(&format!("nonce of {}", phone.id)))
}

fn banner() -> Surface {
    Surface::new(Point::Banner, "pair")
}

struct Asked {
    link: u64,
    promise: String,
}

fn asks(world: &mut World, phone: &mut Phone) -> Result<Asked, String> {
    let link = world.joins(phone);
    let promise = phone.promise(&nonce(phone));
    let welcome = world.greets(link, phone, With::Ask(&promise))?;
    assert_eq!(welcome["pair"]["v"], 2);
    assert!(welcome.get("endpoints").is_none() && welcome.get("wake").is_none());
    Ok(Asked { link, promise: welcome["pair"]["c"].as_str().unwrap().to_owned() })
}

fn reveals(world: &mut World, phone: &mut Phone, asked: &Asked) -> String {
    let own = nonce(phone);
    let answer = world.ask(asked.link, phone, "pair.reveal", json!({ "n": own }));
    let theirs = answer["r"]["n"].as_str().unwrap().to_owned();
    assert_eq!(commit("desktop", &world.desktop_public(), &theirs), asked.promise);
    phone.code(&own, &theirs)
}

fn devices(world: &World) -> usize {
    world.fake.saved().unwrap()["book"]["devices"].as_array().unwrap().len()
}

fn result(world: &mut World, phone: &mut Phone) -> Value {
    let said = world.heard(phone);
    said.into_iter().find(|said| said["n"] == "pair.result").expect("the phone hears how it ended")
}

#[test]
fn both_sides_have_to_say_yes_to_the_same_code() {
    let mut world = world();
    let mut phone = Phone::new("phone-0001", "Pocket");
    let asked = asks(&mut world, &mut phone).unwrap();
    assert!(world.fake.banner("pair").is_none());
    let code = reveals(&mut world, &mut phone, &asked);
    let shown = world.fake.banner("pair").unwrap();
    assert!(shown.title.contains("Pocket") && shown.body.contains(&code));
    let (id, frame) = phone.request("pair.confirm", json!({}));
    world.message(asked.link, &frame);
    assert!(world.answer(&mut phone, id).is_none());
    assert_eq!(devices(&world), 0);
    world.fake.click(&banner(), ALLOW);
    let answer = world.answer(&mut phone, id).unwrap();
    assert_eq!(answer["r"]["welcome"]["endpoints"]["lan"], json!(["ws://192.168.1.5:47821/ws"]));
    assert_eq!(devices(&world), 1);
    assert!(world.fake.banner("pair").is_none());
    assert_eq!(world.ask(asked.link, &mut phone, "desktop.about", json!({}))["ok"], true);
}

#[test]
fn allowing_first_waits_for_the_phone() {
    let mut world = world();
    let mut phone = Phone::new("phone-0001", "A");
    let asked = asks(&mut world, &mut phone).unwrap();
    reveals(&mut world, &mut phone, &asked);
    world.fake.click(&banner(), ALLOW);
    assert_eq!(devices(&world), 0);
    assert_eq!(world.ask(asked.link, &mut phone, "pair.confirm", json!({}))["ok"], true);
    assert_eq!(devices(&world), 1);
}

#[test]
fn before_it_is_paired_a_phone_reaches_nothing() {
    let mut world = world();
    let mut phone = Phone::new("phone-0001", "A");
    let asked = asks(&mut world, &mut phone).unwrap();
    assert_eq!(world.ask(asked.link, &mut phone, "agents.sessions", json!({}))["e"]["code"], "NOT_PAIRED");
    assert_eq!(world.ask(asked.link, &mut phone, "pair.confirm", json!({}))["e"]["code"], "BAD_STATE");
    reveals(&mut world, &mut phone, &asked);
    assert_eq!(world.ask(asked.link, &mut phone, "approvals.decide", json!({ "id": 1, "decision": "allow" }))["e"]["code"], "NOT_PAIRED");
    assert!(world.pending("sessions").is_empty() && world.awake.phones().is_empty());
}

#[test]
fn it_is_off_unless_it_was_turned_on_and_never_comes_through_a_relay() {
    let mut closed = World::new();
    let mut phone = Phone::new("phone-0001", "A");
    assert_eq!(asks(&mut closed, &mut phone).err().unwrap(), "pair-closed");
    let mut open = World::with(|world| {
        let fake = std::mem::take(&mut world.fake).setting("enabled", true).setting("discoverable", true);
        world.fake = fake.setting("relay", true).setting("relayUrl", "wss://relay.example/ws");
    });
    let room = open.links.seen().dials[0].name.clone();
    let link = open.dialed(&room);
    phone.shared = true;
    let promise = phone.promise(&nonce(&phone));
    assert_eq!(open.greets(link, &mut phone, With::Ask(&promise)).unwrap_err(), "pair-closed");
    assert!(open.closed().is_empty());
}

#[test]
fn a_nonce_that_does_not_fit_its_promise_ends_it() {
    let mut world = world();
    let mut phone = Phone::new("phone-0001", "A");
    let asked = asks(&mut world, &mut phone).unwrap();
    let other = nonce(&Phone::new("phone-0002", "B"));
    assert_eq!(world.ask(asked.link, &mut phone, "pair.reveal", json!({ "n": other }))["e"]["code"], "PAIR_COMMIT");
    assert_eq!(world.last_closed(), (4403, "commit".to_owned()));
    assert!(world.fake.banner("pair").is_none());
    assert_eq!(asks(&mut world, &mut phone).err().unwrap(), "rate-limited");
}

#[test]
fn a_no_on_the_computer_cools_the_phone_down() {
    let mut world = world();
    let mut phone = Phone::new("phone-0001", "A");
    let asked = asks(&mut world, &mut phone).unwrap();
    reveals(&mut world, &mut phone, &asked);
    world.fake.click(&banner(), DENY);
    assert_eq!(result(&mut world, &mut phone)["d"], json!({ "ok": false, "reason": "rejected" }));
    assert_eq!(world.last_closed(), (4403, "rejected".to_owned()));
    for wait in [15_000, 300_000, 900_000] {
        assert_eq!(asks(&mut world, &mut phone).err().unwrap(), "rate-limited");
        world.fake.pass(wait - 1);
        assert_eq!(asks(&mut world, &mut phone).err().unwrap(), "rate-limited");
        world.fake.pass(1);
        let asked = asks(&mut world, &mut phone).unwrap();
        reveals(&mut world, &mut phone, &asked);
        world.fake.close_banner("pair", Closed::Dismissed);
        world.sent();
    }
    assert_eq!(devices(&world), 0);
}

#[test]
fn waiting_too_long_is_a_no() {
    for (reveal, millis, reason) in [(false, 15_000, "timeout"), (true, 60_000, "rejected"), (true, 120_000, "timeout")] {
        let mut world = world();
        let mut phone = Phone::new("phone-0001", "A");
        let asked = asks(&mut world, &mut phone).unwrap();
        if reveal {
            reveals(&mut world, &mut phone, &asked);
        }
        if millis == 120_000 {
            world.fake.click(&banner(), ALLOW);
        }
        world.waits(millis);
        assert_eq!(result(&mut world, &mut phone)["d"]["reason"], reason);
        assert_eq!(world.last_closed(), (4403, reason.to_owned()));
        assert_eq!(devices(&world), 0);
        assert!(world.fake.banner("pair").is_none());
    }
}

#[test]
fn a_banner_that_goes_by_itself_allows_nothing() {
    let mut world = world();
    let mut phone = Phone::new("phone-0001", "A");
    let asked = asks(&mut world, &mut phone).unwrap();
    reveals(&mut world, &mut phone, &asked);
    world.fake.close_banner("pair", Closed::Expired);
    let (_, frame) = phone.request("pair.confirm", json!({}));
    world.message(asked.link, &frame);
    assert_eq!(devices(&world), 0);
    world.fake.click(&page(), ALLOW);
    assert_eq!(devices(&world), 1);
}

#[test]
fn a_phone_that_leaves_takes_the_question_with_it() {
    let mut world = world();
    let mut phone = Phone::new("phone-0001", "A");
    let asked = asks(&mut world, &mut phone).unwrap();
    reveals(&mut world, &mut phone, &asked);
    world.drops(asked.link);
    assert!(world.fake.banner("pair").is_none());
    let mut other = Phone::new("phone-0002", "B");
    let link = world.accept("192.168.1.99");
    let room = world.desktop_id();
    world.message(link, &other.join(&room));
    let promise = other.promise(&nonce(&other));
    assert!(world.greets(link, &mut other, With::Ask(&promise)).is_ok());
}

#[test]
fn cancelling_on_the_phone_is_no_offence() {
    let mut world = world();
    let mut phone = Phone::new("phone-0001", "A");
    let asked = asks(&mut world, &mut phone).unwrap();
    reveals(&mut world, &mut phone, &asked);
    assert_eq!(world.ask(asked.link, &mut phone, "pair.cancel", json!({}))["ok"], true);
    assert!(world.fake.banner("pair").is_none());
    assert_eq!(world.last_closed(), (4403, "cancelled".to_owned()));
    assert!(asks(&mut world, &mut phone).is_ok());
}

#[test]
fn one_phone_asks_at_a_time_and_an_old_answer_does_not_count() {
    let mut world = world();
    let mut phone = Phone::new("phone-0001", "A");
    let first = asks(&mut world, &mut phone).unwrap();
    let mut other = Phone::new("phone-0002", "B");
    assert_eq!(asks(&mut world, &mut other).err().unwrap(), "busy");
    reveals(&mut world, &mut phone, &first);
    let old = world.fake.banner("pair").unwrap().buttons[0].on.clone();
    world.ask(first.link, &mut phone, "pair.cancel", json!({}));
    let second = asks(&mut world, &mut other).unwrap();
    reveals(&mut world, &mut other, &second);
    world.fake.act(&banner(), fuyu_plugin::api::UserAct::new(old).with_list(None).with_row(None).with_value(None));
    let (_, frame) = other.request("pair.confirm", json!({}));
    world.message(second.link, &frame);
    assert_eq!(devices(&world), 0);
}

#[test]
fn an_old_phone_app_is_told_to_update() {
    let mut world = world();
    let mut phone = Phone::new("phone-0001", "Old one");
    let link = world.joins(&phone);
    assert_eq!(world.greets(link, &mut phone, With::OldAsk).unwrap_err(), "upgrade-required");
    assert!(world.fake.banner("outdated").unwrap().title.contains("Old one"));
}

#[test]
fn opening_the_plugin_again_ends_a_question() {
    let mut world = world();
    let mut phone = Phone::new("phone-0001", "A");
    let asked = asks(&mut world, &mut phone).unwrap();
    reveals(&mut world, &mut phone, &asked);
    world.reopen(&[("discoverable", json!(true))]);
    assert_eq!(world.last_closed(), (4403, "rejected".to_owned()));
    assert_eq!(devices(&world), 0);
}

#[test]
fn turning_it_off_ends_a_question() {
    let mut world = world();
    let mut phone = Phone::new("phone-0001", "A");
    let asked = asks(&mut world, &mut phone).unwrap();
    reveals(&mut world, &mut phone, &asked);
    world.fake.change_settings([("discoverable".to_owned(), json!(false))].into());
    assert!(world.fake.banner("pair").is_none() && world.lan.announced().is_none());
    assert_eq!(world.last_closed(), (4403, "rejected".to_owned()));
}
