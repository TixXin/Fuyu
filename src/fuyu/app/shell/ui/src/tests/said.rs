use std::time::Duration;

use app_kit::toast::Toast;
use app_shell_core::{
    arbiter::{
        banner::{Button, Closed},
        desk::Reply,
    },
    open::session::OpenedBy,
    settings::TuckSettings,
};
use gpui::{TestAppContext, point, px};

use super::{
    Bench,
    banner::{YES, answers, approval, key},
    bench, bench_with, notice,
    tuck::tucking,
};
use crate::{Deed, Face, Island};

const WORDS: &str = "once more";
const STAY: u64 = 1_500;

fn say(bench: &mut Bench<'_>) {
    let toast = Toast::new("again", WORDS).stay(Duration::from_millis(STAY));
    bench.ask(|island, window, cx| island.say(toast, window, cx));
}

fn hears(bench: &mut Bench<'_>) -> bool {
    bench
        .nodes()
        .iter()
        .any(|node| node.label().map(str::trim) == Some(WORDS))
}

fn answer(bench: &mut Bench<'_>) -> Option<String> {
    let nodes = bench.nodes();
    let field = nodes
        .iter()
        .find(|node| node.label() == Some("other answer"))?;
    field.value().map(str::to_owned)
}

#[gpui::test]
fn a_word_leaves_the_card_the_user_types_in_as_it_is(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.unfold(OpenedBy::Click, window, cx);
        island.notify_user(approval("form"), window, cx);
    });
    bench.wait(1_000);
    bench.wait(1_000);
    let mut pages = 0;
    while bench.ask(|island, _, cx| island.page_card(cx)) {
        bench.wait(100);
        pages += 1;
        assert!(pages < 20);
    }
    assert!(pages > 1);
    bench.wait(1_000);
    bench.press("other answer");
    bench.keys("a b");
    assert_eq!(answer(&mut bench).as_deref(), Some("ab"));
    let at = bench.sides("other answer");
    let focus = bench.cx.update(|window, cx| window.focused(cx));
    bench.host.read.take();
    bench.host.keys.take();

    say(&mut bench);
    bench.wait(100);
    assert!(hears(&mut bench));
    bench.keys("c");
    assert_eq!(answer(&mut bench).as_deref(), Some("abc"));
    bench.wait(STAY);
    assert!(!hears(&mut bench));
    bench.keys("d");
    assert_eq!(answer(&mut bench).as_deref(), Some("abcd"));

    assert_eq!(bench.sides("other answer"), at);
    assert_eq!(bench.cx.update(|window, cx| window.focused(cx)), focus);
    assert_eq!(bench.host.read.take(), []);
    assert!(bench.host.keys.take().is_empty());
    assert!(key(&mut bench, YES));
    assert_eq!(answers(&bench), ["allow"]);
}

#[gpui::test]
fn a_word_leaves_the_card_that_was_asked_for_in_front(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.notify_user(approval("older"), window, cx);
        island.notify_user(approval("newer"), window, cx);
        island.bring_up("a", "newer", window, cx);
    });
    bench.wait(1_000);
    let front = |bench: &mut Bench<'_>| {
        bench.ask(|island, _, _| island.desk().banners().shown().map(|one| one.id.clone()))
    };
    assert_eq!(front(&mut bench).as_deref(), Some("newer"));
    say(&mut bench);
    bench.wait(100);
    assert!(hears(&mut bench) && bench.shows("title newer "));
    bench.wait(STAY);
    bench.wait(1_000);
    assert!(!hears(&mut bench));
    assert_eq!(front(&mut bench).as_deref(), Some("newer"));
}

type Before = fn(&mut Island, &mut gpui::Window, &mut gpui::Context<Island>);

