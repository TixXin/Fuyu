use std::cell::{Cell, RefCell};

use super::super::detect::tests::{session, ALL};
use super::*;

struct Stage {
    watch: Watch,
    attention: Attention,
    prefs: Prefs,
    island_open: bool,
    paused: bool,
    game_quiet: bool,
    away: Cell<bool>,
    front: RefCell<Vec<String>>,
    now: i64,
}

impl Stage {
    fn new(island_open: bool) -> Self {
        let push = AgentPushSettings { enabled: true, ..AgentPushSettings::default() };
        let prefs = Prefs { kinds: ALL, remind_after_ms: 0, sounds: AgentSoundSettings::default(), push, locale: Locale::English };
        let mut stage = Self {
            watch: Watch::default(),
            attention: Attention::new(0),
            prefs,
            island_open,
            paused: false,
            game_quiet: false,
            away: Cell::new(false),
            front: RefCell::default(),
            now: 1_000_000,
        };
        stage.look(&[session("a", "running"), session("b", "running")]);
        stage
    }

    fn look(&mut self, sessions: &[AgentSessionSummary]) -> Step {
        self.now += 1000;
        let step = self.watch.step(
            &Scene {
                sessions,
                prefs: &self.prefs,
                island_open: self.island_open,
                paused: self.paused,
                game_quiet: self.game_quiet,
                now: self.now,
                in_front: &|_| self.front.borrow().clone(),
                away: &|_| self.away.get(),
            },
            &self.attention,
        );
        for session in &step.seen {
            self.attention.mark_session(session);
        }
        step
    }
}

fn at(id: &str, phase: &'static str, updated_at: i64) -> AgentSessionSummary {
    let mut session = session(id, phase);
    session.updated_at = updated_at;
    session
}

fn toasts(step: &Step) -> Vec<&str> {
    step.toasts.iter().map(|toast| toast.id.as_str()).collect()
}

#[test]
fn with_the_island_open_alerts_go_to_its_page_and_never_also_to_the_system() {
    let mut stage = Stage::new(true);
    let step = stage.look(&[at("a", "waiting", 10), at("b", "completed", 10)]);
    let told: Vec<(AlertKind, &str, &str)> = step.alerts.iter().map(|alert| (alert.kind, alert.key.as_str(), alert.phase)).collect();
    assert_eq!(told, [(AlertKind::Waiting, "claudeCode:a", "waiting"), (AlertKind::Completed, "claudeCode:b", "completed")]);
    assert!(step.toasts.is_empty());
    assert_eq!(step.sounds, [SoundEvent::Approval]);
    let again = stage.look(&[at("a", "waiting", 10), at("b", "completed", 10)]);
    assert_eq!(again, Step::default(), "once per change");
}

#[test]
fn without_the_island_waiting_finished_and_failed_sessions_become_system_notifications_once() {
    let mut stage = Stage::new(false);
    let step = stage.look(&[at("a", "waiting", 10), at("b", "completed", 10)]);
    assert_eq!(toasts(&step), ["agent-session:claudeCode:a", "agent-session:claudeCode:b"]);
    assert!(step.alerts.is_empty());
    assert_eq!(step.sounds, [SoundEvent::Approval]);
    assert_eq!(stage.look(&[at("a", "waiting", 10), at("b", "completed", 10)]), Step::default());
    let step = stage.look(&[at("a", "failed", 20), at("b", "completed", 10)]);
    assert_eq!(step.withdrawn, ["agent-session:claudeCode:a"]);
    assert_eq!(toasts(&step), ["agent-session:claudeCode:a"]);
    assert_eq!(step.toasts[0].title, "Claude Code failed");
}

#[test]
fn a_notification_is_taken_back_when_the_session_moves_on_is_looked_at_or_the_island_opens() {
    let mut stage = Stage::new(false);
    let waiting = [at("a", "waiting", 10), at("b", "waiting", 10)];
    assert_eq!(stage.look(&waiting).toasts.len(), 2);
    assert_eq!(stage.look(&[session("a", "running"), at("b", "waiting", 10)]).withdrawn, ["agent-session:claudeCode:a"]);
    *stage.front.borrow_mut() = vec!["b".into()];
    stage.now += FRONT_CHECK_MS;
    let step = stage.look(&[session("a", "running"), at("b", "waiting", 10)]);
    assert_eq!((step.seen.len(), step.withdrawn.as_slice()), (1, &["agent-session:claudeCode:b".to_owned()][..]));

    stage.front.borrow_mut().clear();
    assert_eq!(stage.look(&[at("a", "waiting", 30)]).toasts.len(), 1);
    stage.island_open = true;
    let step = stage.look(&[at("a", "waiting", 30)]);
    assert_eq!(step.withdrawn, ["agent-session:claudeCode:a"]);
    assert!(step.alerts.is_empty() && step.toasts.is_empty());
}

#[test]
fn closing_the_island_tells_about_the_sessions_that_still_wait() {
    let mut stage = Stage::new(true);
    let sessions = [at("a", "waiting", 10), at("b", "completed", 10)];
    stage.look(&sessions);
    stage.island_open = false;
    let step = stage.look(&sessions);
    assert_eq!(toasts(&step), ["agent-session:claudeCode:a"]);
    assert!(step.sounds.is_empty());

    stage.island_open = true;
    assert_eq!(stage.look(&sessions).withdrawn, ["agent-session:claudeCode:a"]);
    stage.island_open = false;
    assert!(stage.look(&sessions).toasts.is_empty());

    stage.island_open = true;
    stage.look(&[session("a", "running"), at("b", "completed", 10)]);
    stage.look(&[at("a", "waiting", 30), at("b", "completed", 10)]);
    stage.island_open = false;
    assert_eq!(toasts(&stage.look(&[at("a", "waiting", 30), at("b", "completed", 10)])), ["agent-session:claudeCode:a"]);

    let mut closed_first = Stage::new(false);
    let waiting = [at("a", "waiting", 10)];
    assert_eq!(toasts(&closed_first.look(&waiting)), ["agent-session:claudeCode:a"]);
    closed_first.island_open = true;
    assert_eq!(closed_first.look(&waiting).withdrawn, ["agent-session:claudeCode:a"]);
    closed_first.island_open = false;
    assert!(closed_first.look(&waiting).toasts.is_empty());
}

