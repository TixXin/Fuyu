use std::{
    io::Write,
    net::{TcpListener, TcpStream},
    sync::{atomic::AtomicBool, mpsc, Arc},
    time::Duration,
};

use chrono::{Local, TimeZone, Utc};
use serde_json::{json, Value};

use super::*;
use crate::calendar::{graph, graph_auth, ics::CalendarEvent, sources::MAX_SOURCES};

type Seen = (String, Option<String>, Option<String>);

fn serve(handler: impl Fn(&str, &str) -> Option<Value> + Send + 'static) -> (String, mpsc::Receiver<Seen>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let address = server.server_addr().to_ip().unwrap().to_string();
    let (sender, seen) = mpsc::channel();
    let shown = address.clone();
    std::thread::spawn(move || {
        while let Ok(Some(request)) = server.recv_timeout(Duration::from_millis(1500)) {
            let header = |name: &str| request.headers().iter().find(|header| header.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|header| header.value.to_string());
            let url = request.url().to_string();
            let _ = sender.send((url.clone(), header("Authorization"), header("Prefer")));
            let response = match handler(&shown, &url) {
                Some(body) => tiny_http::Response::from_string(body.to_string()).with_header(tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap()),
                None => tiny_http::Response::from_string("{}").with_status_code(404),
            };
            let _ = request.respond(response);
        }
    });
    (format!("http://{address}/v1.0"), seen)
}

fn event(id: &str, extra: Value) -> Value {
    let mut base = json!({
        "id": id,
        "iCalUId": format!("uid-{id}"),
        "subject": format!("会议 {id}"),
        "start": { "dateTime": "2026-12-11T09:00:00.0000000", "timeZone": "UTC" },
        "end": { "dateTime": "2026-12-11T10:00:00.0000000", "timeZone": "UTC" },
        "isAllDay": false,
        "isCancelled": false,
        "showAs": "busy",
        "location": { "displayName": "" },
        "bodyPreview": "",
        "responseStatus": { "response": "accepted" }
    });
    for (key, value) in extra.as_object().unwrap() {
        base[key] = value.clone();
    }
    base
}

fn first(page: &Value, calendar: &str) -> CalendarEvent {
    graph::events_of(page, calendar).0.remove(0)
}

#[test]
fn a_teams_meeting_becomes_an_event_with_its_join_link() {
    let page = json!({ "value": [event("a", json!({
        "onlineMeeting": { "joinUrl": "https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc/0?context=x" },
        "location": { "displayName": "Microsoft Teams Meeting" }
    }))] });
    let event = first(&page, "日历");
    assert_eq!((event.uid.as_str(), event.title.as_str(), event.calendar.as_str()), ("uid-a", "会议 a", "日历"));
    assert_eq!(event.start_ms, Utc.with_ymd_and_hms(2026, 12, 11, 9, 0, 0).unwrap().timestamp_millis());
    assert_eq!(event.end_ms - event.start_ms, 3_600_000);
    assert_eq!(event.meeting_link.as_deref(), Some("https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc/0?context=x"));
    assert_eq!(event.location.as_deref(), Some("Microsoft Teams Meeting"));
    assert!(!event.all_day && !event.declined && !event.free);
}

#[test]
fn a_join_link_is_found_in_the_location_or_the_body_when_graph_has_none() {
    let page = json!({ "value": [event("b", json!({ "bodyPreview": "入会 https://meeting.tencent.com/dm/abc123 请准时" }))] });
    assert_eq!(first(&page, "x").meeting_link.as_deref(), Some("https://meeting.tencent.com/dm/abc123"));
    let page = json!({ "value": [event("c", json!({ "onlineMeetingUrl": "http://insecure.example/j/1", "bodyPreview": "none" }))] });
    assert_eq!(first(&page, "x").meeting_link, None);
}

#[test]
fn declined_free_cancelled_and_idless_events_are_handled() {
    let page = json!({ "value": [
        event("d", json!({ "responseStatus": { "response": "declined" }, "showAs": "free", "iCalUId": null })),
        event("e", json!({ "isCancelled": true })),
        json!({ "subject": "no id" }),
    ] });
    let (events, next) = graph::events_of(&page, "x");
    assert_eq!(events.len(), 1);
    assert_eq!((events[0].uid.as_str(), events[0].declined, events[0].free), ("graph:d", true, true));
    assert_eq!(next, None);
    let more = json!({ "value": [], "@odata.nextLink": "https://graph.microsoft.com/v1.0/me/calendars/c/calendarView?$skiptoken=1" });
    assert_eq!(graph::events_of(&more, "x").1.as_deref(), Some("https://graph.microsoft.com/v1.0/me/calendars/c/calendarView?$skiptoken=1"));
}