#[gpui::test]
fn a_word_comes_out_of_a_closed_quiet_tucked_or_hidden_island(cx: &mut TestAppContext) {
    let befores: [(Before, Face); 4] = [
        (|_, _, _| {}, Face::Bar),
        (|island, window, cx| island.set_quiet(true, window, cx), Face::Bar),
        (|island, window, cx| island.tuck_away(window, cx), Face::Strip),
        (|island, window, cx| island.show(false, window, cx), Face::Bar),
    ];
    for (before, face) in befores {
        let mut bench = bench(cx);
        bench.ask(before);
        bench.wait(1_000);
        assert_eq!(bench.face(), face);
        say(&mut bench);
        bench.wait(500);
        assert_eq!(bench.face(), Face::Card);
        assert!(hears(&mut bench));
        bench.wait(STAY);
        bench.wait(1_000);
        assert_eq!(bench.face(), face);
        assert!(!hears(&mut bench));
        assert_eq!(bench.deeds(), [], "no plugin hears of it");
    }
}

#[gpui::test]
fn a_hidden_island_stays_hidden_after_a_word(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.show(false, window, cx));
    say(&mut bench);
    assert!(bench.ask(|island, _, _| island.is_hidden()));
    bench.wait(STAY);
    assert!(bench.ask(|island, _, _| island.is_hidden()));
}

#[gpui::test]
fn a_word_can_be_closed_as_often_as_one_likes(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    for _ in 0..5 {
        say(&mut bench);
        bench.wait(500);
        assert!(hears(&mut bench));
        bench.press("知道了");
        bench.wait(1_000);
        assert_eq!(bench.face(), Face::Bar);
    }
    assert_eq!(bench.deeds(), []);
}

#[gpui::test]
fn a_message_that_comes_meanwhile_is_shown_below_the_word(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    say(&mut bench);
    bench.wait(500);
    let reply = bench.ask(|island, window, cx| island.notify_user(notice("a", "1"), window, cx));
    assert_eq!(reply, Reply::Shown);
    bench.wait(500);
    assert!(hears(&mut bench) && bench.shows("go 1"));
    bench.press("go 1");
    let closed = |deed: &Deed| matches!(deed, Deed::BannerClosed { why: Closed::Acted, .. });
    assert!(bench.deeds().iter().any(closed));
}

#[gpui::test]
fn a_click_on_the_word_does_not_answer_the_card_below(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut asked = notice("a", "1");
    let below = "a button under the word";
    asked.banner.buttons.push(Button {
        action: "under".to_owned(),
        label: below.to_owned(),
        ..Button::default()
    });
    bench.ask(|island, window, cx| island.notify_user(asked, window, cx));
    bench.wait(1_000);
    bench.deeds();
    say(&mut bench);
    bench.wait(100);
    let word = bench.sides(WORDS).expect("the word is there");
    let button = bench.sides(below).expect("the button is there");
    let (x, y) = ((word.0 + word.2) / 2.0, (word.1 + word.3) / 2.0);
    assert!(
        button.0 < x && x < button.2 && button.1 < y && y < button.3,
        "{word:?} lies over {button:?}"
    );
    let middle = point(px(x as f32), px(y as f32));
    bench.click(middle);
    assert_eq!(bench.deeds(), []);
    bench.wait(STAY);
    bench.click(middle);
    let pressed = |deed: &Deed| matches!(deed, Deed::BannerPressed { .. });
    assert!(bench.deeds().iter().any(pressed));
}

#[gpui::test]
fn a_hidden_island_that_is_shown_again_has_forgotten_the_word(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.show(false, window, cx));
    say(&mut bench);
    bench.wait(500);
    assert!(hears(&mut bench));
    bench.ask(|island, window, cx| {
        island.unsay(window, cx);
        island.show(true, window, cx);
    });
    assert!(!hears(&mut bench));
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_message_that_is_held_back_is_not_seen_while_the_word_leaves(cx: &mut TestAppContext) {
    let quiet = TuckSettings {
        shows_messages: false,
        ..TuckSettings::default()
    };
    let mut bench = bench_with(cx, tucking(quiet));
    bench.ask(|island, window, cx| island.tuck_away(window, cx));
    bench.wait(1_000);
    bench.ask(|island, window, cx| island.notify_user(notice("a", "1"), window, cx));
    say(&mut bench);
    bench.wait(500);
    assert!(hears(&mut bench) && !bench.shows("go 1"));
    bench.wait(STAY - 500);
    assert_eq!(bench.face(), Face::Strip);
    assert!(hears(&mut bench) && !bench.shows("go 1"));
    bench.wait(1_000);
    assert!(!hears(&mut bench) && !bench.shows("go 1"));
}
