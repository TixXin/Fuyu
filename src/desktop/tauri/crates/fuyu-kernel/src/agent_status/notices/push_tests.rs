use super::super::detect::tests::{session, tool};
use super::*;
use crate::agent_status::push_detail::WaitText;

fn done(id: &str, phase: &'static str) -> AgentSessionSummary {
    let mut session = session(id, phase);
    session.cwd = Some("/work".into());
    session.last_message = Some("last".into());
    session
}

fn queue(alerts: &[(AlertKind, &AgentSessionSummary)]) -> PushQueue {
    let mut queue = PushQueue::default();
    queue.add(&alerts.iter().map(|(kind, session)| Alert { kind: *kind, session }).collect::<Vec<_>>());
    queue
}

fn unseen(ids: &[&str]) -> HashSet<String> {
    ids.iter().map(|id| format!("claudeCode:{id}")).collect()
}

fn ids(pushes: &[Push]) -> Vec<&str> {
    pushes.iter().map(|push| push.session.session_id.as_str()).collect()
}

#[test]
fn a_push_waits_until_the_user_is_away_and_goes_once() {
    let waiting = [done("a1", "waiting")];
    let mut queue = queue(&[(AlertKind::Waiting, &waiting[0])]);
    assert!(queue.take_due(&waiting, &unseen(&["a1"]), || false).is_empty());
    assert_eq!(ids(&queue.take_due(&waiting, &unseen(&["a1"]), || true)), ["a1"]);
    assert!(queue.take_due(&waiting, &unseen(&["a1"]), || true).is_empty());
}

#[test]
fn a_push_is_dropped_once_the_user_looked_or_the_session_moved_on() {
    let (asked, finished) = (done("a1", "waiting"), done("b2", "completed"));
    let mut pending = queue(&[(AlertKind::Waiting, &asked), (AlertKind::Completed, &finished)]);
    let now = [done("a1", "running"), finished];
    assert!(pending.take_due(&now, &unseen(&["a1"]), || unreachable!("nothing is left to send")).is_empty());
    let mut gone = queue(&[(AlertKind::Failed, &done("c3", "failed"))]);
    assert!(gone.take_due(&[], &unseen(&["c3"]), || true).is_empty());
}

#[test]
fn only_the_newest_three_pushes_go_at_once() {
    let sessions = ["a", "b", "c", "d"].map(|id| done(id, "completed"));
    let mut queue = queue(&sessions.iter().map(|session| (AlertKind::Completed, session)).collect::<Vec<_>>());
    assert_eq!(ids(&queue.take_due(&sessions, &unseen(&["a", "b", "c", "d"]), || true)), ["b", "c", "d"]);
}

#[test]
fn takeover_commands_come_only_from_a_project_of_the_sessions_own_agent() {
    let mut claude = done("0123456789abcdef", "waiting");
    assert_eq!(takeover_commands(&claude, Some("claudecode")), ["/cd /work", "/switch 01234567"]);
    assert!(takeover_commands(&claude, Some("codex")).is_empty());
    assert!(takeover_commands(&claude, None).is_empty());
    claude.provider = "codex";
    assert_eq!(takeover_commands(&claude, Some("codex")), ["/cd /work", "/switch 01234567"]);
    claude.provider = "qoder";
    assert!(takeover_commands(&claude, None).is_empty());
    claude.provider = "codex";
    claude.cwd = None;
    assert!(takeover_commands(&claude, Some("codex")).is_empty());
}

#[test]
fn what_goes_to_a_chat_has_its_secrets_masked_and_the_commands_left_alone() {
    let commands = ["/cd /work".to_string()];
    let sent = cc_connect_text("token=abc123 · done", "curl -H 'Authorization: Bearer abc.def' sk-proj-1234567890abcdef", &commands, "Take over:", "discord");
    for secret in ["abc123", "abc.def", "sk-proj-1234567890abcdef"] {
        assert!(!sent.contains(secret), "{sent}");
    }
    assert!(sent.ends_with("`/cd /work`"), "{sent}");
    let cut = cc_connect_text("T", &format!("{} sk-proj-1234567890abcdef", "x".repeat(585)), &[], "", "feishu");
    assert!(!cut.contains("sk-proj"), "{cut}");
}

#[test]
fn the_heading_of_a_chat_message_is_masked_once() {
    let push = Push { kind: AlertKind::Completed, session: done("a1", "completed") };
    let heading = ChatHeading { title: "token=abc123", what: "done" };
    assert_eq!(chat_text(&push, heading, "", &[], "", "feishu"), "🔔 token=[REDACTED] · done");
}

#[test]
fn with_titles_only_no_session_content_goes_to_a_chat() {
    let push = Push { kind: AlertKind::Completed, session: done("a1", "completed") };
    assert_eq!(chat_body(&push, &PushDetail::default(), false), "last");
    assert_eq!(chat_body(&push, &PushDetail::default(), true), "");
    assert!(AgentPushSettings::from_raw(Some(r#"{"titleOnly":true}"#)).title_only);
    assert!(!AgentPushSettings::from_raw(Some("{}")).title_only);
}

#[test]
fn the_push_body_is_what_the_session_waits_on_else_its_tool_or_last_message() {
    let mut waiting = done("a", "waiting");
    waiting.current_tool = tool("Bash", Some("git push"));
    let push = |kind| Push { kind, session: waiting.clone() };
    let asks = PushDetail { entrypoint: None, wait: Some(WaitText { kind: "question", text: "Which?".into() }) };
    assert_eq!(push_body(&push(AlertKind::Waiting), &asks), "Which?");
    assert_eq!(push_body(&push(AlertKind::Waiting), &PushDetail::default()), "Bash: git push");
    assert_eq!(push_body(&push(AlertKind::Failed), &asks), "last");
}

#[test]
fn a_cc_connect_push_puts_each_command_on_its_own_inline_on_discord() {
    let commands = ["/cd /work".to_owned(), "/switch 01234567".to_owned()];
    assert_eq!(cc_connect_text("T", "body", &commands, "Take over:", "discord"), "🔔 T\nbody\nTake over:\n`/cd /work`\n`/switch 01234567`");
    assert_eq!(
        cc_connect_text("T", "body", &commands, "Take over:", "telegram"),
        "🔔 T\nbody\nTake over:\n```bash\n/cd /work\n```\n```bash\n/switch 01234567\n```"
    );
    assert_eq!(cc_connect_text("T", "", &[], "Take over:", "feishu"), "🔔 T");
    assert!(cc_connect_text("T", &format!("```\n{}", "x".repeat(700)), &[], "", "feishu").ends_with("…\n```"));
}

#[test]
fn a_computers_sessions_go_through_its_own_cc_connect_or_this_computers_without_takeover() {
    let saved = r#"{"ccConnect":{"":{"chats":[{"project":"pc","key":"telegram:1:1"}]},"zcm6":{"chats":[{"project":"zcm6","key":"telegram:1:1"}]},"nas":{"viaLocal":true}}}"#;
    let settings = AgentPushSettings::from_raw(Some(saved));
    let route = |host: &str| {
        let route = settings.route(host);
        (route.via, route.chats.into_iter().map(|chat| chat.project).collect::<Vec<_>>(), route.takeover)
    };
    assert_eq!(route("zcm6"), ("zcm6".into(), vec!["zcm6".into()], true));
    assert_eq!(route("nas"), (String::new(), vec!["pc".into()], false));
    assert_eq!(route("other"), (String::new(), vec!["pc".into()], false));
    assert_eq!(route(""), (String::new(), vec!["pc".into()], true));
    assert_eq!(AgentPushSettings::from_raw(None).route("").chats, []);
}
