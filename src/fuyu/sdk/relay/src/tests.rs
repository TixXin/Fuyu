use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::agents;
use crate::message::{ReplyHead, Request, VERSION, new_id};
use crate::pending::{Arrival, Card, Pending, Refusal, digest};
use crate::{Buttons, Client, Decision, Endpoint, Outcome, Summary, HOOK_SHELLS, Shell, bash_hook, frame, home_of_program, os, plain_hook, statusline_bash_hook, unquoted_hook};
use serde_json::{Value, json};

const LONG: Duration = Duration::from_secs(120);

fn request(command: &str) -> Request {
    Request {
        version: VERSION,
        id: new_id().unwrap(),
        channel: "approval".to_owned(),
        args: vec!["codex".to_owned()],
        wait: true,
        body: command.as_bytes().to_vec(),
        ..Request::default()
    }
}

#[test]
fn a_reconnect_keeps_the_card_and_its_clock() {
    let mut pending = Pending::new(None, LONG);
    let asked = request("ls");
    let Arrival::New(card) = pending.arrive(&asked, agents::read(&asked), 1_000) else { panic!("no card") };
    pending.away(&asked.id, 5_000);
    assert!(matches!(pending.arrive(&asked, agents::read(&asked), 9_000), Arrival::Again));
    assert!(pending.lapsed(60_000).is_empty());
    assert_eq!(pending.decide(&asked.id, &card.digest, Decision::HandBack, 121_000), Err(Refusal::Late));
    assert_eq!(pending.lapsed(121_000), vec![asked.id.clone()]);
}

#[test]
fn a_full_memory_never_drops_a_request_that_is_still_waiting() {
    let mut pending = Pending::new(None, LONG);
    let first = request("ls");
    let Arrival::New(card) = pending.arrive(&first, agents::read(&first), 0) else { panic!("no card") };
    for _ in 0..4100 {
        let next = request("ls");
        let Arrival::New(shown) = pending.arrive(&next, agents::read(&next), 0) else { panic!("no card") };
        pending.decide(&next.id, &shown.digest, Decision::HandBack, 1).unwrap();
        pending.delivered(&next.id);
    }
    assert_eq!(pending.decide(&first.id, &card.digest, Decision::HandBack, 2), Ok(()));
}

#[test]
fn a_relay_that_stays_away_loses_its_card() {
    let mut pending = Pending::new(None, LONG);
    let asked = request("ls");
    pending.arrive(&asked, agents::read(&asked), 1_000);
    pending.away(&asked.id, 2_000);
    assert_eq!(pending.decide(&asked.id, &digest(&asked), Decision::HandBack, 3_000), Err(Refusal::Away));
    assert!(pending.lapsed(16_000).is_empty());
    assert_eq!(pending.lapsed(17_000), vec![asked.id.clone()]);
    assert!(matches!(pending.arrive(&asked, agents::read(&asked), 18_000), Arrival::Answered(None)));
}

