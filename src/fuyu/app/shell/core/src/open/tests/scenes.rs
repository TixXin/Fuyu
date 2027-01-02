use std::collections::BTreeSet;

use crate::open::{
    apps::{AppAction, AppRule, Listed},
    scenes::{Busy, Filled, Front, Move, SCENES, Scene, SceneSettings, When, Yield, Yielding},
    tuck::TuckedBy,
};

const NOWHERE: Filled = Filled {
    somewhere: false,
    here: false,
};
const HERE: Filled = Filled {
    somewhere: true,
    here: true,
};
const ELSEWHERE: Filled = Filled {
    somewhere: true,
    here: false,
};
const NOTHING: Yielding = Yielding {
    quiet: false,
    tuck: false,
    leaves_no_strip: false,
    lets_through: false,
};
const FULL: Yielding = Yielding {
    quiet: true,
    tuck: true,
    leaves_no_strip: true,
    lets_through: true,
};
const HUSHED: Yielding = Yielding {
    quiet: true,
    lets_through: true,
    ..NOTHING
};
const WINDOWED: Yielding = Yielding {
    tuck: true,
    ..NOTHING
};

fn front(process: &str) -> Front {
    Front {
        process: process.to_owned(),
        here: true,
        ..Front::default()
    }
}

fn listed(process: &str, action: AppAction) -> SceneSettings {
    SceneSettings {
        apps: vec![AppRule {
            action,
            ..AppRule::new(process, process)
        }],
        ..with(&[Scene::Apps])
    }
}

fn with(scenes: &[Scene]) -> SceneSettings {
    SceneSettings {
        quiet_in_fullscreen: false,
        tucks_in: scenes.iter().copied().collect(),
        ..SceneSettings::default()
    }
}

fn sees(settings: &SceneSettings, filled: Filled, front: &Front) -> Yielding {
    settings.yielding(filled, Some(front), Busy::default())
}

#[test]
fn each_action_does_only_what_it_says_while_the_listed_app_is_in_front() {
    let game = front("game.exe");
    let seen = |action| sees(&listed("game.exe", action), NOWHERE, &game);
    assert_eq!(seen(AppAction::Both), FULL);
    assert_eq!(
        seen(AppAction::Tuck),
        Yielding {
            quiet: false,
            ..FULL
        }
    );
    assert_eq!(seen(AppAction::Quiet), HUSHED);
    let both = listed("game.exe", AppAction::Both);
    assert_eq!(sees(&both, NOWHERE, &front("other.exe")), NOTHING);
    assert_eq!(both.yielding(NOWHERE, None, Busy::default()), NOTHING);
}

#[test]
fn an_app_on_another_screen_keeps_the_island_quiet_but_where_it_is() {
    let away = Front {
        here: false,
        ..front("game.exe")
    };
    let quiet = Yielding {
        quiet: true,
        ..NOTHING
    };
    assert_eq!(
        sees(&listed("game.exe", AppAction::Both), NOWHERE, &away),
        quiet
    );
    let fullscreen = SceneSettings {
        quiet_in_fullscreen: true,
        ..with(&[Scene::Fullscreen])
    };
    assert_eq!(sees(&fullscreen, ELSEWHERE, &front("notes.exe")), quiet);
    assert_eq!(sees(&fullscreen, HERE, &front("notes.exe")), FULL);
}

#[test]
fn a_listed_app_counts_on_its_own_screen_even_when_the_full_one_is_elsewhere() {
    let settings = SceneSettings {
        quiet_in_fullscreen: true,
        tucks_in: [Scene::Fullscreen, Scene::Apps].into(),
        ..listed("obs64.exe", AppAction::Quiet)
    };
    assert_eq!(sees(&settings, ELSEWHERE, &front("obs64.exe")), HUSHED);
}

#[test]
fn the_list_and_the_full_screen_rules_add_up() {
    let settings = SceneSettings {
        quiet_in_fullscreen: true,
        ..listed("obs64.exe", AppAction::Tuck)
    };
    assert_eq!(sees(&settings, HERE, &front("obs64.exe")), FULL);
    assert_eq!(sees(&settings, HERE, &front("game.exe")), HUSHED);
}

