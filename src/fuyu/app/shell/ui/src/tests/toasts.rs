use app_shell_core::{
    arbiter::{
        attention::Cause,
        banner::{Banner, Button, Closed},
        desk::Reply,
        lane::Lane,
        outlet::Errand,
    },
    open::scenes::When,
    settings::IslandSettings,
};
use app_shell_native::Fullscreen;
use gpui::TestAppContext;

use super::{Bench, bench, bench_with, notice, page};
use crate::{Deed, Face, Notice, PageEntry};

fn waiting(id: &str) -> Notice {
    let made = notice("a", id);
    Notice {
        banner: Banner {
            lane: Lane::NeedsYou,
            cause: Cause::Timer,
            ..made.banner
        },
        ..made
    }
}

fn show(bench: &mut Bench<'_>, on: bool) {
    bench.ask(|island, window, cx| island.show(on, window, cx));
    bench.wait(1_000);
}

fn put(bench: &mut Bench<'_>, notice: Notice) -> Reply {
    bench.ask(|island, window, cx| island.notify_user(notice, window, cx))
}

fn closed(id: &str, why: Closed) -> Deed {
    let (plugin, id) = ("a".to_owned(), id.to_owned());
    Deed::BannerClosed { plugin, id, why }
}

fn taken_back(id: &str) -> Deed {
    let (plugin, id) = ("a".to_owned(), id.to_owned());
    Deed::Toast(Errand::Close { plugin, id })
}

fn sent(deeds: &[Deed]) -> Vec<String> {
    let shown = deeds.iter().filter_map(|deed| match deed {
        Deed::Toast(Errand::Show(banner)) => Some(banner.id.clone()),
        _ => None,
    });
    shown.collect()
}

fn fill(bench: &mut Bench<'_>, on: bool) {
    bench.ask(|island, window, cx| {
        island.fullscreen = Fullscreen {
            somewhere: on,
            here: on,
        };
        island.look_around(None, window, cx);
    });
    bench.wait(1_000);
}

fn careful(id: &str) -> Notice {
    let mut careful = waiting(id);
    careful.banner.buttons.push(Button {
        action: "drop".to_owned(),
        label: "drop".to_owned(),
        danger: true,
        ..Button::default()
    });
    careful
}

#[gpui::test]
fn a_reminder_while_the_island_is_off_goes_out_and_comes_back_with_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    show(&mut bench, false);
    assert_eq!(put(&mut bench, waiting("1")), Reply::Queued { ahead: 0 });
    let deeds = bench.deeds();
    assert_eq!((sent(&deeds), deeds.len()), (vec!["1".to_owned()], 1));
    assert_eq!(bench.face(), Face::Bar);
    show(&mut bench, true);
    let deeds = bench.deeds();
    assert!(deeds.contains(&taken_back("1")) && sent(&deeds).is_empty());
    assert_eq!(bench.face(), Face::Card);
    show(&mut bench, false);
    assert!(sent(&bench.deeds()).is_empty());
}

#[gpui::test]
fn a_button_outside_the_island_is_the_same_as_the_one_on_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    show(&mut bench, false);
    put(&mut bench, waiting("1"));
    bench.deeds();
    bench.ask(|island, window, cx| {
        island.toast_pressed("a", "1", Some("other"), window, cx);
        island.toast_pressed("a", "9", Some("go"), window, cx);
    });
    assert_eq!(bench.deeds(), []);
    bench.ask(|island, window, cx| {
        island.toast_pressed("a", "1", Some("go"), window, cx);
        island.toast_pressed("a", "1", Some("go"), window, cx);
    });
    let pressed = Deed::BannerPressed {
        plugin: "a".to_owned(),
        id: "1".to_owned(),
        action: "go".to_owned(),
    };
    assert_eq!(
        bench.deeds(),
        [pressed, closed("1", Closed::Acted), taken_back("1")]
    );
}

#[gpui::test]
fn pressing_its_words_opens_it_and_keeps_what_only_the_island_can_answer(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    show(&mut bench, false);
    put(&mut bench, waiting("1"));
    put(&mut bench, careful("2"));
    bench.deeds();
    bench.ask(|island, window, cx| {
        island.toast_pressed("a", "2", Some("drop"), window, cx);
    });
    assert_eq!(bench.deeds(), []);
    let opened = |id: &str| Deed::ToastOpened {
        plugin: "a".to_owned(),
        id: id.to_owned(),
    };
    bench.ask(|island, window, cx| island.toast_pressed("a", "1", None, window, cx));
    assert_eq!(
        bench.deeds(),
        [opened("1"), closed("1", Closed::Acted), taken_back("1")]
    );
    bench.ask(|island, window, cx| island.toast_pressed("a", "2", None, window, cx));
    assert_eq!(bench.deeds(), [opened("2")]);
    show(&mut bench, true);
    assert!(bench.shows("go 2"));
}

