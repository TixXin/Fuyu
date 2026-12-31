use super::{banner, question};
use crate::{
    arbiter::{
        attention::Cause,
        banner::Banner,
        form::{AWAY_MS, LONGEST_WAIT_MS, Place, Preset, can_wait, is_away, is_back, keeps_waiting, mode_of},
        notices::{Mode, Notices, Route},
    },
    bar::closed::{ClosedBar, Content},
};

const TOP: Place = Place { content: Content::Auto, upright: false, flips: true, just_acted: false };

fn usual(mode: Mode) -> Notices {
    Notices { mode, ..Notices::default() }
}

fn alarm() -> Banner {
    Banner { cause: Cause::Timer, ..banner("a", "alarm") }
}

#[test]
fn an_ordinary_alert_comes_the_way_the_user_chose() {
    let chat = banner("a", "chat");
    for mode in Mode::ALL {
        let shown = if mode.suits_everything() { mode } else { Mode::Peek };
        assert_eq!(mode_of(&usual(mode), &chat, TOP), shown);
    }
    let mut settings = usual(Mode::Peek);
    settings.routes.insert("a#chat".into(), Route { mode: Some(Mode::Flip), ..Route::default() });
    assert_eq!(mode_of(&settings, &chat, TOP), Mode::Flip);
    assert_eq!(mode_of(&settings, &banner("a", "news"), TOP), Mode::Peek);
}

#[test]
fn a_question_stays_a_full_card_unless_its_own_source_asks_for_a_peek() {
    let ask = question("a", "ask");
    for mode in Mode::ALL {
        assert_eq!(mode_of(&usual(mode), &ask, TOP), Mode::Banner);
    }
    let mut settings = usual(Mode::Glance);
    for (own, shown) in [(Mode::Peek, Mode::Peek), (Mode::Tag, Mode::Tag), (Mode::Drop, Mode::Drop), (Mode::Flip, Mode::Banner), (Mode::Glance, Mode::Banner)] {
        settings.routes.insert("a#ask".into(), Route { mode: Some(own), ..Route::default() });
        assert_eq!(mode_of(&settings, &ask, TOP), shown);
    }
}

#[test]
fn an_alert_with_its_own_view_keeps_to_the_card_where_it_always_did() {
    let rich = Banner { has_view: true, ..banner("a", "done") };
    let shown = Mode::ALL.map(|mode| mode_of(&usual(mode), &rich, TOP));
    assert_eq!(shown, [
        Mode::Peek, Mode::Banner, Mode::Banner, Mode::Flip, Mode::Banner, Mode::Drop,
        Mode::Jelly, Mode::Ripple, Mode::Peek, Mode::Peek, Mode::Peek, Mode::Glance,
    ]);
}

#[test]
fn an_alarm_is_never_reduced_to_something_easy_to_miss() {
    for mode in Mode::ALL {
        let shown = mode_of(&usual(mode), &alarm(), TOP);
        assert!(matches!(shown, Mode::Banner | Mode::Peek | Mode::Jelly | Mode::Drop), "{mode:?} became {shown:?}");
    }
}

#[test]
fn a_form_the_place_cannot_draw_becomes_the_nearest_one() {
    let chat = banner("a", "chat");
    let side = Place { upright: true, flips: false, ..TOP };
    assert_eq!(mode_of(&usual(Mode::Peek), &chat, side), Mode::Banner);
    assert_eq!(mode_of(&usual(Mode::Jelly), &chat, side), Mode::Banner);
    assert_eq!(mode_of(&usual(Mode::Drop), &chat, side), Mode::Banner);
    assert_eq!(mode_of(&usual(Mode::Flip), &chat, side), Mode::Banner);
    assert_eq!(mode_of(&usual(Mode::Flip), &chat, Place { flips: false, ..TOP }), Mode::Peek);
    let fixed = Place { content: Content::Fixed, ..TOP };
    assert_eq!(mode_of(&usual(Mode::Line), &chat, fixed), Mode::Glance);
    let borrow = Place { content: Content::Borrow, ..TOP };
    assert_eq!(mode_of(&usual(Mode::Line), &chat, borrow), Mode::Line);
}

