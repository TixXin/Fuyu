use crate::arbiter::{
    attention::Refused,
    desk::{Desk, Switches, Wishes},
};

const HOLDER: &str = "@alice/holder";
const START: f64 = 1_000_000.0;
const SECOND: f64 = 1_000.0;

struct Case {
    desk: Desk,
    now: f64,
}

impl Case {
    fn new() -> Self {
        Self {
            desk: Desk::new(Wishes::default(), []),
            now: START,
        }
    }

    fn wait(&mut self, seconds: f64) {
        self.now += seconds * SECOND;
        self.desk.tick(self.now);
    }

    fn ask(&mut self, seconds: f64) -> Result<f64, f64> {
        match self.desk.stay(HOLDER, Some(seconds * SECOND), self.now) {
            Ok(until) => Ok((until - self.now) / SECOND),
            Err(Refused::TooSoon { retry_ms }) => Err(retry_ms / SECOND),
            Err(other) => panic!("refused for another reason: {other:?}"),
        }
    }
}

#[test]
fn a_full_five_minutes_waits_for_a_real_tuck_or_the_same_long_a_rest() {
    let mut case = Case::new();
    assert_eq!(case.ask(300.0), Ok(300.0));
    case.wait(331.0);
    assert_eq!(case.ask(60.0), Err(89.0));
    case.desk.idle_tucked(case.now);
    assert_eq!(case.ask(60.0), Ok(60.0));
}

#[test]
fn without_a_tuck_it_may_hold_again_after_as_long_as_the_island_takes_to_tuck() {
    let mut case = Case::new();
    assert_eq!(case.ask(300.0), Ok(300.0));
    case.wait(419.0);
    assert_eq!(case.ask(60.0), Err(1.0));
    case.wait(1.5);
    assert_eq!(case.ask(60.0), Ok(60.0));

    let mut case = Case::new();
    case.desk.set_idle_tuck(Some(45.0 * SECOND));
    assert_eq!(case.ask(300.0), Ok(300.0));
    case.wait(331.0);
    assert_eq!(case.ask(60.0), Err(14.0));
    case.wait(15.0);
    assert_eq!(case.ask(60.0), Ok(60.0));
}

#[test]
fn letting_go_just_before_the_end_does_not_start_the_five_minutes_over() {
    let mut case = Case::new();
    assert_eq!(case.ask(299.0), Ok(299.0));
    case.wait(299.0);
    case.desk.let_go(HOLDER, case.now);
    case.wait(31.0);
    assert_eq!(case.ask(60.0), Ok(1.0));
    case.wait(32.0);
    assert!(case.ask(60.0).is_err());
    case.desk.idle_tucked(case.now);
    assert_eq!(case.ask(60.0), Ok(60.0));
}

#[test]
fn a_tuck_from_before_the_end_does_not_count_as_the_rest() {
    let mut case = Case::new();
    assert_eq!(case.ask(300.0), Ok(300.0));
    case.wait(100.0);
    case.desk.idle_tucked(case.now);
    case.wait(240.0);
    assert!(case.ask(60.0).is_err());
}

#[test]
fn renewing_goes_on_until_five_minutes_after_it_began() {
    let mut case = Case::new();
    assert_eq!(case.ask(60.0), Ok(60.0));
    case.wait(50.0);
    assert_eq!(case.ask(120.0), Ok(120.0));
    case.wait(100.0);
    assert_eq!(case.ask(200.0), Ok(150.0));
    case.wait(10.0);
    assert!(case.ask(60.0).is_err());
    case.wait(140.0);
    assert!(!case.desk.stays_out(case.now));
    assert!(case.ask(60.0).is_err());
    case.wait(610.0);
    assert_eq!(case.ask(60.0), Ok(60.0));
    case.desk.let_go(HOLDER, case.now);
    assert_eq!(case.ask(60.0), Err(30.0));
    case.wait(30.0);
    assert_eq!(case.ask(10.0), Ok(10.0));
}

#[test]
fn it_ends_by_itself_and_a_stopped_plugin_lets_go() {
    let mut case = Case::new();
    assert_eq!(case.desk.stay(HOLDER, None, case.now), Ok(START + 60_000.0));
    assert_eq!(case.desk.due_at(), Some(START + 60_000.0));
    assert!(case.desk.stays_out(case.now));
    case.wait(60.0);
    assert!(!case.desk.stays_out(case.now));
    assert_eq!(case.desk.due_at(), None);

    let mut case = Case::new();
    assert_eq!(case.ask(60.0), Ok(60.0));
    case.desk.plugin_stopped(HOLDER, case.now);
    assert!(!case.desk.stays_out(case.now));
}

#[test]
fn a_plugin_the_user_trusts_with_it_is_not_timed_and_quiet_refuses_everyone() {
    let mut case = Case::new();
    case.desk.set_wishes(Wishes {
        switches: [(
            HOLDER.to_owned(),
            Switches {
                holds: true,
                ..Switches::default()
            },
        )]
        .into(),
        ..Wishes::default()
    });
    assert_eq!(case.desk.stay(HOLDER, None, case.now), Ok(f64::INFINITY));
    assert_eq!(case.desk.due_at(), None);
    case.wait(3_600.0);
    assert!(case.desk.stays_out(case.now));
    case.desk.let_go(HOLDER, case.now);
    assert!(!case.desk.stays_out(case.now));
    case.desk.set_quiet(true, case.now);
    assert_eq!(case.desk.stay(HOLDER, None, case.now), Err(Refused::Quiet));
}

#[test]
fn revoking_holds_permission_caps_an_existing_unlimited_hold_and_enforces_rest() {
    let mut case = Case::new();
    case.desk.set_wishes(Wishes {
        switches: [(
            HOLDER.to_owned(),
            Switches {
                holds: true,
                ..Switches::default()
            },
        )]
        .into(),
        ..Wishes::default()
    });
    assert_eq!(case.desk.stay(HOLDER, None, case.now), Ok(f64::INFINITY));
    case.wait(450.0);
    assert!(case.desk.stays_out(case.now));
    case.desk.apply_wishes(Wishes::default(), case.now);
    assert!(!case.desk.stays_out(case.now));
    assert_eq!(case.ask(60.0), Err(30.0));
    case.wait(31.0);
    assert_eq!(case.ask(60.0), Err(89.0));
    case.desk.idle_tucked(case.now);
    assert_eq!(case.ask(60.0), Ok(60.0));

    let mut short = Case::new();
    short.desk.set_wishes(Wishes {
        switches: [(
            HOLDER.to_owned(),
            Switches {
                holds: true,
                ..Switches::default()
            },
        )]
        .into(),
        ..Wishes::default()
    });
    assert_eq!(short.desk.stay(HOLDER, None, short.now), Ok(f64::INFINITY));
    short.wait(100.0);
    short.desk.set_wishes(Wishes::default());
    assert_eq!(short.desk.due_at(), Some(START + 300.0 * SECOND));
    assert!(short.desk.stays_out(short.now));
    short.wait(200.0);
    assert!(!short.desk.stays_out(short.now));
}