#[gpui::test]
fn a_waiting_toast_can_fall_back_to_the_page_but_cannot_replay_a_withdrawn_action(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    show(&mut bench, false);
    let mut card = careful("one");
    card.banner.revision = 4;
    card.on = "drop".into();
    put(&mut bench, card);
    bench.deeds();
    bench.ask(|island, window, cx| island.toast_pressed("a", "one", None, window, cx));
    assert_eq!(bench.deeds(), [Deed::ToastOpened { plugin: "a".into(), id: "one".into() }]);
    bench.ask(|island, window, cx| island.withdraw("a", "one", window, cx));
    assert!(bench.deeds().contains(&closed("one", Closed::Withdrawn)));
    bench.ask(|island, window, cx| {
        island.toast_pressed("a", "one", None, window, cx);
        island.toast_pressed("a", "one", Some("go"), window, cx);
    });
    assert!(bench.deeds().is_empty());
}

#[gpui::test]
fn it_opens_on_the_page_of_the_one_that_reminded(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.open_page_of("b", window, cx));
    assert_eq!(bench.active().as_deref(), Some("b"));
    bench.ask(|island, window, cx| island.open_page_of("nobody", window, cx));
    assert_eq!(
        (bench.face(), bench.active()),
        (Face::Panel, Some("b".into()))
    );
}

#[gpui::test]
fn a_hidden_page_opens_for_its_own_reminder_when_there_is_no_better_one(cx: &mut TestAppContext) {
    let mut settings = IslandSettings::default();
    settings.layout.hidden = vec!["b".into(), "more".into()];
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, window, cx| island.open_page_of("b", window, cx));
    assert_eq!(bench.active().as_deref(), Some("b"));
    bench.ask(|island, _, cx| {
        let more = PageEntry {
            plugin: "a".into(),
            ..page("more")
        };
        island.set_pages(vec![more, page("a"), page("b")], cx);
    });
    bench.ask(|island, window, cx| island.open_page_of("a", window, cx));
    assert_eq!(bench.active().as_deref(), Some("a"));
}

#[gpui::test]
fn closing_up_for_the_goodbye_answers_nothing(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut asked = waiting("1");
    asked.banner.cause = Cause::NeedsAnswer;
    asked.banner.sealed = true;
    put(&mut bench, asked);
    put(&mut bench, waiting("2"));
    bench.deeds();
    bench.ask(|island, window, cx| island.close_up(window, cx));
    bench.wait(1_000);
    assert_eq!(bench.deeds(), []);
}

#[gpui::test]
fn a_question_goes_back_when_there_is_no_island_to_answer_on(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut asked = waiting("1");
    asked.banner.cause = Cause::NeedsAnswer;
    asked.banner.sealed = true;
    assert_eq!(put(&mut bench, asked.clone()), Reply::Shown);
    bench.deeds();
    show(&mut bench, false);
    assert_eq!(bench.deeds(), [closed("1", Closed::HandedBack)]);
    assert_eq!(put(&mut bench, asked), Reply::Nowhere);
    assert!(sent(&bench.deeds()).is_empty());
}

#[gpui::test]
fn what_quiet_held_back_is_sent_when_it_ends(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    show(&mut bench, false);
    bench.ask(|island, window, cx| island.set_quiet(true, window, cx));
    for id in ["1", "2", "3", "4", "5"] {
        assert!(matches!(put(&mut bench, waiting(id)), Reply::Queued { .. }));
    }
    assert!(sent(&bench.deeds()).is_empty());
    bench.ask(|island, window, cx| island.set_quiet(false, window, cx));
    let deeds = bench.deeds();
    assert_eq!(sent(&deeds), ["4", "5"]);
    let titles = ["1", "2", "3"].map(|id| format!("title {id}")).to_vec();
    assert!(deeds.contains(&Deed::Toast(Errand::More { count: 3, titles })));
}

#[gpui::test]
fn a_summary_clicked_while_it_is_quiet_is_not_the_last_one(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    show(&mut bench, false);
    let quiet = |bench: &mut Bench<'_>, on| {
        bench.ask(|island, window, cx| island.set_quiet(on, window, cx));
    };
    quiet(&mut bench, true);
    for id in ["1", "2", "3", "4", "5"] {
        put(&mut bench, waiting(id));
    }
    let mut summaries = 0;
    for _ in 0..2 {
        quiet(&mut bench, false);
        let is_more = |deed: &Deed| matches!(deed, Deed::Toast(Errand::More { count: 3, .. }));
        summaries += bench.deeds().iter().filter(|deed| is_more(deed)).count();
        quiet(&mut bench, true);
        bench.ask(|island, _, _| island.more_pressed());
    }
    assert_eq!(summaries, 2);
}

#[gpui::test]
fn full_screen_sends_it_out_or_holds_it_as_the_user_chose(cx: &mut TestAppContext) {
    let mut settings = IslandSettings::default();
    settings.scenes.choose(When::Scenes);
    settings.scenes.quiet_in_fullscreen = false;
    let mut bench = bench_with(cx, settings.clone());
    fill(&mut bench, true);
    put(&mut bench, waiting("1"));
    assert_eq!(sent(&bench.deeds()), ["1"]);
    fill(&mut bench, false);
    assert!(bench.deeds().contains(&taken_back("1")));
    assert_eq!(bench.face(), Face::Card);

    settings.scenes.quiet_in_fullscreen = true;
    bench.ask(|island, window, cx| {
        island.withdraw("a", "1", window, cx);
        island.set_settings(settings, cx);
    });
    fill(&mut bench, true);
    put(&mut bench, waiting("2"));
    assert!(sent(&bench.deeds()).is_empty());
    fill(&mut bench, false);
    assert!(sent(&bench.deeds()).is_empty());
    assert_eq!(bench.face(), Face::Card);
}