fn waits(action: AppAction) -> SceneSettings {
    let mut settings = listed("slides.exe", action);
    settings.apps[0].only_when_filled = true;
    settings
}

#[test]
fn an_app_that_waits_until_it_fills_the_screen_leaves_a_windowed_island_alone() {
    let windowed = front("slides.exe");
    let maximized = Front {
        maximized: true,
        ..windowed.clone()
    };
    let both = waits(AppAction::Both);
    assert_eq!(sees(&both, NOWHERE, &windowed), NOTHING);
    assert_eq!(sees(&both, NOWHERE, &maximized), FULL);
    assert_eq!(sees(&both, HERE, &windowed), FULL);
    assert_eq!(sees(&both, ELSEWHERE, &windowed), NOTHING);
    let away = Front {
        here: false,
        ..windowed.clone()
    };
    assert!(sees(&both, ELSEWHERE, &away).quiet);
    assert_eq!(sees(&waits(AppAction::Tuck), NOWHERE, &windowed), NOTHING);
    assert_eq!(sees(&waits(AppAction::Quiet), NOWHERE, &windowed), HUSHED);
}

const QUIET_AWAY: Yielding = Yielding {
    quiet: true,
    ..NOTHING
};

#[test]
fn two_screens_away_from_the_island_can_have_different_fullscreen_states() {
    let settings = waits(AppAction::Both);
    let away = Front {
        here: false,
        ..front("slides.exe")
    };
    let sampled = |filled, full| settings.yielding_on_front(filled, Some(&away), full, Busy::default());

    assert_eq!(sees(&settings, ELSEWHERE, &away), QUIET_AWAY);
    assert_eq!(sampled(ELSEWHERE, false), NOTHING);
    assert_eq!(sampled(ELSEWHERE, true), QUIET_AWAY);

    assert_eq!(sees(&settings, HERE, &away), NOTHING);
    assert_eq!(sampled(HERE, true), QUIET_AWAY);
    assert_eq!(sampled(HERE, false), NOTHING);
    assert_eq!(sampled(NOWHERE, false), NOTHING);
}

#[test]
fn the_list_follows_the_current_front_app_and_its_screen() {
    let settings = waits(AppAction::Both);
    let slides = front("slides.exe");
    let other = front("notes.exe");
    let sampled = |filled, app: &Front, full| {
        settings.yielding_on_front(filled, Some(app), full, Busy::default())
    };
    assert_eq!(sampled(NOWHERE, &slides, false), NOTHING);
    assert_eq!(sampled(HERE, &slides, true), FULL);
    assert_eq!(sampled(HERE, &other, true), NOTHING);
    assert_eq!(settings.yielding(ELSEWHERE, None, Busy::default()), NOTHING);
    assert_eq!(sampled(ELSEWHERE, &slides, false), NOTHING);
    assert_eq!(sampled(NOWHERE, &slides, true), NOTHING);
}

#[test]
fn a_windowed_front_screen_still_allows_maximization_and_independent_rules() {
    let slides = front("slides.exe");
    let maximized = Front {
        maximized: true,
        ..slides.clone()
    };
    let away = Front {
        here: false,
        ..slides.clone()
    };
    let maximized_away = Front {
        here: false,
        ..maximized.clone()
    };
    let sampled = |settings: &SceneSettings, filled, app: &Front| {
        settings.yielding_on_front(filled, Some(app), false, Busy::default())
    };
    let mut both = waits(AppAction::Both);
    assert_eq!(sampled(&both, NOWHERE, &maximized), FULL);
    assert_eq!(sampled(&both, ELSEWHERE, &maximized_away), QUIET_AWAY);
    assert_eq!(sampled(&waits(AppAction::Quiet), NOWHERE, &slides), HUSHED);
    assert_eq!(sampled(&waits(AppAction::Tuck), NOWHERE, &slides), NOTHING);
    assert_eq!(sampled(&listed("slides.exe", AppAction::Both), NOWHERE, &slides), FULL);

    both.quiet_in_fullscreen = true;
    assert_eq!(sampled(&both, ELSEWHERE, &away), QUIET_AWAY);
    assert_eq!(sampled(&both, HERE, &away), HUSHED);
    both.tucks_in.insert(Scene::Fullscreen);
    assert_eq!(sampled(&both, HERE, &away), FULL);
    assert_eq!(sampled(&both, ELSEWHERE, &away), QUIET_AWAY);
}