#[test]
fn an_all_day_event_runs_from_local_midnight_to_local_midnight() {
    let page = json!({ "value": [event("f", json!({
        "isAllDay": true,
        "start": { "dateTime": "2026-12-12T00:00:00.0000000", "timeZone": "UTC" },
        "end": { "dateTime": "2026-12-13T00:00:00.0000000", "timeZone": "UTC" }
    }))] });
    let event = first(&page, "x");
    let midnight = |day| Local.with_ymd_and_hms(2026, 12, day, 0, 0, 0).unwrap().timestamp_millis();
    assert!(event.all_day);
    assert_eq!((event.start_ms, event.end_ms), (midnight(12), midnight(13)));
}

#[test]
fn calendars_keep_their_names_colors_and_the_twenty_calendar_cap() {
    let list = json!({ "value": [
        { "id": "1", "name": "日历", "hexColor": "#0078D4", "color": "lightBlue" },
        { "id": "2", "name": "生日", "hexColor": "", "color": "lightOrange" },
        { "id": "3", "name": "项目", "hexColor": "", "color": "auto" },
        { "id": "4", "name": "日历", "hexColor": "#00ff00" },
        { "name": "no id" },
    ] });
    let calendars = graph::calendars_of(&list);
    assert_eq!(calendars.len(), 4);
    let subs = graph::sub_calendars(&calendars);
    assert_eq!(
        subs,
        [
            SubCalendar { name: "日历".into(), color: Some("#0078d4".into()) },
            SubCalendar { name: "生日".into(), color: Some("#f59b4b".into()) },
            SubCalendar { name: "项目".into(), color: None },
        ]
    );
    let many = json!({ "value": (0..30).map(|n| json!({ "id": n.to_string(), "name": format!("c{n}") })).collect::<Vec<_>>() });
    assert_eq!(graph::calendars_of(&many).len(), 20);
    assert_eq!(graph::account_of(&json!({ "mail": null, "userPrincipalName": "me@contoso.com" })).as_deref(), Some("me@contoso.com"));
    assert_eq!(graph::account_of(&json!({ "mail": "me@outlook.com", "userPrincipalName": "x@y" })).as_deref(), Some("me@outlook.com"));
}

#[test]
fn only_links_on_the_same_host_are_followed() {
    let base = "https://graph.microsoft.com/v1.0";
    assert!(graph::follows(base, "https://graph.microsoft.com/v1.0/me/calendarView?$skiptoken=1"));
    assert!(!graph::follows(base, "https://evil.example/v1.0/me"));
    assert!(!graph::follows(base, "http://graph.microsoft.com/v1.0/me"));
    assert!(!graph::follows(base, "nonsense"));
}

fn calendars_page() -> Value {
    json!({ "value": [{ "id": "c1", "name": "日历", "hexColor": "#0078d4" }, { "id": "c2", "name": "生日", "hexColor": "" }] })
}

#[test]
fn a_sync_reads_every_calendar_page_with_the_token_and_utc_header() {
    let (base, seen) = serve(|address, url| {
        if url.starts_with("/v1.0/me/calendars?") {
            return Some(calendars_page());
        }
        if url.contains("/calendars/c1/calendarView") && url.contains("page=2") {
            return Some(json!({ "value": [event("p2", json!({}))] }));
        }
        if url.contains("/calendars/c1/calendarView") {
            assert!(url.contains("startDateTime=2026-11-01T00%3A00%3A00Z") && url.contains("%24select="), "{url}");
            return Some(json!({
                "value": [event("p1", json!({}))],
                "@odata.nextLink": format!("http://{address}/v1.0/me/calendars/c1/calendarView?page=2"),
            }));
        }
        if url.contains("/calendars/c2/calendarView") {
            return Some(json!({
                "value": [event("b1", json!({}))],
                "@odata.nextLink": "http://evil.example/steal",
            }));
        }
        None
    });
    let (from, to) = (Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap(), Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap());
    let (events, subs) = crate::claude_usage::block_on(graph::fetch(&base, "tok-123", "src-1", from, to)).unwrap();
    let names: Vec<(&str, &str)> = events.iter().map(|event| (event.uid.as_str(), event.calendar.as_str())).collect();
    assert_eq!(names, [("uid-p1", "日历"), ("uid-p2", "日历"), ("uid-b1", "生日")]);
    assert_eq!(subs.iter().map(|sub| sub.name.as_str()).collect::<Vec<_>>(), ["日历", "生日"]);
    let requests: Vec<Seen> = seen.try_iter().collect();
    assert!(requests.iter().all(|(_, auth, prefer)| auth.as_deref() == Some("Bearer tok-123") && prefer.as_deref() == Some("outlook.timezone=\"UTC\"")));
    assert!(!requests.iter().any(|(url, _, _)| url.contains("steal")));
}

