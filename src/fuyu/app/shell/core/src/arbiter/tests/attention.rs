use crate::arbiter::attention::{
    Attention,
    Cause::{self, NeedsAnswer, Plugin, Source, Timer, UserEvent},
    DISMISSALS, Demotion, GAP_MS,
    Interrupt::{Banner, Expand, Flash, OwnPage},
    PER_WINDOW, Refused, SUMMONS_PER_WINDOW, WINDOW_MS,
};

const MINUTE: f64 = 60_000.0;

fn spent(now: f64) -> Attention {
    let mut attention = Attention::default();
    for index in 0..PER_WINDOW {
        let at = now + index as f64 * MINUTE;
        assert_eq!(attention.ask(Banner, &Plugin, at), Ok(()));
    }
    attention
}

fn demoted() -> Attention {
    Attention::demoted(Demotion {
        at: 0.0,
        dismissals: DISMISSALS,
    })
}

#[test]
fn three_interrupts_fit_in_ten_minutes_and_the_fourth_waits_for_the_first_to_age() {
    let mut attention = spent(0.0);
    assert_eq!(
        attention.ask(Banner, &Plugin, 3.0 * MINUTE),
        Err(Refused::Quota {
            retry_ms: 7.0 * MINUTE
        })
    );
    assert_eq!(attention.ask(Banner, &Plugin, WINDOW_MS), Ok(()));
}

#[test]
fn every_kind_of_interrupt_spends_the_same_quota() {
    let mut attention = Attention::default();
    assert_eq!(attention.ask(Expand, &Plugin, 0.0), Ok(()));
    assert_eq!(attention.ask(Flash, &Plugin, 0.0), Ok(()));
    assert_eq!(attention.ask(OwnPage, &Plugin, 0.0), Ok(()));
    assert!(matches!(
        attention.ask(Banner, &Plugin, 0.0),
        Err(Refused::Quota { .. })
    ));
}

#[test]
fn a_click_gives_one_interrupt_back_and_clears_the_dismissals() {
    let mut attention = spent(0.0);
    attention.dismissed(&Plugin, 3.0 * MINUTE);
    attention.dismissed(&Plugin, 3.0 * MINUTE);
    assert!(attention.acted(3.0 * MINUTE));
    assert_eq!(attention.ask(Banner, &Plugin, 3.0 * MINUTE), Ok(()));
    assert!(!attention.dismissed(&Plugin, 3.0 * MINUTE));
    assert!(!Attention::default().acted(0.0));
}

#[test]
fn three_dismissals_in_a_row_demote_and_restoring_starts_clean() {
    let mut attention = Attention::default();
    assert!(!attention.dismissed(&Plugin, 1.0));
    assert!(!attention.dismissed(&Plugin, 2.0));
    assert!(attention.dismissed(&Plugin, 3.0));
    assert_eq!(
        attention.demotion(),
        Some(Demotion {
            at: 3.0,
            dismissals: 3
        })
    );
    assert!(!attention.dismissed(&Plugin, 4.0));
    assert_eq!(attention.ask(Banner, &Plugin, 5.0), Err(Refused::Demoted));
    attention.restore();
    assert_eq!(attention.demotion(), None);
    assert_eq!(attention.ask(Banner, &Plugin, 5.0), Ok(()));
}

#[test]
fn what_must_reach_the_user_is_never_counted_or_demoted() {
    let mut attention = spent(0.0);
    for cause in [NeedsAnswer, Timer] {
        for _ in 0..10 {
            assert_eq!(attention.ask(Banner, &cause, 0.0), Ok(()));
            assert!(!attention.dismissed(&cause, 0.0));
        }
        assert_eq!(demoted().ask(Banner, &cause, 0.0), Ok(()));
    }
    assert_eq!(attention.demotion(), None);
}

#[test]
fn the_users_own_actions_and_chosen_sources_are_not_counted_but_can_demote() {
    for cause in [UserEvent { at: 0.0 }, Source("chat".to_owned())] {
        let mut attention = spent(0.0);
        assert_eq!(attention.ask(Banner, &cause, 0.0), Ok(()));
        for _ in 0..DISMISSALS {
            attention.dismissed(&cause, 0.0);
        }
        assert_eq!(attention.ask(Banner, &cause, 0.0), Err(Refused::Demoted));
    }
}

#[test]
fn expanding_and_flashing_keep_thirty_seconds_between_two() {
    for kind in [Expand, Flash] {
        let mut attention = Attention::default();
        assert_eq!(attention.ask(kind, &Timer, 0.0), Ok(()));
        assert_eq!(
            attention.ask(kind, &Timer, 10_000.0),
            Err(Refused::TooSoon { retry_ms: 20_000.0 })
        );
        let by_user = UserEvent { at: 10_000.0 };
        assert_eq!(attention.ask(kind, &by_user, 10_000.0), Ok(()));
        assert_eq!(attention.ask(kind, &Timer, 10_000.0 + GAP_MS), Ok(()));
    }
}

#[test]
fn a_claim_that_does_not_hold_counts_like_any_other() {
    let check = |cause: Cause| cause.checked(|source| source == "chat", 5_000.0);
    assert_eq!(check(UserEvent { at: 4_000.0 }), UserEvent { at: 4_000.0 });
    assert_eq!(check(UserEvent { at: 3_999.0 }), Plugin);
    assert_eq!(check(UserEvent { at: 5_001.0 }), Plugin);
    assert_eq!(check(Source("chat".to_owned())), Source("chat".to_owned()));
    assert_eq!(check(Source("ads".to_owned())), Plugin);
}

#[test]
fn a_hidden_island_can_be_summoned_three_times_a_minute() {
    let mut attention = Attention::default();
    for _ in 0..SUMMONS_PER_WINDOW {
        assert_eq!(attention.summon(0.0), Ok(()));
    }
    assert_eq!(
        attention.summon(20_000.0),
        Err(Refused::Quota { retry_ms: 40_000.0 })
    );
    assert_eq!(attention.summon(60_000.0), Ok(()));
}