#[test]
fn a_maximized_window_or_a_browser_tucks_the_island_and_still_leaves_a_strip() {
    let maximized = Front {
        maximized: true,
        ..front("code.exe")
    };
    let browser = Front {
        browser: true,
        ..front("chrome.exe")
    };
    for (scene, app) in [(Scene::Maximized, maximized), (Scene::Browser, browser)] {
        let settings = with(&[scene]);
        assert_eq!(sees(&settings, NOWHERE, &app), WINDOWED);
        assert_eq!(sees(&settings, NOWHERE, &front("other.exe")), NOTHING);
        assert_eq!(sees(&settings, HERE, &app), NOTHING);
        let away = Front {
            here: false,
            ..app.clone()
        };
        assert_eq!(sees(&settings, NOWHERE, &away), NOTHING);
        for busy in [
            Busy {
                card_shown: true,
                ..Busy::default()
            },
            Busy {
                on_taskbar: true,
                ..Busy::default()
            },
        ] {
            assert_eq!(settings.yielding(NOWHERE, Some(&app), busy), NOTHING);
        }
        let with_fullscreen = with(&[scene, Scene::Fullscreen]);
        assert!(sees(&with_fullscreen, HERE, &app).leaves_no_strip);
    }
}

#[test]
fn fullscreen_on_another_screen_still_lets_a_local_browser_or_maximized_window_tuck() {
    let maximized = Front {
        maximized: true,
        ..front("code.exe")
    };
    let browser = Front {
        browser: true,
        ..front("chrome.exe")
    };
    let plain = front("notes.exe");
    let quiet_tuck = Yielding {
        quiet: true,
        tuck: true,
        leaves_no_strip: false,
        lets_through: false,
    };
    for (scene, app) in [(Scene::Maximized, maximized), (Scene::Browser, browser)] {
        let mut only_window = with(&[scene]);
        assert_eq!(sees(&only_window, ELSEWHERE, &app), WINDOWED);
        assert_eq!(sees(&only_window, ELSEWHERE, &plain), NOTHING);
        assert_eq!(sees(&only_window, HERE, &app), NOTHING);
        assert_eq!(
            only_window.yielding_on_front(HERE, Some(&app), true, Busy::default()),
            NOTHING
        );
        let away = Front {
            here: false,
            ..app.clone()
        };
        assert_eq!(sees(&only_window, ELSEWHERE, &away), NOTHING);

        only_window.quiet_in_fullscreen = true;
        assert_eq!(sees(&only_window, ELSEWHERE, &app), quiet_tuck);
        assert_eq!(sees(&only_window, ELSEWHERE, &plain), QUIET_AWAY);
        assert_eq!(sees(&only_window, HERE, &app), HUSHED);
        assert_eq!(
            only_window.yielding_on_front(HERE, Some(&app), true, Busy::default()),
            HUSHED
        );
        assert_eq!(sees(&only_window, ELSEWHERE, &away), QUIET_AWAY);

        let with_fullscreen = SceneSettings {
            quiet_in_fullscreen: true,
            ..with(&[scene, Scene::Fullscreen])
        };
        assert_eq!(sees(&with_fullscreen, ELSEWHERE, &app), quiet_tuck);
        assert_eq!(sees(&with_fullscreen, ELSEWHERE, &plain), QUIET_AWAY);
        assert_eq!(sees(&with_fullscreen, HERE, &app), FULL);
        assert_eq!(
            with_fullscreen.yielding_on_front(HERE, Some(&app), true, Busy::default()),
            FULL
        );
    }
}