#[test]
fn graph_answers_become_calendar_errors() {
    let (from, to) = (Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap(), Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap());
    let down = || {
        let (base, _) = serve(|_, _| None);
        base
    };
    let error = crate::claude_usage::block_on(graph::fetch(&down(), "t", "src-2", from, to)).unwrap_err();
    assert_eq!(error.code(), "calendar.status");
    let error = crate::claude_usage::block_on(graph::fetch("http://127.0.0.1:1/v1.0", "t", "src-2", from, to)).unwrap_err();
    assert_eq!(error.code(), "calendar.unreachable");
    let shown = serde_json::to_string(&error).unwrap();
    assert!(!shown.contains("127.0.0.1"), "{shown}");
}

#[test]
fn the_authorize_address_carries_pkce_and_the_read_only_scopes() {
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let url = reqwest::Url::parse(&authorize_url("11111111-2222-3333-4444-555555555555", "http://127.0.0.1:5000/callback", "st4te", verifier).unwrap()).unwrap();
    assert_eq!(url.host_str(), Some("login.microsoftonline.com"));
    assert_eq!(url.path(), "/common/oauth2/v2.0/authorize");
    let query: std::collections::BTreeMap<_, _> = url.query_pairs().into_owned().collect();
    assert_eq!(query["code_challenge"], "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    assert_eq!(query["code_challenge_method"], "S256");
    assert_eq!(query["scope"], "offline_access User.Read Calendars.Read");
    assert_eq!((query["response_type"].as_str(), query["state"].as_str(), query["prompt"].as_str()), ("code", "st4te", "select_account"));
    assert_eq!(query["redirect_uri"], "http://127.0.0.1:5000/callback");
    assert!(!query.values().any(|value| value.contains(verifier)));
}

#[test]
fn the_callback_must_carry_our_state_and_refusals_get_their_own_codes() {
    let line = |query: &str| format!("GET /callback?{query} HTTP/1.1");
    assert_eq!(code_from(&line("code=abc&state=s1"), "s1").unwrap().as_deref(), Some("abc"));
    assert_eq!(code_from("GET /favicon.ico HTTP/1.1", "s1").unwrap(), None);
    assert_eq!(code_from("", "s1").unwrap(), None);
    assert_eq!(code_from(&line("code=abc&state=other"), "s1").unwrap_err().code(), "calendar.graphAuthFailed");
    assert_eq!(code_from(&line("code=abc"), "s1").unwrap_err().code(), "calendar.graphAuthFailed");
    assert_eq!(code_from(&line("state=s1"), "s1").unwrap_err().code(), "calendar.graphAuthFailed");
    assert_eq!(code_from(&line("error=access_denied&state=s1"), "s1").unwrap_err().code(), "calendar.graphAuthCancelled");
    assert_eq!(code_from(&line("error=admin_consent_required&state=s1"), "s1").unwrap_err().code(), "calendar.graphConsentRequired");
    assert_eq!(code_from(&line("error=server_error&error_description=boom&state=s1"), "s1").unwrap_err().code(), "calendar.graphAuthFailed");
}

fn browser(port: u16, target: &'static str) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        use std::io::Read;
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(stream, "GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut reply = String::new();
        let _ = stream.read_to_string(&mut reply);
        reply
    })
}

#[test]
fn the_loopback_page_hands_over_the_code_and_tells_the_browser() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let real = browser(port, "/callback?code=the-code&state=s2");
    let cancel = AtomicBool::new(false);
    assert_eq!(wait_for_code(&listener, "s2", &cancel, Duration::from_secs(5)).unwrap(), "the-code");
    let reply = real.join().unwrap();
    assert!(reply.starts_with("HTTP/1.1 200") && reply.contains("已授权"), "{reply}");
}

