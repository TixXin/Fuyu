use serde_json::json;
use std::time::{Duration, Instant};

use super::activity_parse::{parse, Field};
use super::activity_store::{Pending, Store, LINGER, MAX_ACTIVITIES, MAX_QUEUED_PRESSES, STALE};
use super::routes::route;
use super::switches::check_with;

fn put(store: &mut Store, id: &str, body: serde_json::Value, now: Instant) -> Result<super::activity_store::Activity, u16> {
    let patch = parse(&body).map_err(|error| error.status)?;
    store.put(id, patch, now, 1).map(|(activity, _)| activity).map_err(|error| error.status)
}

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
    assert_eq!(store.list().len(), MAX_ACTIVITIES);
}

#[test]
fn presses_queue_until_someone_takes_them() {
    let mut store = Store::default();
    let now = Instant::now();
    let buttons = json!([{ "id": "retry", "label": "Retry" }, { "id": "skip", "label": "Skip" }]);
    put(&mut store, "a", json!({ "source": "ci", "title": "Build", "buttons": buttons }), now).unwrap();
    assert_eq!(store.take("a"), Some(Pending::Waiting("running".into())));
    assert!(store.press("a", "nope").is_err());
    assert!(store.press("missing", "retry").is_err());
    store.press("a", "retry").unwrap();
    store.press("a", "skip").unwrap();
    assert_eq!(store.take("a"), Some(Pending::Pressed("retry".into())));
    assert_eq!(store.take("a"), Some(Pending::Pressed("skip".into())));
    for _ in 0..MAX_QUEUED_PRESSES + 2 {
        store.press("a", "retry").unwrap();
    }
    put(&mut store, "a", json!({ "buttons": [{ "id": "skip", "label": "Skip" }] }), now).unwrap();
    assert_eq!(store.take("a"), Some(Pending::Waiting("running".into())));
    put(&mut store, "a", json!({ "state": "success" }), now).unwrap();
    assert_eq!(store.take("a"), Some(Pending::Ended("success".into())));
    assert_eq!(store.take("missing"), None);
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
    assert_eq!(store.list().len(), 1);
    assert_eq!(store.next_deadline(), Some(start + STALE));
    assert!(store.expire(start + STALE));
    assert!(store.list().is_empty());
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
