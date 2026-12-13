use super::super::detect::tests::session;
use super::*;

fn at(phase: &'static str, updated_at: i64, turn_started_at: Option<i64>) -> AgentSessionSummary {
    let mut session = session("s1", phase);
    (session.updated_at, session.turn_started_at) = (updated_at, turn_started_at);
    session
}

#[test]
fn finished_turns_stay_unseen_until_marked_and_the_next_turn_is_unseen_again() {
    let mut attention = Attention::new(1000);
    assert!(attention.is_unseen(&at("completed", 2000, Some(1900))));
    assert!(attention.is_unseen(&at("failed", 2000, Some(1900))));
    assert!(!attention.is_unseen(&at("running", 2000, Some(1900))));
    assert!(!attention.is_unseen(&at("completed", 900, Some(800))));

    assert!(attention.mark_session(&at("completed", 2000, Some(1900))));
    assert!(!attention.is_unseen(&at("completed", 2500, Some(1900))));
    assert!(attention.is_unseen(&at("completed", 4000, Some(3000))));
    assert!(!attention.mark_session(&at("completed", 2500, Some(1900))));

    let mut untimed = Attention::new(0);
    untimed.mark_session(&at("completed", 2000, None));
    assert!(!untimed.is_unseen(&at("completed", 2000, None)));
    assert!(untimed.is_unseen(&at("completed", 3000, None)));
}

#[test]
fn sessions_waiting_on_the_user_stay_unseen_until_looked_at() {
    let mut attention = Attention::new(5000);
    let mut asking = at("completed", 2000, Some(1900));
    asking.reply_asks = true;
    assert!(attention.is_unseen(&at("waiting", 2000, Some(1900))));
    assert!(attention.is_unseen(&asking));
    assert!(attention.is_unseen(&at("failed", 2000, Some(1900))));
    attention.mark_session(&at("waiting", 2000, Some(1900)));
    assert!(!attention.is_unseen(&at("waiting", 2000, Some(1900))));
    assert!(attention.is_unseen(&at("waiting", 2600, Some(1900))), "a second wait");
    asking.updated_at = 3000;
    assert!(attention.is_unseen(&asking));
}

#[test]
fn a_removed_session_comes_back_only_when_a_new_turn_starts() {
    let mut attention = Attention::new(0);
    assert!(attention.hide([("claudeCode:s1".to_owned(), 4000)].into()));
    assert!(attention.is_hidden(&at("running", 9000, Some(4000))));
    assert!(!attention.is_hidden(&at("running", 9500, Some(9400))));
    assert!(attention.is_hidden(&at("completed", 4000, None)));
    assert!(!attention.is_hidden(&at("completed", 4500, None)));
    assert!(!attention.hide([("claudeCode:s1".to_owned(), 4000)].into()));
    assert!(attention.hide(BTreeMap::new()));
    assert!(!attention.is_hidden(&at("running", 9000, Some(4000))));
}

#[test]
fn the_newest_turns_are_kept_and_survive_a_restart() {
    let home = std::env::temp_dir().join(format!("fuyu-agent-attention-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    assert_eq!(Attention::load(&home, 7), Attention::new(7));
    let mut attention = Attention::new(1);
    for index in 0..MAX_SEEN + 2 {
        attention.mark(&format!("claudeCode:{index}"), 5);
    }
    assert_eq!(attention.seen.len(), MAX_SEEN);
    assert_eq!(attention.seen_turn("claudeCode:0"), None);
    attention.hide([("codex:a".to_owned(), 3)].into());
    attention.save(&home).unwrap();
    let loaded = Attention::load(&home, 9);
    assert_eq!((loaded.since, &loaded.seen, &loaded.hidden), (9, &attention.seen, &attention.hidden));
    fs::write(home.join(FILE_NAME), "not json").unwrap();
    assert_eq!(Attention::load(&home, 7), Attention::new(7));
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn what_the_page_remembered_only_fills_gaps_and_early_marks_are_kept() {
    let mut attention = Attention::new(1);
    attention.mark("codex:a", 10);
    assert!(attention.adopt([("codex:a".to_owned(), 3), ("codex:b".to_owned(), 4)].into()));
    assert!(!attention.adopt([("codex:a".to_owned(), 3)].into()));
    assert_eq!((attention.seen_turn("codex:a"), attention.seen_turn("codex:b")), (Some(10), Some(4)));
    let mut early = Attention::new(0);
    early.mark("codex:b", 8);
    attention.join(early);
    assert_eq!((attention.since, attention.seen_turn("codex:b")), (1, Some(8)));
}