#[test]
fn a_wrong_state_ends_the_wait_and_a_cancel_or_a_timeout_say_so() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let forged = browser(port, "/callback?code=x&state=forged");
    assert_eq!(wait_for_code(&listener, "s3", &AtomicBool::new(false), Duration::from_secs(5)).unwrap_err().code(), "calendar.graphAuthFailed");
    assert!(forged.join().unwrap().starts_with("HTTP/1.1 400"));
    let quiet = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    assert_eq!(wait_for_code(&quiet, "s", &AtomicBool::new(false), Duration::from_millis(150)).unwrap_err().code(), "calendar.graphAuthTimeout");
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let waiter = std::thread::spawn(move || wait_for_code(&quiet, "s", &flag, Duration::from_secs(30)));
    cancel.store(true, std::sync::atomic::Ordering::Release);
    assert_eq!(waiter.join().unwrap().unwrap_err().code(), "calendar.graphAuthCancelled");
}

fn token_answer(access: &str, refresh: Option<&str>, expires_in: u64) -> Value {
    let mut body = json!({ "access_token": access, "token_type": "Bearer", "expires_in": expires_in, "scope": "Calendars.Read" });
    if let Some(refresh) = refresh {
        body["refresh_token"] = json!(refresh);
    }
    body
}

type Bodies = Arc<std::sync::Mutex<Vec<String>>>;

fn counted(answers: Vec<Result<Value, UserError>>) -> (impl FnMut(String, String) -> std::future::Ready<Result<Value, UserError>>, Bodies) {
    let bodies = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sent = bodies.clone();
    let mut answers = answers.into_iter();
    (
        move |_url, body| {
            sent.lock().unwrap().push(body);
            std::future::ready(answers.next().unwrap())
        },
        bodies,
    )
}

#[test]
fn the_access_token_is_kept_in_memory_and_renewed_before_it_runs_out() {
    let secret = secret_json("refresh-1");
    let (post, bodies) = counted(vec![Ok(token_answer("access-1", Some("refresh-2"), 3600))]);
    let first = crate::claude_usage::block_on(access_token("mem-1", &secret, "cid", post)).unwrap();
    assert_eq!((first.token.as_str(), first.rotated.as_deref()), ("access-1", Some("refresh-2")));
    let sent = bodies.lock().unwrap()[0].clone();
    assert!(sent.contains("grant_type=refresh_token") && sent.contains("refresh_token=refresh-1") && sent.contains("client_id=cid"), "{sent}");
    let (never, asked) = counted(vec![]);
    let again = crate::claude_usage::block_on(access_token("mem-1", &secret, "cid", never)).unwrap();
    assert_eq!((again.token.as_str(), again.rotated), ("access-1", None));
    assert!(asked.lock().unwrap().is_empty());

    let (post, _) = counted(vec![Ok(token_answer("short-1", None, 200)), Ok(token_answer("short-2", None, 200))]);
    let mut post = post;
    let first = crate::claude_usage::block_on(access_token("mem-2", &secret, "cid", &mut post)).unwrap();
    let second = crate::claude_usage::block_on(access_token("mem-2", &secret, "cid", &mut post)).unwrap();
    assert_eq!((first.token.as_str(), first.rotated.as_deref(), second.token.as_str()), ("short-1", None, "short-2"));
}

#[test]
fn a_token_that_ran_out_while_the_computer_slept_is_renewed() {
    let secret = secret_json("refresh-1");
    let start = 1_800_000_000_000;
    let minute = 60_000;
    let (mut post, _) = counted(vec![Ok(token_answer("before", None, 3600)), Ok(token_answer("after", None, 3600))]);
    let mut token_at = |now_ms: i64| crate::claude_usage::block_on(access_token_at(now_ms, "mem-5", &secret, "cid", &mut post)).unwrap().token;
    assert_eq!(token_at(start), "before");
    assert_eq!(token_at(start + 50 * minute), "before");
    assert_eq!(token_at(start + 8 * 60 * minute), "after");
}

fn bearer_server(accepted: &'static str) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let address = server.server_addr().to_ip().unwrap().to_string();
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        while let Ok(Some(request)) = server.recv_timeout(Duration::from_millis(1500)) {
            let sent = request.headers().iter().find(|header| header.field.equiv("Authorization")).map(|header| header.value.to_string()).unwrap_or_default();
            let status = if sent == format!("Bearer {accepted}") { 200 } else { 401 };
            log.lock().unwrap().push(sent);
            let _ = request.respond(tiny_http::Response::from_string(json!({ "value": [] }).to_string()).with_status_code(status));
        }
    });
    (format!("http://{address}/v1.0"), seen)
}