#[test]
fn a_session_you_are_looking_at_is_not_announced_unless_two_share_the_front_window() {
    for (front, announced) in [(vec!["a"], 0), (vec!["a", "b"], 1), (vec![], 1)] {
        for island_open in [true, false] {
            let mut stage = Stage::new(island_open);
            stage.prefs.sounds.quiet_when_in_front = true;
            *stage.front.borrow_mut() = front.iter().map(|id| (*id).to_owned()).collect();
            let step = stage.look(&[at("a", "waiting", 10), session("b", "running")]);
            assert_eq!(step.alerts.len() + step.toasts.len(), announced, "{front:?}");
            assert_eq!(step.sounds.len(), announced);
            assert_eq!(step.seen.len(), 1 - announced);
        }
    }
}

#[test]
fn a_pause_or_a_game_keeps_it_quiet_but_a_closed_island_still_hands_over_what_needs_the_user() {
    for (paused, game_quiet) in [(true, false), (false, true)] {
        for island_open in [true, false] {
            let mut stage = Stage::new(island_open);
            (stage.paused, stage.game_quiet) = (paused, game_quiet);
            let step = stage.look(&[at("a", "waiting", 10), at("b", "completed", 10)]);
            assert!(step.alerts.is_empty() && step.sounds.is_empty());
            let expected: &[&str] = if island_open { &[] } else { &["agent-session:claudeCode:a"] };
            assert_eq!(toasts(&step), expected, "the outlet holds it until the pause ends");
        }
    }
}

#[test]
fn the_phone_is_told_once_the_user_is_away_whether_or_not_the_island_is_open() {
    for island_open in [true, false] {
        let mut stage = Stage::new(island_open);
        let sessions = [at("a", "waiting", 10), at("b", "completed", 10)];
        assert!(stage.look(&sessions).pushes.is_empty(), "still at the computer");
        stage.away.set(true);
        let pushed: Vec<AlertKind> = stage.look(&sessions).pushes.into_iter().map(|push| push.kind).collect();
        assert_eq!(pushed, [AlertKind::Waiting, AlertKind::Completed]);
        assert!(stage.look(&sessions).pushes.is_empty());

        stage.paused = true;
        assert!(stage.look(&[at("a", "failed", 20)]).pushes.is_empty());
        stage.paused = false;
        assert!(stage.look(&[at("a", "failed", 20)]).pushes.is_empty(), "a pause drops what came during it");
    }
}

#[test]
fn a_wait_is_repeated_once_after_the_delay_with_its_sound() {
    let mut stage = Stage::new(false);
    stage.prefs.remind_after_ms = 60_000;
    let waiting = [at("a", "waiting", 10)];
    let first = stage.look(&waiting);
    assert!(first.reminder_sounds.is_empty());
    stage.now += 60_000;
    let step = stage.look(&waiting);
    assert_eq!(step.toasts[0].title, "Claude Code is still waiting for you, 1 min so far");
    assert_ne!(step.toasts[0], first.toasts[0], "a changed notification is shown again");
    assert_eq!(step.reminder_sounds, [SoundEvent::Approval]);
    stage.now += 600_000;
    assert!(stage.look(&waiting).toasts.is_empty());

    let mut open = Stage::new(true);
    open.prefs.remind_after_ms = 60_000;
    open.look(&waiting);
    open.now += 60_000;
    let step = open.look(&waiting);
    assert_eq!((step.alerts.len(), step.toasts.len(), step.reminder_sounds.len()), (1, 0, 1));
}

#[test]
fn a_session_already_waiting_when_fuyu_starts_is_announced() {
    let mut stage = Stage::new(true);
    stage.watch = Watch::default();
    assert_eq!(stage.look(&[at("a", "waiting", 10), at("b", "completed", 10)]).alerts.len(), 1);
}

#[test]
fn starting_fuyu_is_silent_and_takes_the_sessions_already_there_as_known() {
    for island_open in [true, false] {
        let mut stage = Stage::new(island_open);
        stage.watch = Watch::default();
        stage.prefs.kinds.started = AgentStartedAlert::NewSession;
        stage.away.set(true);
        let step = stage.look(&[at("a", "waiting", 10), session("b", "running"), at("c", "completed", 10)]);
        let told: Vec<AlertKind> = step.alerts.iter().map(|alert| alert.kind).collect();
        let expected: &[AlertKind] = if island_open { &[AlertKind::Waiting] } else { &[] };
        assert_eq!(told, expected);
        assert_eq!(step.toasts.len(), usize::from(!island_open));
        assert!(step.sounds.is_empty(), "{:?}", step.sounds);
        assert!(step.pushes.is_empty(), "already waiting before Fuyu started");

        let step = stage.look(&[at("a", "waiting", 10), session("b", "running"), session("c", "running")]);
        assert!(step.alerts.is_empty() && step.toasts.is_empty(), "c is not a new session");
    }
}
