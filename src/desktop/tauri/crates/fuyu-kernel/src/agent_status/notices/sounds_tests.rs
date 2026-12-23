use super::super::detect::tests::{session, tool};
use super::*;

fn after(phase: &'static str, tool_name: Option<&str>, marker: Option<&'static str>) -> AgentSessionSummary {
    let mut session = session("a", phase);
    session.current_tool = tool_name.and_then(|name| tool(name, None));
    session.reply_marker = marker;
    session
}

#[test]
fn session_changes_map_to_the_sound_for_them() {
    let sound = |before, phase, tool_name| sound_for(before, &after(phase, tool_name, None));
    assert_eq!(sound(None, "running", None), Some(SoundEvent::Start));
    assert_eq!(sound(None, "completed", None), None, "an old session coming into view is quiet");
    assert_eq!(sound(Some("running"), "completed", None), Some(SoundEvent::Complete));
    assert_eq!(sound(Some("running"), "failed", None), Some(SoundEvent::Error));
    assert_eq!(sound(Some("running"), "waiting", Some("Bash")), Some(SoundEvent::Approval));
    assert_eq!(sound(Some("running"), "waiting", Some("AskUserQuestion")), Some(SoundEvent::Question));
    assert_eq!(sound(Some("running"), "waiting", Some("ask_question")), Some(SoundEvent::Question));
    assert_eq!(sound(Some("completed"), "running", None), Some(SoundEvent::Ack));
    assert_eq!(sound(Some("running"), "running", None), None);
    assert_eq!(sound(Some("waiting"), "waiting", None), None);
}

#[test]
fn a_finished_turn_sounds_by_its_reply_status_marker() {
    let sound = |marker, asks| {
        let mut ended = after("completed", None, marker);
        ended.reply_asks = asks;
        sound_for(Some("running"), &ended)
    };
    assert_eq!(sound(Some("yourTurn"), false), Some(SoundEvent::Question));
    assert_eq!(sound(Some("background"), false), None);
    assert_eq!(sound(Some("done"), true), Some(SoundEvent::Complete));
    assert_eq!(sound(None, true), Some(SoundEvent::Question));
    assert_eq!(reminder_sound(&after("waiting", Some("AskUserQuestion"), None)), SoundEvent::Question);
    assert_eq!(reminder_sound(&after("completed", None, Some("yourTurn"))), SoundEvent::Question);
    assert_eq!(reminder_sound(&after("waiting", Some("Bash"), None)), SoundEvent::Approval);
}

#[test]
fn waking_a_background_turn_and_the_first_look_are_quiet_while_compacting_sounds() {
    assert!(changes(None, &[session("a", "running")], 0).is_empty());
    let waiting = Looks::next(None, &[after("completed", None, Some("background"))], 0);
    assert!(changes(Some(&waiting), &[session("a", "running")], 0).is_empty());
    let running = Looks::next(None, &[session("a", "running")], 0);
    let mut compacting = session("a", "running");
    compacting.compacting = true;
    let sounds: Vec<SoundEvent> = changes(Some(&running), std::slice::from_ref(&compacting), 0).into_iter().map(|(event, _)| event).collect();
    assert_eq!(sounds, [SoundEvent::Compact]);
    assert!(changes(Some(&Looks::next(None, std::slice::from_ref(&compacting), 0)), &[compacting], 0).is_empty());
}

#[test]
fn an_unseen_finished_session_sounds_once_after_five_minutes() {
    let mut idle = IdleSessions::default();
    let done = [session("a", "completed")];
    let unseen: HashSet<String> = ["claudeCode:a".to_owned()].into();
    assert!(idle.take_due(&done, &unseen, 0).is_empty());
    assert!(idle.take_due(&done, &unseen, IDLE_SOUND_MS - 1).is_empty());
    assert_eq!(idle.take_due(&done, &unseen, IDLE_SOUND_MS).len(), 1);
    assert!(idle.take_due(&done, &unseen, IDLE_SOUND_MS * 2).is_empty());
    assert!(idle.take_due(&done, &HashSet::new(), IDLE_SOUND_MS * 3).is_empty());
    assert!(idle.take_due(&done, &unseen, IDLE_SOUND_MS * 4).is_empty(), "looked at, so the wait starts again");
}

#[test]
fn one_sound_is_picked_and_sessions_in_front_stay_quiet_when_asked() {
    let (done, failed, started) = (session("done", "completed"), session("failed", "failed"), session("started", "running"));
    let all = || vec![(SoundEvent::Start, &started), (SoundEvent::Complete, &done), (SoundEvent::Error, &failed)];
    let settings = AgentSoundSettings::default();
    assert_eq!(pick(all(), &settings, |_| unreachable!()), Some(SoundEvent::Error));
    assert_eq!(pick(all(), &AgentSoundSettings { enabled: false, ..settings.clone() }, |_| Vec::new()), None);
    let quiet = AgentSoundSettings { quiet_when_in_front: true, ..settings.clone() };
    assert_eq!(pick(all(), &quiet, |_| vec!["failed".into()]), Some(SoundEvent::Complete));
    assert_eq!(pick(vec![(SoundEvent::Start, &started)], &quiet, |_| unreachable!()), Some(SoundEvent::Start));
    let mut muted = settings;
    muted.events.error = false;
    assert_eq!(pick(all(), &muted, |_| Vec::new()), Some(SoundEvent::Complete));
}
