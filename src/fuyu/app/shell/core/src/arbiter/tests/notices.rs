use super::{banner, question, said};
use crate::arbiter::{
    attention::{Interrupt, Refused},
    banner::{Closed, USUAL_MS},
    desk::{Desk, Reply, Switches},
    gate::{MERGE_MS, TINT_GAP_MS},
    limits::Tone,
    notices::{Notices, Route},
    signals::Signals,
};

#[test]
fn changing_sources_while_paused_drops_only_the_disabled_ones_before_resuming() {
    let mut desk = Desk::default();
    desk.set_quiet(true, 0.0);
    let mut settings = Notices::default();
    for (owner, id) in [("a", "chat"), ("b", "chat"), ("a", "news")] {
        desk.banner(banner(owner, id), 1.0);
    }
    settings.wishes.order.push("a".into());
    settings.set_source("a", "chat", Some(false));
    let told = desk.apply_wishes(settings.wishes.clone(), 5.0);
    assert_eq!(said(&told), ["withdrawn chat"]);
    assert_eq!(said(&desk.set_quiet(false, 10.0)), ["shown news"]);
    assert_eq!(desk.banner(question("a", "chat"), 11.0).0, Reply::Refused(Refused::SwitchedOff));
    assert_eq!(said(&desk.withdraw("a", "news", 12.0)), ["withdrawn news", "shown chat"]);
    settings.wishes.switches.insert("b".into(), Switches { busy: false, ..Switches::default() });
    desk.set_busy("b", true);
    desk.apply_wishes(settings.wishes, 13.0);
    assert!(!desk.is_busy());
    desk.apply_wishes(Default::default(), 14.0);
    assert!(desk.is_busy());
}

#[test]
fn an_identical_update_does_not_restart_the_clock_or_spend_another_interrupt() {
    let mut desk = Desk::default();
    assert_eq!(desk.banner(banner("a", "1"), 0.0).0, Reply::Shown);
    assert!(desk.accompany(Interrupt::Expand, 0.0));
    assert!(!desk.accompany(Interrupt::Expand, 10.0));
    assert!(desk.banner(banner("a", "1"), 100.0).1.is_empty());
    assert_eq!(said(&desk.tick(USUAL_MS)), ["expired 1"]);
    assert_eq!(desk.banner(banner("a", "2"), USUAL_MS).0, Reply::Shown);
    assert!(desk.accompany(Interrupt::Flash, USUAL_MS));
    assert_eq!(desk.banner(banner("a", "3"), USUAL_MS).0, Reply::Queued { ahead: 1 });
    assert!(matches!(desk.banner(banner("a", "4"), USUAL_MS).0, Reply::Refused(Refused::Quota { .. })));
}

#[test]
fn lights_merge_then_respect_order_ownership_and_quiet() {
    let mut desk = Desk::default();
    let mut settings = Notices::default();
    let mut lights = Signals::default();
    let (a, b) = (banner("a", "chat"), banner("b", "chat"));
    for owner in ["a", "b"] {
        settings.routes.insert(format!("{owner}#chat"), Route { glow: true, tint: true, ..Route::default() });
    }
    lights.offer(&a, Tone::Info, &settings, 0.0);
    lights.offer(&a, Tone::Success, &settings, 1.0);
    assert_eq!(lights.colors(&desk, 1.0), (None, None));
    lights.tick(&desk, &settings, MERGE_MS);
    lights.offer(&b, Tone::Danger, &settings, MERGE_MS);
    lights.tick(&desk, &settings, 2.0 * MERGE_MS);
    assert_eq!(lights.colors(&desk, 501.0), (Some(Tone::Danger), Some(Tone::Success)));
    settings.wishes.order = vec!["b".into()];
    desk.apply_wishes(settings.wishes.clone(), 510.0);
    assert_eq!(lights.colors(&desk, 510.0), (Some(Tone::Danger), Some(Tone::Danger)));
    lights.stop("b");
    lights.offer(&a, Tone::Warning, &settings, 600.0);
    lights.tick(&desk, &settings, 900.0);
    assert_eq!(lights.colors(&desk, 901.0), (Some(Tone::Warning), Some(Tone::Success)));
    let later = MERGE_MS + TINT_GAP_MS;
    lights.tick(&desk, &settings, later);
    assert_eq!(lights.colors(&desk, later), (None, Some(Tone::Warning)));
    desk.set_quiet(true, later);
    lights.tick(&desk, &settings, later);
    assert_eq!(lights.colors(&desk, later), (None, None));
    lights.close(&a, Closed::Withdrawn);
}

#[test]
fn an_enabled_source_goes_to_the_system_once_when_the_island_is_hidden() {
    use crate::arbiter::{banner::Room, outlet::Errand};

    let mut settings = Notices::default();
    settings.set_source("mail", "direct", Some(true));
    let mut desk = Desk::new(settings.wishes, []);
    desk.set_room(Room::Gone, 0.0);
    desk.set_quiet(true, 0.0);
    let reply = desk.banner(banner("mail", "direct"), 1.0).0;
    assert_eq!(reply, Reply::Queued { ahead: 0 });
    assert!(desk.errands(1.0).is_empty());
    desk.set_quiet(false, 2.0);
    assert!(matches!(desk.errands(2.0).as_slice(), [Errand::Show(item)] if item.is("mail", "direct")));
    desk.toast_shown("mail", "direct");
    assert_eq!(said(&desk.set_room(Room::Open, 3.0)), ["expired direct"]);
    assert!(desk.banners().shown().is_none());
}

#[test]
fn withdrawing_a_tinted_banner_does_not_bypass_the_tint_cooldown_for_the_same_tone() {
    let desk = Desk::default();
    let mut settings = Notices::default();
    settings.routes.insert(
        "a#alert".into(),
        Route {
            tint: true,
            ..Route::default()
        },
    );
    let mut lights = Signals::default();
    let first = banner("a", "alert");
    lights.offer(&first, Tone::Danger, &settings, 0.0);
    lights.tick(&desk, &settings, MERGE_MS);
    assert_eq!(lights.colors(&desk, MERGE_MS), (None, Some(Tone::Danger)));
    lights.close(&first, Closed::Withdrawn);
    assert_eq!(lights.colors(&desk, 500.0), (None, None));

    lights.offer(&first, Tone::Danger, &settings, 1_000.0);
    lights.tick(&desk, &settings, 1_000.0 + MERGE_MS);
    assert_eq!(lights.colors(&desk, 1_000.0 + MERGE_MS), (None, None));
    assert_eq!(lights.due_at(), Some(MERGE_MS + TINT_GAP_MS));

    let ready = MERGE_MS + TINT_GAP_MS;
    lights.tick(&desk, &settings, ready);
    assert_eq!(lights.colors(&desk, ready), (None, Some(Tone::Danger)));

    lights.offer(&first, Tone::Danger, &settings, ready + 1_000.0);
    lights.tick(&desk, &settings, ready + 1_000.0 + MERGE_MS);
    assert_eq!(lights.due_at(), None);

    lights.offer(&first, Tone::Danger, &settings, ready + TINT_GAP_MS);
    lights.tick(&desk, &settings, ready + TINT_GAP_MS + MERGE_MS);
    assert_eq!(lights.due_at(), None);

    let switched = ready + TINT_GAP_MS + 1_000.0;
    lights.offer(&first, Tone::Success, &settings, switched);
    lights.tick(&desk, &settings, switched + MERGE_MS);
    assert_eq!(
        lights.colors(&desk, switched + MERGE_MS),
        (None, Some(Tone::Success))
    );
}
