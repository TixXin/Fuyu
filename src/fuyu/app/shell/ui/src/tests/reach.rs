use app_kit::text::Span;
use app_shell_core::arbiter::notices::{Mode, Notices, Route};
use gpui::{Role, TestAppContext, accesskit};

use super::{Bench, bench, notice, question_like};
use crate::{Deed, Face, Island, LineEntry};

fn serial(bench: &mut Bench<'_>) -> u64 {
    bench.ask(|island, _, _| island.banner_serial())
}

fn has_clickable_button(bench: &mut Bench<'_>, label: &str) -> bool {
    bench.nodes().into_iter().any(|node| {
        node.role() == Role::Button
            && node.label() == Some(label)
            && node.supports_action(accesskit::Action::Click)
    })
}

#[gpui::test]
fn reader_open_opens_the_island_even_when_a_line_covers_the_bar(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| {
        island.set_lines(
            vec![LineEntry {
                key: "song".into(),
                plugin: "music".into(),
                name: "Music".into(),
                spans: vec![Span::new("Playing")],
                ..LineEntry::default()
            }],
            cx,
        );
    });
    bench.wait(500);
    assert_eq!(bench.face(), Face::Bar);
    assert!(has_clickable_button(&mut bench, "展开浮屿"));
    let open = Island::accessible_open(bench.island.downgrade());
    bench.cx.update(|window, cx| open(None, window, cx));
    bench.wait(500);
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.host.line_pressed.borrow().is_empty());
}

#[gpui::test]
fn reader_open_banner_opens_matching_card_and_ignores_stale_or_hidden_actions(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut card = notice("b", "alert");
    card.banner.revision = 1;
    card.banner.has_view = true;
    card.banner.body.clear();
    bench.ask(|island, window, cx| {
        island.notify_user(card.clone(), window, cx);
    });
    bench.wait(500);
    assert_eq!(bench.face(), Face::Card);
    assert!(has_clickable_button(&mut bench, "title alert"));
    bench.deeds();
    let stale_serial = serial(&mut bench);
    let stale = Island::accessible_open_banner(
        bench.island.downgrade(),
        "b".into(),
        "alert".into(),
        1,
        stale_serial,
    );

    card.banner.revision = 2;
    bench.ask(|island, window, cx| {
        island.notify_user(card, window, cx);
    });
    bench.wait(500);
    bench.cx.update(|window, cx| stale(None, window, cx));
    bench.wait(100);
    assert_eq!(bench.face(), Face::Card);

    let current = Island::accessible_open_banner(
        bench.island.downgrade(),
        "b".into(),
        "alert".into(),
        2,
        serial(&mut bench),
    );
    bench.ask(|island, _, _| island.set_hidden(true));
    bench.cx.update(|window, cx| current(None, window, cx));
    assert_eq!(bench.face(), Face::Card);

    bench.ask(|island, _, _| island.set_hidden(false));
    bench.cx.update(|window, cx| current(None, window, cx));
    bench.wait(500);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("b"));
    assert!(
        !bench
            .deeds()
            .iter()
            .any(|deed| matches!(deed, Deed::BannerPressed { action, .. } if action == "go"))
    );
}

#[gpui::test]
fn reader_pull_tag_opens_the_hanging_tag_card(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        let route = Route {
            mode: Some(Mode::Tag),
            ..Route::default()
        };
        island.configure_notices(
            Notices {
                routes: [("b#tag-one".to_owned(), route)].into(),
                ..Notices::default()
            },
            Default::default(),
            window,
            cx,
        );
        island.notify_user(question_like("b", "tag-one"), window, cx);
    });
    bench.wait(500);
    assert_eq!(bench.face(), Face::Bar);
    assert!(
        bench.nodes().into_iter().any(|node| {
            node.role() == Role::Button
                && node.label().is_some_and(|label| label.contains("title tag-one"))
                && node.supports_action(accesskit::Action::Click)
        })
    );
    let pull = Island::accessible_pull_tag(
        bench.island.downgrade(),
        ("b".to_owned(), "tag-one".to_owned()),
    );
    bench.cx.update(|window, cx| pull(None, window, cx));
    bench.wait(500);
    assert_eq!(bench.face(), Face::Card);
    assert!(bench.shows("go tag-one"));
}