#[test]
fn only_what_the_user_just_did_comes_up_at_the_pointer() {
    let acting = Place { just_acted: true, ..TOP };
    let copied = Banner { near_pointer: true, ..banner("a", "copied") };
    assert_eq!(mode_of(&usual(Mode::Glance), &copied, acting), Mode::Pointer);
    assert_eq!(mode_of(&usual(Mode::Glance), &copied, TOP), Mode::Glance);
    let by_hand = Banner { cause: Cause::UserEvent { at: 0.0 }, ..copied.clone() };
    assert_eq!(mode_of(&usual(Mode::Panel), &by_hand, TOP), Mode::Pointer);
    let mut settings = usual(Mode::Panel);
    settings.routes.insert("a#copied".into(), Route { mode: Some(Mode::Banner), ..Route::default() });
    assert_eq!(mode_of(&settings, &copied, acting), Mode::Banner);
    settings.routes.insert("a#copied".into(), Route { mode: Some(Mode::Pointer), ..Route::default() });
    assert_eq!(mode_of(&settings, &copied, TOP), Mode::Peek);
    let rich = Banner { has_view: true, ..copied };
    assert_eq!(mode_of(&settings, &rich, acting), Mode::Peek);
}

#[test]
fn a_question_goes_to_its_window_and_hangs_under_the_island_when_that_is_not_known() {
    let mut settings = usual(Mode::Peek);
    settings.routes.insert("a#ask".into(), Route { mode: Some(Mode::Window), ..Route::default() });
    let lost = question("a", "ask");
    let known = Banner { window: Some(7), ..lost.clone() };
    let side = Place { upright: true, flips: false, ..TOP };
    assert_eq!((mode_of(&settings, &known, TOP), mode_of(&settings, &known, side)), (Mode::Window, Mode::Window));
    assert_eq!((mode_of(&settings, &lost, TOP), mode_of(&settings, &lost, side)), (Mode::Tag, Mode::Banner));
}

#[test]
fn being_away_starts_at_ten_minutes_or_a_locked_screen_and_ends_with_a_touch() {
    assert!(!is_away(Some(AWAY_MS - 1.0), false) && is_away(Some(AWAY_MS), false));
    assert!(is_away(Some(0.0), true) && !is_away(None, false));
    assert!(is_back(Some(10.0), false) && !is_back(Some(10.0), true) && !is_back(Some(5_000.0), false));
}

#[test]
fn only_alerts_that_are_not_urgent_wait_for_a_pause_and_not_for_long() {
    let settings = Notices { waits: true, ..Notices::default() };
    assert!(can_wait(&settings, &banner("a", "chat")));
    assert!(!can_wait(&Notices::default(), &banner("a", "chat")));
    assert!(!can_wait(&settings, &question("a", "ask")) && !can_wait(&settings, &alarm()));
    let mine = Banner { cause: Cause::UserEvent { at: 1.0 }, ..banner("a", "volume") };
    assert!(!can_wait(&settings, &mine));
    assert!(keeps_waiting(Some(0.0), 0.0) && keeps_waiting(Some(1_999.0), LONGEST_WAIT_MS - 1.0));
    assert!(!keeps_waiting(Some(2_000.0), 0.0) && !keeps_waiting(Some(0.0), LONGEST_WAIT_MS));
    assert!(!keeps_waiting(None, 0.0));
}

#[test]
fn the_new_forms_are_kept_beside_the_old_ones_so_an_older_version_still_reads_them() {
    let mut settings = usual(Mode::Peek);
    settings.routes.insert("a#chat".into(), Route { mode: Some(Mode::Glance), ..Route::default() });
    settings.routes.insert("a#news".into(), Route { mode: Some(Mode::Panel), ..Route::default() });
    let kept = serde_json::to_value(settings.clone().stored()).unwrap();
    assert_eq!((&kept["mode"], &kept["form"]), (&"banner".into(), &"peek".into()));
    let chat = &kept["routes"]["a#chat"];
    assert_eq!((&chat["mode"], &chat["form"]), (&"line".into(), &"glance".into()));
    assert!(kept["routes"]["a#news"].get("form").is_none());
    let back: Notices = serde_json::from_value(kept.clone()).unwrap();
    assert_eq!(back.cleaned(), settings);
    let mut changed_there = kept;
    changed_there["mode"] = "panel".into();
    let back: Notices = serde_json::from_value(changed_there).unwrap();
    assert_eq!(back.cleaned().mode, Mode::Panel);
}

#[test]
fn a_preset_is_known_by_what_it_sets_and_leaves_the_rest_alone() {
    let mut closed = ClosedBar { items: vec!["a#clock".into()], ..ClosedBar::default() };
    let mut notices = Notices { paused: true, ..Notices::default() };
    notices.set_source("a", "chat", Some(false));
    let before = notices.clone();
    assert_eq!(Preset::of(&closed, &notices), None);
    for preset in Preset::ALL {
        preset.wear(&mut closed, &mut notices);
        assert_eq!(Preset::of(&closed, &notices), Some(preset));
        assert_eq!((&notices.wishes, notices.paused), (&before.wishes, true));
        assert_eq!(closed.items, ["a#clock"]);
    }
    notices.waits = !notices.waits;
    assert_eq!(Preset::of(&closed, &notices), None);
}