#[test]
fn a_card_nobody_answered_is_handed_back_in_the_agents_own_words() {
    for agent in ["trae", "traeCn", "droid"] {
        let mut pending = Pending::new(None, LONG);
        let mut asked = request("{\"session_id\":\"s\",\"tool_name\":\"Bash\",\"tool_input\":{}}");
        asked.args = vec![agent.to_owned()];
        pending.arrive(&asked, agents::read(&asked), 1_000);
        assert_eq!(pending.lapsed(121_000), vec![asked.id.clone()]);
        let answer = pending.answer(&asked.id).flatten().unwrap_or_default();
        assert!(String::from_utf8(answer).unwrap().contains(r#""permissionDecision":"ask""#), "{agent}");
    }
}

#[test]
fn a_request_that_is_not_text_cannot_be_answered_for() {
    let mut pending = Pending::new(None, LONG);
    let mut asked = request("");
    asked.body = b"{\"session_id\":\"s\",\"tool_name\":\"ExitPlanMode\",\"tool_input\":{\"plan\":\"a\xffb\"}}".to_vec();
    let Arrival::New(card) = pending.arrive(&asked, agents::read(&asked), 1_000) else { panic!("no card") };
    let answer = Decision::Answer(b"yes".to_vec());
    assert_eq!(pending.decide(&asked.id, &card.digest, answer, 2_000), Err(Refusal::Unsupported));
    assert_eq!(pending.decide(&asked.id, &card.digest, Decision::HandBack, 2_000), Ok(()));
}

#[test]
fn an_id_cannot_be_used_for_other_content_or_twice() {
    let mut pending = Pending::new(None, LONG);
    let asked = request("ls");
    let Arrival::New(card) = pending.arrive(&asked, agents::read(&asked), 0) else { panic!("no card") };
    let mut changed = asked.clone();
    changed.body = b"rm -rf /".to_vec();
    assert!(matches!(pending.arrive(&changed, agents::read(&changed), 1), Arrival::Refused));
    assert_ne!(digest(&changed), card.digest);
    pending.decide(&asked.id, &card.digest, Decision::Answer(b"allow".to_vec()), 2).unwrap();
    assert!(matches!(pending.arrive(&asked, agents::read(&asked), 3), Arrival::Answered(Some(answer)) if answer == b"allow"));
    pending.delivered(&asked.id);
    assert!(matches!(pending.arrive(&asked, agents::read(&asked), 4), Arrival::Refused));
    assert_eq!(pending.decide(&asked.id, &card.digest, Decision::HandBack, 5), Err(Refusal::Settled));
}

#[test]
fn a_restarted_app_keeps_the_arrival_time() {
    let home = std::env::temp_dir().join(format!("fuyu-relay-test-{}", new_id().unwrap()));
    std::fs::create_dir_all(&home).unwrap();
    let asked = request("ls");
    Pending::new(Some(&home), LONG).arrive(&asked, agents::read(&asked), 1_000);
    let Arrival::New(card) = Pending::new(Some(&home), LONG).arrive(&asked, agents::read(&asked), 50_000) else { panic!("no card") };
    assert_eq!(card.arrived_ms, 1_000);
    let mut other = asked.clone();
    other.body = b"other".to_vec();
    Pending::new(Some(&home), LONG).arrive(&asked, agents::read(&asked), 1_000);
    assert!(matches!(Pending::new(Some(&home), LONG).arrive(&other, agents::read(&other), 50_000), Arrival::Refused));
    std::fs::remove_dir_all(home).ok();
}

#[test]
fn a_hook_names_every_program_in_full_and_quotes_the_path() {
    let plain = plain_hook(r"C:\Windows\system32", r"C:\Users\a b\it's\bin\fuyu.exe", &["relay", "approval", "codex"]);
    assert!(plain.starts_with("C:/Windows/system32/WindowsPowerShell/v1.0/powershell.exe -NoProfile "));
    assert!(plain.contains("& 'C:/Users/a b/it''s/bin/fuyu.exe' relay approval codex"));
    let percent = plain_hook(r"C:\Windows\system32", r"C:\a%TEMP%\$x\bin\fuyu.exe", &["relay"]);
    assert!(percent.contains("('C:/a'+[char]37+'TEMP'+[char]37+'/'+[char]36+'x/bin/fuyu.exe')"));
    assert_eq!(
        bash_hook(r"C:\a's\bin\fuyu.exe", &["relay", "running"]),
        r"[ -f 'C:/a'\''s/bin/fuyu.exe' ] && 'C:/a'\''s/bin/fuyu.exe' relay running 2>/dev/null; exit 0"
    );
}

#[test]
fn a_hook_without_quotes_is_only_made_when_nothing_needs_them() {
    let args = ["relay", "approval", "qwen"];
    assert_eq!(unquoted_hook(r"C:\AB~1\fuyu.exe", &args).as_deref(), Some("C:/AB~1/fuyu.exe relay approval qwen"));
    for program in [r"C:\a b\fuyu.exe", r"C:\R&D\fuyu.exe", "D:/$(x)/bin/fuyu.exe", "C:/a%TEMP%/fuyu.exe", ""] {
        assert_eq!(unquoted_hook(program, &args), None, "{program}");
    }
    assert_eq!(unquoted_hook("C:/a/fuyu.exe", &["relay", "a b"]), None);
}

#[test]
fn only_an_agent_known_to_take_bash_gets_a_hook_for_bash() {
    let written = |shell: Shell| HOOK_SHELLS.iter().filter(|(_, one)| *one == shell).map(|(id, _)| *id).collect::<Vec<_>>();
    assert_eq!(written(Shell::Bash), ["claudeCode"]);
    assert_eq!(written(Shell::Unquoted), ["qwen"]);
    for agent in ["codex", "cursor", "kimiCode", "droid", "zcode", "antigravity", "trae", "traeCn", "copilot", "grok", "@me/own"] {
        assert_eq!(Shell::of(agent), Shell::Any, "{agent}");
    }
    let mut ids: Vec<&str> = HOOK_SHELLS.iter().map(|(id, _)| *id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), HOOK_SHELLS.len());
}

#[test]
fn words_a_shell_would_read_are_quoted() {
    let args = ["a b", "$(x)", "it's"];
    let line = bash_hook("C:/a/fuyu.exe", &args);
    assert!(line.contains(r"'a b' '$(x)' 'it'\''s'"), "{line}");
    let line = statusline_bash_hook("C:/a/fuyu.exe", "C:/a/next.txt", "a;b");
    assert!(line.contains("relay statusline 'a;b' "), "{line}");
}

#[test]
fn only_a_relay_in_bin_has_a_home() {
    let home = std::path::Path::new("x").join("home");
    assert_eq!(home_of_program(&home.join("bin").join("fuyu.exe")), Some(home.clone()));
    assert_eq!(home_of_program(&home.join("fuyu.exe")), None);
}

fn asked(agent: &str, body: &Value) -> Request {
    Request { args: vec![agent.to_owned()], body: body.to_string().into_bytes(), ..request("") }
}

fn command() -> Value {
    json!({ "session_id": "s", "cwd": "D:/work", "tool_name": "Bash", "tool_input": { "command": "ls -a" } })
}

fn carded(request: &Request) -> (Pending, Card) {
    let mut pending = Pending::new(None, LONG);
    let Arrival::New(card) = pending.arrive(request, agents::read(request), 0) else { panic!("no card") };
    (pending, *card)
}

fn said(agent: &str, body: &Value, decision: Decision) -> Option<Value> {
    let request = asked(agent, body);
    let (mut pending, card) = carded(&request);
    pending.decide(&request.id, &card.digest, decision, 1).unwrap();
    pending.answer(&request.id).unwrap().map(|bytes| serde_json::from_slice(&bytes).unwrap())
}

#[test]
fn a_card_reads_the_request_for_the_island() {
    let (_, card) = carded(&asked("claudeCode", &command()));
    let summary = Summary { agent: "claudeCode".into(), tool: "Bash".into(), text: "ls -a".into(), folder: "D:/work".into() };
    assert!(card.show);
    assert_eq!(card.summary, summary);
    assert_eq!(card.buttons, Buttons { allow: true, deny: true });
    let text = |input: Value| {
        let body = json!({ "session_id": "s", "tool_name": "T", "tool_input": input });
        carded(&asked("codex", &body)).1.summary.text
    };
    assert_eq!(text(json!({ "command": ["bash", "-lc", "ls"] })), "bash -lc ls");
    assert_eq!(text(json!({ "file_path": "a.rs", "new_string": "x" })), "a.rs");
    assert_eq!(text(json!({ "anything": 1 })), "");
}

#[test]
fn every_agent_gets_its_own_words() {
    let allow = json!({ "hookSpecificOutput": {
        "hookEventName": "PermissionRequest", "decision": { "behavior": "allow" } } });
    let deny = |reason: &str| {
        json!({ "hookSpecificOutput": {
            "hookEventName": "PermissionRequest", "decision": { "behavior": "deny", "message": reason } } })
    };
    for agent in ["claudeCode", "codex", "workbuddy", "qoder", "codebuddy", "qwen", "zcode"] {
        assert_eq!(said(agent, &command(), Decision::Allow), Some(allow.clone()), "{agent}");
        assert_eq!(said(agent, &command(), Decision::Deny(None)), Some(deny("Denied in Fuyu")), "{agent}");
        assert_eq!(said(agent, &command(), Decision::Deny(Some(" not now ".into()))), Some(deny("not now")));
        assert_eq!(said(agent, &command(), Decision::HandBack), None, "{agent}");
        assert_eq!(said(agent, &command(), Decision::Silent), None, "{agent}");
    }
    for agent in ["trae", "traeCn", "droid"] {
        let permission =
            |decision| said(agent, &command(), decision).unwrap()["hookSpecificOutput"]["permissionDecision"].clone();
        assert_eq!(permission(Decision::Allow), "allow");
        assert_eq!(permission(Decision::Deny(None)), "deny");
        assert_eq!(permission(Decision::HandBack), "ask");
        assert_eq!(said(agent, &command(), Decision::Silent), None, "{agent}");
    }
    assert_eq!(said("dsh", &command(), Decision::Allow).unwrap()["outcome"], "allowed-once");
    assert_eq!(said("dsh", &command(), Decision::Deny(None)).unwrap()["outcome"], "rejected");
    assert_eq!(said("copilot", &command(), Decision::Allow), Some(json!({ "behavior": "allow" })));
    assert_eq!(said("copilot", &command(), Decision::Deny(None)).unwrap()["behavior"], "deny");
}

#[test]
fn an_allowed_plan_carries_its_text_back() {
    let plan = json!({ "session_id": "s", "tool_name": "ExitPlanMode", "tool_input": { "plan": "do it" } });
    let allowed = said("claudeCode", &plan, Decision::Allow).unwrap();
    assert_eq!(allowed["hookSpecificOutput"]["decision"]["updatedInput"], json!({ "plan": "do it" }));
    let other = said("qwen", &plan, Decision::Allow).unwrap();
    assert_eq!(other["hookSpecificOutput"]["decision"], json!({ "behavior": "allow" }));
}

#[test]
fn what_cannot_be_allowed_is_refused_and_can_still_be_handed_back() {
    let question = json!({ "session_id": "s", "tool_name": "AskUserQuestion", "tool_input": {} });
    let mut asks_later = asked("claudeCode", &command());
    asks_later.args.push("question".to_owned());
    let mut another_channel = asked("claudeCode", &command());
    another_channel.channel = "ask".to_owned();
    let mut broken = asked("claudeCode", &command());
    broken.body = b"not json".to_vec();
    for (refused, shown) in [
        (asked("claudeCode", &question), false),
        (asked("cursor", &command()), false),
        (asks_later, false),
        (another_channel, false),
        (asked("claudeCode", &json!({ "session_id": "s" })), true),
        (asked("someoneElse", &command()), true),
        (broken, true),
    ] {
        let (mut pending, card) = carded(&refused);
        assert_eq!(card.show, shown, "{refused:?}");
        assert_eq!(card.buttons, Buttons::default(), "{refused:?}");
        let allow = pending.decide(&refused.id, &card.digest, Decision::Allow, 1);
        assert_eq!(allow, Err(Refusal::Unsupported));
        let deny = pending.decide(&refused.id, &card.digest, Decision::Deny(None), 1);
        assert_eq!(deny, Err(Refusal::Unsupported));
        pending.decide(&refused.id, &card.digest, Decision::HandBack, 1).unwrap();
        assert_eq!(pending.answer(&refused.id), Some(None));
    }
}

#[test]
fn codex_reviewing_its_own_approvals_gets_no_card() {
    let path = std::env::temp_dir().join(format!("fuyu-relay-rollout-{}.jsonl", new_id().unwrap()));
    let context = |policy: &str, reviewer: &str| {
        let payload = json!({ "approval_policy": policy, "approvals_reviewer": reviewer });
        format!("{}\n", json!({ "type": "turn_context", "payload": payload }))
    };
    let mut body = command();
    body["transcript_path"] = json!(path.to_string_lossy());
    for (rollout, shown) in [
        (context("on-request", "user"), true),
        (context("on-request", "auto_review"), false),
        (context("never", "user"), false),
        (context("never", "user") + &context("on-request", "user"), true),
    ] {
        std::fs::write(&path, rollout).unwrap();
        assert_eq!(carded(&asked("codex", &body)).1.show, shown);
        assert!(carded(&asked("claudeCode", &body)).1.show);
    }
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn codex_self_review_finds_turn_context_before_long_output_and_skips_device_or_network_paths() {
    let path = std::env::temp_dir().join(format!("fuyu-relay-long-rollout-{}.jsonl", new_id().unwrap()));
    let mut rollout = format!(
        "{}\n",
        json!({ "type": "turn_context", "payload": { "approval_policy": "never", "approvals_reviewer": "user" } })
    );
    let filler = format!("{}\n", json!({ "type": "item", "output": "x".repeat(1000) }));
    for _ in 0..320 {
        rollout.push_str(&filler);
    }
    std::fs::write(&path, &rollout).unwrap();
    let mut body = command();
    body["transcript_path"] = json!(path.to_string_lossy());
    assert!(!carded(&asked("codex", &body)).1.show);
    std::fs::remove_file(&path).unwrap();

    for forbidden in [r"\\127.0.0.1\share\rollout.jsonl", "//127.0.0.1/share/rollout.jsonl", r"\\.\NUL"] {
        let mut body = command();
        body["transcript_path"] = json!(forbidden);
        assert!(carded(&asked("codex", &body)).1.show, "{forbidden}");
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn serving(serve: impl FnOnce(os::Listener) + Send + 'static) -> (std::path::PathBuf, Client) {
    let home = std::env::temp_dir().join(format!("fuyu-relay-test-{}", new_id().unwrap()));
    let endpoint = Endpoint::new(&home);
    endpoint.record_program(&std::env::current_exe().unwrap()).unwrap();
    let listener = os::Listener::bind(&endpoint).unwrap();
    thread::spawn(move || serve(listener));
    let mut client = Client::new(endpoint);
    client.reconnect = Duration::from_secs(1);
    (home, client)
}

#[cfg(any(windows, target_os = "macos"))]
fn hear(listener: &mut os::Listener) -> (os::Stream, Request) {
    let mut stream = listener.accept().unwrap();
    let request = stream.within(LONG, frame::read_request).unwrap();
    (stream, request)
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn an_app_that_keeps_hanging_up_is_given_up_long_before_the_wait_ends() {
    let heard = Arc::new(AtomicUsize::new(0));
    let hearing = heard.clone();
    let (home, client) = serving(move |mut listener| {
        loop {
            let _hung_up = hear(&mut listener);
            hearing.fetch_add(1, Ordering::SeqCst);
        }
    });
    let began = Instant::now();
    assert_eq!(client.send(&request("ls")), Outcome::HandBack);
    assert!(began.elapsed() < Duration::from_secs(30));
    assert!(heard.load(Ordering::SeqCst) >= 2);
    std::fs::remove_dir_all(home).ok();
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_connection_that_held_for_a_while_gets_the_whole_time_to_return() {
    let (home, client) = serving(move |mut listener| {
        drop(hear(&mut listener));
        let held = hear(&mut listener);
        thread::sleep(Duration::from_millis(1500));
        drop(held);
        let (mut stream, asked) = hear(&mut listener);
        let head = serde_json::to_vec(&ReplyHead { id: asked.id, answered: true }).unwrap();
        frame::write(&mut stream, &head, b"ok").unwrap();
        stream.wait_for_ack(LONG);
    });
    assert_eq!(client.send(&request("ls")), Outcome::Answer(b"ok".to_vec()));
    std::fs::remove_dir_all(home).ok();
}