#[test]
fn with_the_apps_scene_off_the_list_still_hushes_but_does_not_tuck() {
    let settings = SceneSettings {
        tucks_in: BTreeSet::new(),
        ..listed("game.exe", AppAction::Both)
    };
    assert_eq!(sees(&settings, NOWHERE, &front("game.exe")), HUSHED);
}

#[test]
fn nothing_is_watched_that_no_setting_needs() {
    let none = with(&[]);
    assert!(!none.watches_fullscreen() && !none.watches_front());
    let usual = SceneSettings::default();
    assert!(usual.watches_fullscreen() && !usual.watches_front());
    assert!(with(&[Scene::Browser]).watches_front());
    assert!(listed("game.exe", AppAction::Quiet).watches_front());
}

fn every_choice() -> Vec<SceneSettings> {
    let lists = [
        None,
        Some(AppAction::Quiet),
        Some(AppAction::Tuck),
        Some(AppAction::Both),
    ];
    let mut every = Vec::new();
    for bits in 0..32_u32 {
        for list in lists {
            let scenes: Vec<Scene> = SCENES
                .into_iter()
                .enumerate()
                .filter(|(at, _)| bits & (1 << at) != 0)
                .map(|(_, scene)| scene)
                .collect();
            every.push(SceneSettings {
                when_idle: bits & 16 != 0,
                apps: list.map_or(Vec::new(), |action| listed("game.exe", action).apps),
                ..with(&scenes)
            });
        }
    }
    every
}

fn tucks_at(settings: &SceneSettings) -> Vec<Scene> {
    let moment = |scene| match scene {
        Scene::Fullscreen => (HERE, front("other.exe")),
        Scene::Apps => (NOWHERE, front("game.exe")),
        Scene::Maximized => (
            NOWHERE,
            Front {
                maximized: true,
                ..front("other.exe")
            },
        ),
        Scene::Browser => (
            NOWHERE,
            Front {
                browser: true,
                ..front("other.exe")
            },
        ),
    };
    let tucks = |scene: &Scene| {
        let (filled, front) = moment(*scene);
        sees(settings, filled, &front).tuck
    };
    SCENES.into_iter().filter(tucks).collect()
}

fn chosen(settings: &SceneSettings, when: When) -> SceneSettings {
    let mut settings = settings.clone();
    settings.choose(when);
    settings
}

#[test]
fn each_way_can_be_picked_from_any_settings_and_leaves_the_list_alone() {
    for settings in every_choice() {
        for when in [When::Never, When::Scenes, When::Idle] {
            let picked = chosen(&settings, when);
            assert_eq!(picked.when(), when, "{settings:?}");
            assert_eq!(picked.apps, settings.apps);
            if when == When::Never {
                assert_eq!(tucks_at(&picked), []);
            }
            if when == settings.when() {
                assert_eq!(picked, settings);
            }
        }
    }
}

#[test]
fn coming_back_from_never_brings_back_the_scenes_chosen_before() {
    for settings in every_choice() {
        if settings.when() == When::Never {
            continue;
        }
        let before = tucks_at(&settings);
        let never = chosen(&settings, When::Never);
        let text = serde_json::to_string(&never).expect("it can be saved");
        let read: SceneSettings = serde_json::from_str(&text).expect("it can be read");
        let back = tucks_at(&chosen(&read, When::Scenes));
        let usual = SceneSettings {
            apps: settings.apps.clone(),
            ..with(&[Scene::Fullscreen, Scene::Apps])
        };
        let wanted = if before.is_empty() {
            tucks_at(&usual)
        } else {
            before
        };
        assert_eq!(back, wanted);
        let idle = chosen(&read, When::Idle);
        assert_eq!(tucks_at(&chosen(&idle, When::Scenes)), back);
    }
    let usual = SceneSettings::default();
    assert_eq!(usual.when(), When::Scenes);
    assert_eq!(chosen(&chosen(&usual, When::Never), When::Scenes), usual);
}