#[test]
fn a_refused_token_is_replaced_once_and_the_read_goes_on() {
    let secret = secret_json("refresh-1");
    let range = (Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap(), Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap());
    for (id, accepted, read) in [("mem-6", "new", true), ("mem-7", "neither", false)] {
        let (base, seen) = bearer_server(accepted);
        let (mut post, bodies) = counted(vec![Ok(token_answer("old", None, 3600)), Ok(token_answer("new", None, 3600))]);
        crate::claude_usage::block_on(access_token(id, &secret, "cid", &mut post)).unwrap();
        let answer = crate::claude_usage::block_on(graph::read_from(&base, id, &secret, "cid", range, &mut post));
        assert_eq!(answer.is_ok(), read, "{id}");
        assert_eq!(*seen.lock().unwrap(), ["Bearer old", "Bearer new"], "{id}");
        assert_eq!(bodies.lock().unwrap().len(), 2, "{id}");
    }
}

#[test]
fn a_revoked_sign_in_asks_for_a_new_login_and_forgets_the_old_token() {
    let secret = secret_json("refresh-1");
    let (post, _) = counted(vec![Ok(token_answer("fine", None, 3600))]);
    crate::claude_usage::block_on(access_token("mem-3", &secret, "cid", post)).unwrap();
    graph_auth::forget_access("mem-3");
    for error in ["invalid_grant", "interaction_required", "consent_required"] {
        let (post, _) = counted(vec![Ok(json!({ "error": error, "error_description": "AADSTS70000" }))]);
        let failure = crate::claude_usage::block_on(access_token("mem-3", &secret, "cid", post)).err().unwrap();
        assert_eq!(failure.code(), "calendar.graphReauth", "{error}");
    }
    let (post, bodies) = counted(vec![]);
    assert_eq!(crate::claude_usage::block_on(access_token("mem-4", "{}", "cid", post)).err().unwrap().code(), "calendar.graphReauth");
    assert!(bodies.lock().unwrap().is_empty());
}

#[test]
fn signing_in_trades_the_code_for_an_account_and_its_calendars() {
    let (base, seen) = serve(|_, url| {
        if url.starts_with("/v1.0/me?") {
            return Some(json!({ "displayName": "Ann", "mail": "ann@outlook.com", "userPrincipalName": "ann@outlook.com" }));
        }
        if url.starts_with("/v1.0/me/calendars?") {
            return Some(calendars_page());
        }
        None
    });
    let (post, bodies) = counted(vec![Ok(token_answer("acc", Some("ref"), 3600))]);
    let done = crate::claude_usage::block_on(finish(&base, "cid", "the-code", "http://127.0.0.1:1/callback", "the-verifier", post)).unwrap();
    assert_eq!((done.account.as_str(), done.refresh.as_str(), done.access.as_str()), ("ann@outlook.com", "ref", "acc"));
    assert_eq!(done.calendars.iter().map(|sub| sub.name.as_str()).collect::<Vec<_>>(), ["日历", "生日"]);
    let sent = bodies.lock().unwrap()[0].clone();
    for part in ["grant_type=authorization_code", "code=the-code", "code_verifier=the-verifier", "client_id=cid"] {
        assert!(sent.contains(part), "{part} in {sent}");
    }
    assert!(seen.try_iter().all(|(_, auth, _)| auth.as_deref() == Some("Bearer acc")));

    for (answer, code) in [
        (json!({ "error": "access_denied" }), "calendar.graphAuthCancelled"),
        (json!({ "error": "invalid_grant" }), "calendar.graphAuthFailed"),
        (token_answer("acc", None, 3600), "calendar.graphAuthFailed"),
        (json!({ "token_type": "Bearer" }), "calendar.graphAuthFailed"),
    ] {
        let (post, _) = counted(vec![Ok(answer)]);
        let failure = crate::claude_usage::block_on(finish(&base, "cid", "c", "r", "v", post)).err().unwrap();
        assert_eq!(failure.code(), code);
    }
}

fn saved(id: &str, kind: SourceKind, username: &str) -> CalendarSource {
    CalendarSource { id: id.into(), kind, name: id.into(), url: String::new(), host: "h".into(), username: username.into(), calendars: Vec::new() }
}

