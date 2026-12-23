use serde_json::json;
use std::{
    thread,
    time::{Duration, Instant},
};

use super::activities;
use super::activity_parse::{parse, Field};
use super::activity_store::{Origin, Pending, Store, LINGER, MAX_ACTIVITIES, MAX_PLUGIN_ACTIVITIES, MAX_QUEUED_PRESSES, STALE};
use super::routes::route;
use super::switches::check_with;

fn put_as(store: &mut Store, origin: &Origin, id: &str, body: serde_json::Value, now: Instant) -> Result<super::activity_store::Activity, u16> {
    let patch = parse(&body).map_err(|error| error.status)?;
    store.put(origin, id, patch, now, 1).map(|(activity, _)| activity).map_err(|error| error.status)
}

fn put(store: &mut Store, id: &str, body: serde_json::Value, now: Instant) -> Result<super::activity_store::Activity, u16> {
    put_as(store, &Origin::LocalApi, id, body, now)
}

fn plugin(id: &str) -> Origin {
    Origin::Plugin(id.into())
}

const LOCAL: Origin = Origin::LocalApi;

#[test]
fn routes_map_activity_paths() {
    let call = route("PUT", "/v1/activities/build-1", br#"{"title":"Build"}"#).unwrap();
    assert_eq!(call.method, "activities.put");
    assert_eq!(call.params, json!({ "id": "build-1", "activity": { "title": "Build" } }));
    assert!(!call.writes);
    assert_eq!(route("DELETE", "/v1/activities/a", b"").unwrap().method, "activities.remove");
    assert_eq!(route("GET", "/v1/activities", b"").unwrap().method, "activities.list");
    let wait = route("GET", "/v1/activities/a/wait?timeout=30", b"").unwrap();
    assert_eq!(wait.params, json!({ "id": "a", "timeout": 30 }));
    assert_eq!(route("POST", "/v1/activities/a", b"").unwrap_err().status, 405);
    assert_eq!(route("PUT", "/v1/activities/a", b"[1]").unwrap_err().status, 400);
}

#[test]
fn activities_follow_the_messages_switch() {
    assert_eq!(check_with("activities.put", |plugin| plugin != "messages").unwrap_err().status, 503);
    assert!(check_with("activities.put", |_| true).is_ok());
}

#[test]
fn parse_checks_every_field() {
    assert_eq!(parse(&json!({ "colour": "red" })).unwrap_err().status, 400);
    assert_eq!(parse(&json!({ "source": "CI" })).unwrap_err().status, 400);
    assert_eq!(parse(&json!({ "title": "" })).unwrap_err().status, 400);
    assert_eq!(parse(&json!({ "title": "x".repeat(121) })).unwrap_err().status, 400);
    assert_eq!(parse(&json!({ "progress": 1.5 })).unwrap_err().status, 400);
    assert_eq!(parse(&json!({ "progress": "0.5" })).unwrap_err().status, 400);
    assert_eq!(parse(&json!({ "state": "paused" })).unwrap_err().status, 400);
    assert_eq!(parse(&json!({ "state": null })).unwrap_err().status, 400);
    assert_eq!(parse(&json!({ "icon": "https://example.com/a.png" })).unwrap_err().status, 400);
    let four = json!([{ "id": "a", "label": "A" }, { "id": "b", "label": "B" }, { "id": "c", "label": "C" }, { "id": "d", "label": "D" }]);
    assert_eq!(parse(&json!({ "buttons": four })).unwrap_err().status, 400);
    let twins = json!([{ "id": "a", "label": "A" }, { "id": "a", "label": "B" }]);
    assert_eq!(parse(&json!({ "buttons": twins })).unwrap_err().status, 400);
    assert_eq!(parse(&json!({ "buttons": [{ "id": "A", "label": "A" }] })).unwrap_err().status, 400);
    assert_eq!(parse(&json!({ "buttons": [{ "id": "a", "label": "A", "url": "x" }] })).unwrap_err().status, 400);
    let patch = parse(&json!({ "progress": null, "body": "", "buttons": [] })).unwrap();
    assert_eq!(patch.progress, Field::Clear);
    assert_eq!(patch.body, Field::Clear);
    assert_eq!(patch.buttons, Field::Clear);
    assert_eq!(parse(&json!({})).unwrap().progress, Field::Keep);
}

#[test]
fn a_new_activity_needs_a_source_and_a_title() {
    let mut store = Store::default();
    let now = Instant::now();
    assert_eq!(put(&mut store, "a", json!({ "title": "Build" }), now), Err(400));
    assert_eq!(put(&mut store, "a", json!({ "source": "ci" }), now), Err(400));
    assert_eq!(put(&mut store, "bad id", json!({ "source": "ci", "title": "Build" }), now), Err(400));
    let activity = put(&mut store, "a", json!({ "source": "ci", "title": "Build" }), now).unwrap();
    assert_eq!(activity.state, "running");
    assert_eq!(activity.name, "ci");
    assert_eq!(activity.progress, None);
}

#[test]
fn updates_keep_what_they_leave_out() {
    let mut store = Store::default();
    let now = Instant::now();
    let buttons = json!([{ "id": "stop", "label": "Stop" }]);
    put(&mut store, "a", json!({ "source": "ci", "title": "Build", "name": "CI", "body": "step 1", "progress": 0.2, "icon": "build", "buttons": buttons }), now).unwrap();
    let next = put(&mut store, "a", json!({ "progress": 0.6 }), now).unwrap();
    assert_eq!((next.title.as_str(), next.name.as_str(), next.body.as_deref()), ("Build", "CI", Some("step 1")));
    assert_eq!((next.progress, next.icon.as_deref(), next.buttons.len()), (Some(0.6), Some("build"), 1));
    let cleared = put(&mut store, "a", json!({ "progress": null, "buttons": [], "name": null }), now).unwrap();
    assert_eq!((cleared.progress, cleared.buttons.len(), cleared.name.as_str()), (None, 0, "ci"));
    assert_eq!(put(&mut store, "a", json!({ "source": "other" }), now), Err(409));
}

#[test]
fn the_island_holds_a_limited_number_of_activities() {
    let mut store = Store::default();
    let now = Instant::now();
    for index in 0..MAX_ACTIVITIES {
        put(&mut store, &format!("a{index}"), json!({ "source": "ci", "title": "Build" }), now).unwrap();
    }
    assert_eq!(put(&mut store, "extra", json!({ "source": "ci", "title": "Build" }), now), Err(429));
    assert!(put(&mut store, "a0", json!({ "progress": 0.5 }), now).is_ok());
    assert_eq!(store.list(None).len(), MAX_ACTIVITIES);
}

#[test]
fn presses_queue_until_someone_takes_them() {
    let mut store = Store::default();
    let now = Instant::now();
    let buttons = json!([{ "id": "retry", "label": "Retry" }, { "id": "skip", "label": "Skip" }]);
    put(&mut store, "a", json!({ "source": "ci", "title": "Build", "buttons": buttons }), now).unwrap();
    assert_eq!(store.take(&LOCAL, "a"), Some(Pending::Waiting("running".into())));
    assert!(store.press("local-api/ci", "a", "nope").is_err());
    assert!(store.press("local-api/ci", "missing", "retry").is_err());
    store.press("local-api/ci", "a", "retry").unwrap();
    store.press("local-api/ci", "a", "skip").unwrap();
    assert_eq!(store.take(&LOCAL, "a"), Some(Pending::Pressed("retry".into())));
    assert_eq!(store.take(&LOCAL, "a"), Some(Pending::Pressed("skip".into())));
    for _ in 0..MAX_QUEUED_PRESSES + 2 {
        store.press("local-api/ci", "a", "retry").unwrap();
    }
    put(&mut store, "a", json!({ "buttons": [{ "id": "skip", "label": "Skip" }] }), now).unwrap();
    assert_eq!(store.take(&LOCAL, "a"), Some(Pending::Waiting("running".into())));
    put(&mut store, "a", json!({ "state": "success" }), now).unwrap();
    assert_eq!(store.take(&LOCAL, "a"), Some(Pending::Ended("success".into())));
    assert_eq!(store.take(&LOCAL, "missing"), None);
}

#[test]
fn finished_activities_leave_soon_and_idle_ones_later() {
    let mut store = Store::default();
    let start = Instant::now();
    put(&mut store, "done", json!({ "source": "ci", "title": "Build", "state": "failed" }), start).unwrap();
    put(&mut store, "idle", json!({ "source": "ci", "title": "Download" }), start).unwrap();
    assert_eq!(store.next_deadline(), Some(start + LINGER));
    assert!(!store.expire(start + LINGER - Duration::from_millis(1)));
    assert!(store.expire(start + LINGER));
    assert_eq!(store.list(None).len(), 1);
    assert_eq!(store.next_deadline(), Some(start + STALE));
    assert!(store.expire(start + STALE));
    assert!(store.list(None).is_empty());
    assert_eq!(store.next_deadline(), None);
}

#[test]
fn one_source_cannot_flood_updates() {
    let mut store = Store::default();
    let now = Instant::now();
    put(&mut store, "a", json!({ "source": "ci", "title": "Build" }), now).unwrap();
    let mut limited = false;
    for _ in 0..400 {
        if put(&mut store, "a", json!({ "progress": 0.5 }), now) == Err(429) {
            limited = true;
            break;
        }
    }
    assert!(limited);
    assert!(put(&mut store, "a", json!({ "progress": 0.5 }), now + Duration::from_secs(61)).is_ok());
}

#[test]
fn plugins_and_the_local_api_keep_apart_activities_with_the_same_id() {
    let mut store = Store::default();
    let now = Instant::now();
    let buttons = json!([{ "id": "stop", "label": "Stop" }]);
    let mine = put(&mut store, "build", json!({ "source": "ci", "title": "CI", "buttons": buttons }), now).unwrap();
    let theirs = put_as(&mut store, &plugin("github"), "build", json!({ "title": "Run", "buttons": buttons }), now).unwrap();
    assert_eq!((mine.sender.as_str(), theirs.sender.as_str(), theirs.source.as_str(), theirs.name.as_str()), ("local-api/ci", "github", "github", "github"));
    assert_eq!(put_as(&mut store, &plugin("github"), "x", json!({ "source": "ci", "title": "Run" }), now), Err(400));
    assert_eq!(store.list(Some(&LOCAL)).len(), 1);
    assert_eq!(store.list(Some(&plugin("github"))).len(), 1);
    assert_eq!(store.press("github", "build", "stop"), Ok(plugin("github")));
    assert_eq!(store.take(&plugin("github"), "build"), Some(Pending::Waiting("running".into())));
    assert_eq!(store.press("local-api/ci", "build", "stop"), Ok(LOCAL));
    assert_eq!(store.take(&LOCAL, "build"), Some(Pending::Pressed("stop".into())));
    assert!(store.press("weather", "build", "stop").is_err());
    assert!(store.remove(&plugin("weather"), "build").is_none());
    assert!(store.clear(|origin| *origin == LOCAL));
    assert_eq!(store.list(None).len(), 1);
    assert!(!store.clear(|origin| *origin == plugin("weather")));
    assert!(store.clear(|origin| matches!(origin, Origin::Plugin(_))));
    assert!(store.list(None).is_empty());
}

#[test]
fn each_plugin_has_its_own_limit() {
    let mut store = Store::default();
    let now = Instant::now();
    for index in 0..MAX_PLUGIN_ACTIVITIES {
        put_as(&mut store, &plugin("a"), &format!("a{index}"), json!({ "title": "Build" }), now).unwrap();
    }
    assert_eq!(put_as(&mut store, &plugin("a"), "extra", json!({ "title": "Build" }), now), Err(429));
    assert!(put_as(&mut store, &plugin("b"), "extra", json!({ "title": "Build" }), now).is_ok());
    for index in 0..MAX_ACTIVITIES {
        put(&mut store, &format!("l{index}"), json!({ "source": "ci", "title": "Build" }), now).unwrap();
    }
    assert_eq!(put(&mut store, "extra", json!({ "source": "cd", "title": "Build" }), now), Err(429));
}

fn wait_in_background(id: &str, seconds: u64, already: usize) -> thread::JoinHandle<serde_json::Value> {
    let params = json!({ "id": id, "timeout": seconds });
    let handle = thread::spawn(move || activities::handle("activities.wait", &params).unwrap());
    let deadline = Instant::now() + Duration::from_secs(5);
    while activities::waiting(id) != already + 1 {
        assert!(Instant::now() < deadline, "the request did not start waiting");
        thread::sleep(Duration::from_millis(5));
    }
    handle
}

fn put_with_a_button(id: &str) {
    let activity = json!({ "source": "ci", "title": "Deploy", "buttons": [{ "id": "go", "label": "Go" }] });
    activities::handle("activities.put", &json!({ "id": id, "activity": activity })).unwrap();
}

#[test]
fn a_press_goes_to_the_latest_wait_not_to_one_whose_client_left() {
    let id = "latest-wait";
    put_with_a_button(id);
    let mut left: Vec<_> = (0..6).map(|index| wait_in_background(id, 60, index)).collect();
    let latest = wait_in_background(id, 60, 6);
    activities::press("local-api/ci", id, "go").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !latest.is_finished() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(latest.is_finished(), "an older wait took the press");
    assert_eq!(latest.join().unwrap(), json!({ "event": "pressed", "button": "go" }));
    assert!(left.iter().all(|wait| !wait.is_finished()));
    activities::press("local-api/ci", id, "go").unwrap();
    let next = left.pop().unwrap();
    assert_eq!(next.join().unwrap(), json!({ "event": "pressed", "button": "go" }), "with the latest gone the one before it is next");
    activities::handle("activities.remove", &json!({ "id": id })).unwrap();
    for wait in left {
        assert_eq!(wait.join().unwrap()["event"], "ended");
    }
}

#[test]
fn a_press_left_behind_by_a_finished_wait_reaches_the_one_still_waiting() {
    let id = "press-left-behind";
    put_with_a_button(id);
    let older = wait_in_background(id, 60, 0);
    let latest = wait_in_background(id, 60, 1);
    activities::press("local-api/ci", id, "go").unwrap();
    activities::press("local-api/ci", id, "go").unwrap();
    assert_eq!(latest.join().unwrap()["event"], "pressed");
    assert_eq!(older.join().unwrap()["event"], "pressed");
    activities::handle("activities.remove", &json!({ "id": id })).unwrap();
}