#[gpui::test]
fn the_ones_over_the_limit_go_out_later_without_an_island(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    show(&mut bench, false);
    let mut again = waiting("1");
    again.banner.cause = Cause::Plugin;
    let mut out = 0;
    for turn in 0..21 {
        again.banner.body = format!("words {turn}");
        put(&mut bench, again.clone());
        out += sent(&bench.deeds()).len();
    }
    assert_eq!(out, 20);
    bench.wait(61_000);
    assert_eq!(sent(&bench.deeds()), ["1"]);
}

#[gpui::test]
fn opening_it_over_a_full_screen_program_shows_what_waits(cx: &mut TestAppContext) {
    let mut settings = IslandSettings::default();
    settings.scenes.choose(When::Scenes);
    settings.scenes.quiet_in_fullscreen = false;
    let mut bench = bench_with(cx, settings);
    fill(&mut bench, true);
    put(&mut bench, careful("2"));
    assert_eq!(sent(&bench.deeds()), ["2"]);
    bench.ask(|island, window, cx| {
        island.toast_pressed("a", "2", None, window, cx);
        island.open_page_of("a", window, cx);
    });
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.shows("go 2"));
    assert!(bench.deeds().contains(&taken_back("2")));
    put(&mut bench, waiting("4"));
    assert!(sent(&bench.deeds()).is_empty());

    bench.ask(|island, window, cx| island.fold(window, cx));
    bench.wait(1_000);
    let deeds = bench.deeds();
    let is_back = |deed: &Deed| matches!(deed, Deed::Toast(Errand::PutBack(one)) if one.id == "2");
    assert_eq!(sent(&deeds), ["4"]);
    assert_eq!(deeds.iter().filter(|deed| is_back(deed)).count(), 1);
    put(&mut bench, waiting("3"));
    assert_eq!(sent(&bench.deeds()), ["3"]);
}

#[gpui::test]
fn a_click_brings_up_the_card_of_that_reminder_and_not_of_the_oldest(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    for lane in [Lane::NeedsYou, Lane::Ongoing] {
        show(&mut bench, false);
        let mut clicked = careful("2");
        clicked.banner.lane = lane;
        put(&mut bench, waiting("1"));
        put(&mut bench, clicked);
        bench.ask(|island, window, cx| {
            island.toast_shown("a", "2");
            island.toast_pressed("a", "2", None, window, cx);
        });
        show(&mut bench, true);
        assert!(bench.shows("go 2"), "{lane:?}");
        bench.ask(|island, window, cx| island.withdraw("a", "2", window, cx));
        bench.wait(1_000);
        assert!(bench.shows("go 1"));
        bench.ask(|island, window, cx| island.withdraw("a", "1", window, cx));
        bench.wait(1_000);
    }
}

#[gpui::test]
fn a_toast_and_a_banner_deliver_the_same_action_even_after_leaving_the_queue(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    let mut on_island = waiting("1");
    on_island.on = "open-item".to_owned();
    put(&mut bench, on_island);
    bench.deeds();
    bench.ask(|island, window, cx| island.open_banner("a", "1", window, cx));
    let from_card = answers(&bench.deeds());

    show(&mut bench, false);
    let mut on_toast = waiting("2");
    on_toast.on = "open-item".to_owned();
    put(&mut bench, on_toast);
    bench.deeds();
    bench.ask(|island, window, cx| island.toast_pressed("a", "2", None, window, cx));
    let deeds = bench.deeds();
    assert_eq!(answers(&deeds), from_card);
    assert_eq!(answers(&deeds), ["open-item"]);
    assert!(deeds.contains(&closed("2", Closed::Acted)) && deeds.contains(&taken_back("2")));

    let mut late = waiting("3");
    late.on = "open-late".to_owned();
    put(&mut bench, late);
    bench.ask(|island, window, cx| island.withdraw("a", "3", window, cx));
    assert!(bench.ask(|island, _, _| island.desk().banners().banner("a", "3").is_none()));
    bench.deeds();
    bench.ask(|island, window, cx| {
        island.toast_pressed("a", "3", None, window, cx);
        island.toast_pressed("a", "gone", None, window, cx);
    });
    assert_eq!(
        bench.deeds(),
        [
            Deed::BannerPressed {
                plugin: "a".to_owned(),
                id: "3".to_owned(),
                action: "open-late".to_owned(),
            },
            Deed::ToastOpened {
                plugin: "a".to_owned(),
                id: "gone".to_owned(),
            },
        ]
    );
}

fn answers(deeds: &[Deed]) -> Vec<String> {
    deeds
        .iter()
        .filter_map(|deed| match deed {
            Deed::BannerPressed { action, .. } => Some(action.clone()),
            _ => None,
        })
        .collect()
}
