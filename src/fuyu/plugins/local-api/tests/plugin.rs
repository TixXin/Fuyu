mod support;

use std::collections::BTreeMap;

use fuyu_plugin::api::Caller;
use fuyu_plugin::view::Amount;
use fuyu_plugin::{Closed, Point, Surface};
use fuyu_system_base::timer::Due;
use fuyu_system_data::fs::KnownDirs;
use fuyu_system_input::clipboard::Clipboard as _;
use fuyu_system_net::http_server::{Gone, HttpServer, HttpServerV1, Why};
use local_api::config::is_valid_token;
use local_api::services::{CommandsV1, TimerV1};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use support::{EnvHarness, RenewingHttp};

#[test]
fn startup_writes_only_its_own_config_recovers_pending_requests_and_stops_cleanly() {
    let mut env = EnvHarness::new();
    let pre_token = "1111222233334444555566667777888899990000aaaabbbbccccddddeeeeffff";
    env.fs.inner.put(
        "C:/Users/me/.fuyu/local-api.json",
        serde_json::to_vec_pretty(&json!({
            "enabled": false,
            "allowWrite": false,
            "allowNotify": false,
            "allowActivities": false,
            "port": 39271,
            "token": pre_token,
        }))
        .unwrap(),
    );
    let pending_req = env.make_request("GET", "/v1/health", "", "", pre_token);
    let pending_id = pending_req.id;
    env.http.wait_for_answer(pending_req);

    let mut fake = env.build("en").start();
    let cfg = env.saved_config();
    assert!(cfg.enabled);
    assert_eq!(cfg.port, 39_271);
    assert_eq!(cfg.token, pre_token, "valid saved token is preserved across restarts");
    assert!(
        env.fs
            .inner
            .file("C:/Users/me/AppData/Roaming/com.tixxin.fuyu/local-api.json")
            .is_none(),
        "a data folder elsewhere must not touch the installed app's file"
    );

    let (status, health) = env.answer_for(pending_id).expect("pending request answered on start");
    assert_eq!(status, 200);
    assert_eq!(health["data"]["app"], json!("Fuyu"));

    fake.stop();
    assert!(env.saved_config().enabled, "an idle stop leaves the port and the file as they are");
}