#[test]
fn switching_off_the_last_scene_by_hand_is_remembered_like_picking_never() {
    let mut settings = with(&[Scene::Browser]);
    settings.set_scene(Scene::Browser, false);
    assert_eq!(settings.when(), When::Never);
    assert_eq!(tucks_at(&chosen(&settings, When::Scenes)), [Scene::Browser]);
    settings.set_scene(Scene::Maximized, true);
    settings.choose(When::Never);
    assert_eq!(
        tucks_at(&chosen(&settings, When::Scenes)),
        [Scene::Maximized]
    );
}

#[test]
fn remembered_scenes_with_nothing_left_to_tuck_for_fall_back_to_full_screen() {
    let mut settings = listed("game.exe", AppAction::Tuck);
    settings.choose(When::Never);
    settings.apps.clear();
    settings.choose(When::Scenes);
    assert_eq!(settings.when(), When::Scenes);
    assert_eq!(tucks_at(&settings), [Scene::Fullscreen]);
}

#[derive(Clone, Copy)]
enum Is {
    Out,
    Open,
    Away,
    Peeking,
    AwayByUser,
}

fn moves(steps: &[(bool, Is)]) -> Vec<Option<Move>> {
    let mut island = Yield::default();
    let rule = Some(TuckedBy::Rule);
    steps
        .iter()
        .map(|(tuck, is)| {
            let (open, tucked, by) = match is {
                Is::Out => (false, false, None),
                Is::Open => (true, false, None),
                Is::Away => (false, true, rule),
                Is::Peeking => (false, false, rule),
                Is::AwayByUser => (false, true, Some(TuckedBy::User)),
            };
            island.next(*tuck, open, tucked, by)
        })
        .collect()
}

const TUCK: Option<Move> = Some(Move::Tuck);
const SHOW: Option<Move> = Some(Move::Show);

#[test]
fn an_island_opened_and_closed_in_full_screen_goes_away_again_and_returns_at_the_end() {
    let steps = [
        (true, Is::Out),
        (true, Is::Away),
        (true, Is::Open),
        (true, Is::Out),
        (true, Is::Away),
        (false, Is::Away),
    ];
    assert_eq!(moves(&steps), [TUCK, None, None, TUCK, None, SHOW]);
    let left_first = [
        (true, Is::Out),
        (true, Is::Open),
        (false, Is::Open),
        (false, Is::Out),
    ];
    assert_eq!(moves(&left_first), [TUCK, None, None, None]);
    assert_eq!(moves(&[(false, Is::Open), (false, Is::Out)]), [None, None]);
    let while_open = [
        (false, Is::Open),
        (true, Is::Open),
        (true, Is::Away),
        (false, Is::Away),
    ];
    assert_eq!(moves(&while_open), [None, TUCK, None, SHOW]);
}

#[test]
fn an_island_the_user_tucked_stays_tucked_unless_they_used_it_in_full_screen() {
    assert_eq!(
        moves(&[(true, Is::AwayByUser), (false, Is::AwayByUser)]),
        [None, None]
    );
    let used = [
        (true, Is::AwayByUser),
        (true, Is::Open),
        (true, Is::Out),
        (true, Is::Away),
        (false, Is::Away),
    ];
    assert_eq!(moves(&used), [None, None, TUCK, None, SHOW]);
}

#[test]
fn a_peek_does_not_make_it_forget_and_what_the_user_does_is_left_alone() {
    let peeked = [
        (true, Is::Out),
        (true, Is::Away),
        (true, Is::Peeking),
        (false, Is::Peeking),
    ];
    assert_eq!(moves(&peeked), [TUCK, None, None, SHOW]);
    let brought_out = [
        (true, Is::Out),
        (true, Is::Away),
        (true, Is::Out),
        (false, Is::Out),
    ];
    assert_eq!(moves(&brought_out), [TUCK, None, None, None]);
    let tucked_again = [
        (true, Is::Peeking),
        (true, Is::AwayByUser),
        (false, Is::AwayByUser),
    ];
    assert_eq!(moves(&tucked_again), [None, None, None]);
}