#[test]
fn a_new_account_is_added_and_the_same_account_is_refreshed_in_place() {
    let subs = vec![SubCalendar { name: "日历".into(), color: None }];
    let mut list = vec![saved("cal-1", SourceKind::Caldav, "ann@outlook.com")];
    let added = merge_source(&mut list, None, "ann@outlook.com", Some(" 工作 "), subs.clone(), "cal-2".into()).unwrap();
    assert_eq!((added.id.as_str(), added.name.as_str(), added.kind, added.host.as_str(), added.url.as_str()), ("cal-2", "工作", SourceKind::MicrosoftGraph, "graph.microsoft.com", ""));
    let again = merge_source(&mut list, None, "ANN@outlook.com", None, Vec::new(), "cal-3".into()).unwrap();
    assert_eq!((again.id.as_str(), list.len(), again.calendars.len()), ("cal-2", 2, 0));
    let by_id = merge_source(&mut list, Some("cal-2"), "other@outlook.com", None, subs, "cal-4".into()).unwrap();
    assert_eq!((by_id.id.as_str(), by_id.username.as_str(), list.len()), ("cal-2", "other@outlook.com", 2));
    let unnamed = merge_source(&mut list, None, "bob@contoso.com", Some("  "), Vec::new(), "cal-5".into()).unwrap();
    assert_eq!(unnamed.name, "bob@contoso.com");
    let json = serde_json::to_string(&list).unwrap();
    assert!(json.contains("\"kind\":\"microsoftGraph\"") && !json.to_lowercase().contains("token"), "{json}");
}

#[test]
fn what_changes_while_the_sign_in_is_stored_stays_changed() {
    let dir = std::env::temp_dir().join(format!("fuyu-graph-keep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for id in ["gone", "stays"] {
        sources::add(&dir, &saved(id, SourceKind::Ics, ""), "https://a").unwrap();
    }
    let keep = |new_id: &str, meanwhile: &dyn Fn()| {
        keep_account(&dir, None, "ann@outlook.com", None, &[], new_id.into(), |_| {
            meanwhile();
            Ok(())
        })
    };
    keep("cal-1", &|| {
        sources::remove(&dir, "gone").unwrap();
        sources::add(&dir, &saved("new", SourceKind::Ics, ""), "https://b").unwrap();
    })
    .unwrap();
    assert_eq!(keep("cal-2", &|| {}).unwrap().id, "cal-1");
    let ids: Vec<String> = sources::read(&dir).unwrap().into_iter().map(|source| source.id).collect();
    assert_eq!(ids, ["stays", "new", "cal-1"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_calendar_limit_still_applies_to_microsoft_accounts() {
    let mut list: Vec<CalendarSource> = (0..MAX_SOURCES).map(|n| saved(&format!("c{n}"), SourceKind::Ics, "")).collect();
    let error = merge_source(&mut list, None, "ann@outlook.com", None, Vec::new(), "new".into()).unwrap_err();
    assert_eq!(error.code(), "calendar.tooMany");
}

#[test]
fn the_stored_secret_holds_only_the_refresh_token() {
    let secret = secret_json("r-token");
    assert_eq!(refresh_of(&secret).as_deref(), Some("r-token"));
    assert_eq!(serde_json::from_str::<Value>(&secret).unwrap(), json!({ "refreshToken": "r-token", "tenantId": "common" }));
    assert_eq!(refresh_of("not json"), None);
    assert_eq!(refresh_of("{\"refreshToken\":\"\"}"), None);
    assert!(valid_client_id("0a1b2c3d-4e5f-6789-abcd-ef0123456789"));
    assert!(!valid_client_id("") && !valid_client_id("your-client-id") && !valid_client_id("0a1b2c3d-4e5f-6789-abcd-ef012345678z"));
    assert_eq!(not_configured().code(), "calendar.graphNotConfigured");
}

#[test]
fn the_host_lists_a_microsoft_account_by_name_without_its_mail_address() {
    let mut source = saved("cal-9", SourceKind::MicrosoftGraph, "ann@outlook.com");
    source.host = "graph.microsoft.com".into();
    let shown = serde_json::to_value(crate::calendar::snapshot::CalendarSources::from(vec![source])).unwrap();
    assert_eq!(shown, json!({ "sources": [{ "id": "cal-9", "kind": "microsoftGraph", "name": "cal-9", "host": "graph.microsoft.com" }] }));
}