#[test]
fn todos_notes_notify_activities_asks_and_clipboard_work_end_to_end() {
    let mut env = EnvHarness::new();
    let mut fake = env.build("en").start();
    let token = env.saved_config().token;

    let (st, blocked) = env.send_sync(&mut fake, "POST", "/v1/todos", "", r#"{"title":"Buy tea"}"#, &token);
    assert_eq!(st, 403);
    assert_eq!(blocked["ok"], json!(false));

    fake.change_settings(BTreeMap::from([
        ("allowWrite".into(), json!(true)),
        ("allowNotify".into(), json!(true)),
        ("allowActivities".into(), json!(true)),
        ("allowClipboardRead".into(), json!(true)),
    ]));

    let (st, added) = env.send_sync(
        &mut fake,
        "POST",
        "/v1/todos",
        "",
        r#"{"title":"Buy tea","source":"ci","externalId":"t+1"}"#,
        &token,
    );
    assert_eq!((st, &added["data"]["title"]), (200, &json!("Buy tea")));
    let todo_id = added["data"]["id"].as_str().unwrap().to_owned();

    let (st, patched) = env.send_sync(
        &mut fake,
        "PATCH",
        &format!("/v1/todos/{todo_id}"),
        "",
        r#"{"completed":true}"#,
        &token,
    );
    assert_eq!((st, &patched["data"]["completed"]), (200, &json!(true)));

    let (st, note_res) = env.send_sync(
        &mut fake,
        "PUT",
        "/v1/note",
        "",
        r#"{"append":"Shipped v0.1"}"#,
        &token,
    );
    assert_eq!((st, &note_res["data"]["note"]), (200, &json!("Shipped v0.1")));

    env.commands.set_on("@fuyu/todos", false);
    fake.emit(CommandsV1::changed(), &());
    assert_eq!(
        env.send_sync(&mut fake, "GET", "/v1/todos", "", "", &token).0,
        503
    );
    env.commands.set_on("@fuyu/todos", true);
    fake.emit(CommandsV1::changed(), &());

    let (st, shown) = env.send_sync(
        &mut fake,
        "POST",
        "/v1/notify",
        "",
        r#"{"source":"ci","name":"CI","title":"All green","body":"0 warnings"}"#,
        &token,
    );
    assert_eq!((st, &shown["data"]["shown"]), (200, &json!(true)));
    assert!(fake.banner("notice").is_some());

    let manage = Surface::new(Point::Settings, "manage");
    fake.toggle(&manage, "CI (ci)", false);
    let (st, muted) = env.send_sync(
        &mut fake,
        "POST",
        "/v1/notify",
        "",
        r#"{"source":"ci","title":"Quiet"}"#,
        &token,
    );
    assert_eq!((st, &muted["data"]["shown"]), (200, &json!(false)));

    let (st, _) = env.send_sync(
        &mut fake,
        "PUT",
        "/v1/activities/build-1",
        "",
        r#"{"source":"ci","title":"Compiling","progress":0.5,"buttons":[{"id":"pause","label":"Pause"}]}"#,
        &token,
    );
    assert_eq!(st, 200);
    let trail = fake.trail("activity").expect("collapsed activity trail");
    assert_eq!(trail.progress, Some(Amount::Value(0.5)));

    let wait_req = env.send_async(&mut fake, "GET", "/v1/activities/build-1/wait", "timeout=30", "", &token);
    assert!(env.answer_for(wait_req).is_none());

    let act_banner = Surface::new(Point::Banner, "activity");
    fake.click(&act_banner, "Pause");
    let (st, wait_ans) = env.answer_for(wait_req).expect("waiter woken by click");
    assert_eq!((st, &wait_ans["data"]), (200, &json!({ "event": "pressed", "button": "pause" })));

    let wait_req_2 = env.send_async(&mut fake, "GET", "/v1/activities/build-1/wait", "timeout=30", "", &token);
    fake.change_settings(BTreeMap::from([("allowActivities".into(), json!(false))]));
    assert!(fake.trail("activity").is_none());
    let (_, ended_ans) = env.answer_for(wait_req_2).expect("waiter ended when allowActivities turned off");
    assert_eq!(ended_ans["data"]["event"], json!("ended"));

    let main = Surface::new(Point::IslandPage, "main");
    let ask_req = env.send_async(
        &mut fake,
        "POST",
        "/v1/ask",
        "",
        r#"{"source":"deploy-bot","cwd":"/srv/app","title":"Deploy to prod?","allowText":true}"#,
        &token,
    );
    assert!(fake.banner("ask").is_some());
    fake.click(&main, "Always allow this caller");
    fake.type_into(&main, "ask-reply-1", "ship after canary");
    fake.click(&main, "Yes");
    let (st, ask_ans) = env.answer_for(ask_req).expect("ask answered");
    assert_eq!(
        (st, &ask_ans["data"]),
        (
            200,
            &json!({
                "status": "answered",
                "option": "yes",
                "text": "ship after canary"
            })
        )
    );

    let gone_req = env.send_async(
        &mut fake,
        "POST",
        "/v1/ask",
        "",
        r#"{"source":"deploy-bot","title":"Still there?"}"#,
        &token,
    );
    assert!(fake.banner("ask").is_some());
    fake.emit(HttpServerV1::gone(), &Gone { id: gone_req, why: Why::Away });
    assert!(fake.banner("ask").is_none());

    let banner_dismiss_req = env.send_async(
        &mut fake,
        "POST",
        "/v1/ask",
        "",
        r#"{"source":"deploy-bot","title":"Close me?"}"#,
        &token,
    );
    fake.close_banner("ask", Closed::Dismissed);
    let (_, dismiss_ans) = env.answer_for(banner_dismiss_req).expect("dismissed ask answered");
    assert_eq!(dismiss_ans["data"], json!({ "status": "unanswered" }));

    let entry_id = env.history.add("secret deployment command");
    let (st, listed_clip) = env.send_sync(&mut fake, "GET", "/v1/clipboard", "limit=5", "", &token);
    assert_eq!(st, 200);
    assert_eq!(listed_clip["data"]["items"][0]["id"], json!(entry_id));

    let deny_clip_req = env.send_async(
        &mut fake,
        "POST",
        &format!("/v1/clipboard/{entry_id}"),
        "",
        r#"{"action":"delete","source":"helper","name":"Helper"}"#,
        &token,
    );
    let ask_banner = Surface::new(Point::Banner, "ask");
    fake.click(&ask_banner, "Don't allow");
    let (_, denied_clip) = env.answer_for(deny_clip_req).expect("denied");
    assert_eq!(denied_clip["data"], json!({ "status": "denied", "changed": false }));
    assert_eq!(
        env.send_sync(&mut fake, "GET", "/v1/clipboard", "", "", &token).1["data"]["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let pin_req = env.send_async(
        &mut fake,
        "POST",
        &format!("/v1/clipboard/{entry_id}"),
        "",
        r#"{"action":"pin"}"#,
        &token,
    );
    fake.click(&Surface::new(Point::Banner, "ask"), "Allow");
    assert_eq!(
        env.answer_for(pin_req).unwrap().1["data"],
        json!({ "status": "allowed", "changed": true })
    );

    let del_req = env.send_async(
        &mut fake,
        "POST",
        &format!("/v1/clipboard/{entry_id}"),
        "",
        r#"{"action":"delete"}"#,
        &token,
    );
    fake.click(&Surface::new(Point::Banner, "ask"), "Allow");
    assert_eq!(
        env.answer_for(del_req).unwrap().1["data"],
        json!({ "status": "allowed", "changed": true })
    );
    assert!(
        env.send_sync(&mut fake, "GET", "/v1/clipboard", "", "", &token).1["data"]["items"]
            .as_array()
            .unwrap()
            .is_empty(),
        "favorite entry unpinned and deleted after user confirmation"
    );

    let saved_state = serde_json::to_string(&fake.stop()).unwrap();
    assert!(!saved_state.contains("ship after canary"));
    assert!(!saved_state.contains("secret deployment command"));
    assert!(!saved_state.contains(&token));
}

#[test]
fn token_copy_is_unrecorded_never_shown_in_ui_and_regeneration_guards_failed_writes() {
    let mut env = EnvHarness::new();
    let mut fake = env.build("en").start();
    let original_token = env.saved_config().token;
    assert!(is_valid_token(&original_token));

    let main = Surface::new(Point::IslandPage, "main");
    let manage = Surface::new(Point::Settings, "manage");
    for text_piece in fake.texts(&main).into_iter().chain(fake.texts(&manage)) {
        assert!(!text_piece.contains(&original_token), "token must never appear in UI text");
    }

    fake.click(&manage, "Copy token");
    let formats = match std::pin::pin!(env.clipboard.formats(Caller::default(), ())).poll(
        &mut std::task::Context::from_waker(std::task::Waker::noop()),
    ) {
        std::task::Poll::Ready(Ok(fmt)) => fmt,
        _ => panic!("formats"),
    };
    assert!(formats.private, "copied token must be marked unrecorded/private");

    env.fs.fail_write_at("C:/Users/me/.fuyu/local-api.json", true);
    fake.click(&manage, "Regenerate token");
    assert_eq!(
        fake.asking(&manage),
        vec!["Regenerate now? The old token will stop working".to_owned()]
    );
    fake.click(&manage, "Regenerate now? The old token will stop working");
    assert_eq!(env.saved_config().token, original_token);
    assert_eq!(
        env.send_sync(&mut fake, "GET", "/v1/health", "", "", &original_token).0,
        200,
        "when saving fails, old token keeps working"
    );

    env.fs.fail_write_at("C:/Users/me/.fuyu/local-api.json", false);
    fake.click(&manage, "Regenerate token");
    fake.click(&manage, "Regenerate now? The old token will stop working");

    let renewed_token = env.saved_config().token;
    assert_ne!(renewed_token, original_token);
    assert_eq!(
        env.send_sync(&mut fake, "GET", "/v1/health", "", "", &original_token).0,
        401
    );
    assert_eq!(
        env.send_sync(&mut fake, "GET", "/v1/health", "", "", &renewed_token).0,
        200
    );
}

#[test]
fn a_gateway_token_that_does_not_change_is_reported_as_a_failure() {
    for stuck in [true, false] {
        let env = EnvHarness::new();
        let http = Arc::new(RenewingHttp::default());
        http.same_token.store(stuck, Ordering::SeqCst);
        http.unmount_fails.store(!stuck, Ordering::SeqCst);
        let http_api: Arc<dyn HttpServer> = http.clone();
        let mut fake = env.build("en").serve::<HttpServerV1>(http_api).start();

        let manage = Surface::new(Point::Settings, "manage");
        fake.click(&manage, "Regenerate token");
        fake.click(&manage, "Regenerate now? The old token will stop working");

        let main = Surface::new(Point::IslandPage, "main");
        let shown = [fake.texts(&manage), fake.texts(&main)].concat().join("\n");
        assert!(shown.contains("The token was not replaced"), "{shown}");
        assert!(!shown.contains("Access token regenerated"), "{shown}");
    }
}

#[test]
fn an_unrecognized_data_folder_starts_nothing_and_writes_nothing() {
    let env = EnvHarness::new();
    env.fs.inner.set_known(KnownDirs {
        home: Some("C:/Users/me".into()),
        config: Some("C:/Users/me/AppData/Roaming".into()),
        data: Some("D:/somewhere/else".into()),
        ..Default::default()
    });
    let mut fake = env.build("en").start();
    let manage = Surface::new(Point::Settings, "manage");
    let shown = fake.texts(&manage).join("\n");
    assert!(shown.contains("is not recognized"), "{shown}");
    for path in [
        "C:/Users/me/.fuyu/local-api.json",
        "C:/Users/me/AppData/Roaming/com.tixxin.fuyu/local-api.json",
        "local-api.json",
    ] {
        assert!(env.fs.inner.file(path).is_none(), "{path}");
    }
}

#[test]
fn regenerating_a_gateway_token_remounts_so_the_old_one_is_refused() {
    let env = EnvHarness::new();
    let http = Arc::new(RenewingHttp::default());
    let http_api: Arc<dyn HttpServer> = http.clone();
    let mut fake = env.build("en").serve::<HttpServerV1>(http_api).start();
    assert_eq!(env.saved_config().token, RenewingHttp::token(1));

    let manage = Surface::new(Point::Settings, "manage");
    fake.click(&manage, "Regenerate token");
    fake.click(&manage, "Regenerate now? The old token will stop working");

    assert_eq!(http.unmounts.load(Ordering::SeqCst), 1);
    assert_eq!(http.mounts.load(Ordering::SeqCst), 2);
    assert_eq!(env.saved_config().token, RenewingHttp::token(2));
}

#[test]
fn a_waiting_question_survives_an_idle_stop_and_its_request_is_taken_once() {
    let mut env = EnvHarness::new();
    let mut fake = env.build("en").start();
    let token = env.saved_config().token;
    let ask = env.make_request("POST", "/v1/ask", "", r#"{"source":"codex","title":"Deploy?"}"#, &token);
    env.http.wait_for_answer(ask.clone());
    fake.emit(HttpServerV1::request(), &ask);
    let state = fake.stop();
    assert!(env.answer_for(ask.id).is_none(), "an idle stop answers nobody");

    let mut woken = env.build("en").state(state).start();
    woken.emit(HttpServerV1::request(), &ask);
    let main = Surface::new(Point::IslandPage, "main");
    assert_eq!(woken.texts(&main).iter().filter(|text| text.contains("Deploy?")).count(), 1);
    woken.click(&main, "Yes");
    assert_eq!(env.answer_for(ask.id).expect("answered").1["data"]["status"], json!("answered"));
}

#[test]
fn live_activities_and_agent_status_come_back_after_an_idle_stop() {
    let mut env = EnvHarness::new();
    let mut fake = env.build("en").start();
    let token = env.saved_config().token;
    let allowed = [("allowWrite".into(), json!(true)), ("allowActivities".into(), json!(true))];
    fake.change_settings(BTreeMap::from(allowed));
    let put = r#"{"source":"ci","title":"Building","progress":0.4,"buttons":[{"id":"stop","label":"Stop"}]}"#;
    assert_eq!(env.send_sync(&mut fake, "PUT", "/v1/activities/build-1", "", put, &token).0, 200);
    let report = r#"{"phase":"running","title":"Indexing"}"#;
    assert_eq!(env.send_sync(&mut fake, "PUT", "/v1/agent-status/aider", "", report, &token).0, 200);
    let before = env.send_sync(&mut fake, "GET", "/v1/activities", "", "", &token).1;
    let state = fake.stop();
    let kept = fake.in_memory().cloned().expect("kept in memory");

    let mut woken = env
        .build("en")
        .state(state)
        .memory(kept.clone())
        .setting("allowWrite", true)
        .setting("allowActivities", true)
        .start();
    let after = env.send_sync(&mut woken, "GET", "/v1/activities", "", "", &token).1;
    assert_eq!(after, before);
    assert_eq!(woken.in_memory(), Some(&kept));
}

#[test]
fn legacy_settings_import_once_and_retry_when_incomplete() {
    let env = EnvHarness::new();
    let old_token = "aaaa1111bbbb2222cccc3333dddd4444eeee5555ffff66667777888899990000";
    env.legacy.set_home("C:/Users/me/OldFuyu");
    env.fs.inner.put(
        "C:/Users/me/OldFuyu/local-api.json",
        serde_json::to_vec(&json!({
            "enabled": true,
            "allowWrite": true,
            "allowNotify": true,
            "allowActivities": false,
            "port": 45123,
            "token": old_token,
        }))
        .unwrap(),
    );
    env.legacy.put("fuyu-plugin-notice-mutes", r#"["local-api/ci-bot","noisy"]"#);
    env.legacy.put(
        "fuyu-agent-ask-callers",
        r#"[{"source":"claude","cwd":"C:/repo"}]"#,
    );
    env.legacy.put("fuyu-clipboard-settings", r#"{"localApiRead":true}"#);
    env.legacy.set_incomplete(true);

    let mut first = env.build("en").start();
    assert_eq!(env.legacy.carried().get("allowWrite"), Some(&json!(true)));
    assert_eq!(env.legacy.carried().get("allowClipboardRead"), Some(&json!(true)));
    let state_after_incomplete = first.stop();
    assert_eq!(state_after_incomplete["imported_legacy"], json!(false));

    env.legacy.set_incomplete(false);
    let mut second = env.build("en").state(state_after_incomplete).start();
    let state_after_complete = second.stop();
    assert_eq!(state_after_complete["imported_legacy"], json!(true));
    assert_eq!(state_after_complete["preferred_port"], json!(45_123));
    assert!(
        state_after_complete["muted_sources"]
            .as_array()
            .unwrap()
            .contains(&json!("ci-bot"))
    );
    assert!(
        state_after_complete["allowed_callers"]
            .as_array()
            .unwrap()
            .contains(&json!("claude · C:/repo"))
    );
}

#[test]
fn timer_due_expires_lingering_activities_and_pending_asks() {
    let mut env = EnvHarness::new();
    let mut fake = env
        .build("en")
        .setting("allowActivities", true)
        .start();
    let token = env.saved_config().token;

    env.send_sync(
        &mut fake,
        "PUT",
        "/v1/activities/done-job",
        "",
        r#"{"source":"ci","title":"Finished","state":"success"}"#,
        &token,
    );
    assert!(fake.trail("activity").is_some());

    let ask_id = env.send_async(
        &mut fake,
        "POST",
        "/v1/ask",
        "",
        r#"{"source":"ci","title":"Quick?","timeoutSeconds":5}"#,
        &token,
    );

    fake.pass(10_000);
    fake.emit(
        TimerV1::due(),
        &Due {
            id: "local-api-tick".into(),
            seq: 1,
            due_ms: 0,
            fired_ms: 0,
            missed: false,
        },
    );
    assert!(fake.trail("activity").is_none());
    let (st, ans) = env.answer_for(ask_id).expect("ask timed out cleanly");
    assert_eq!((st, &ans["data"]), (200, &json!({ "status": "unanswered" })));
}
