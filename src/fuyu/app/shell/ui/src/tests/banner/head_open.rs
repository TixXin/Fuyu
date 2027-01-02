use app_shell_core::{
    arbiter::{
        attention::Cause,
        banner::{Closed, USUAL_MS},
        notices::Notices,
    },
    open::{collapse::CollapseMode, session::OpenedBy},
    pages::size::PanelSize,
};
use app_shell_native::Fullscreen;
use gpui::TestAppContext;

use super::{YES, answers, approval, asking, bench, closed, key, notice, shown};
use crate::{
    Face, Notice, Standing,
    tests::{bench_with, page},
};

fn deputy_notice(plugin: &str, id: &str, head: &str) -> Notice {
    Notice {
        head: Some(head.to_owned().into()),
        ..notice(plugin, id)
    }
}

#[gpui::test]
fn open_head_page_with_body_hides_only_its_deputys_plain_reminder_and_restores_on_page_switch(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    assert!(bench.shows("inside a"));

    bench.ask(|island, window, cx| {
        island.notify_user(deputy_notice("@sub/part", "r1", "a"), window, cx);
    });
    bench.wait(300);
    assert_eq!(bench.face(), Face::Panel);
    assert!(!bench.shows("title r1") && !bench.shows("go r1"));

    bench.ask(|island, window, cx| island.go("b", window, cx));
    bench.wait(300);
    assert!(bench.shows("title r1") && bench.shows("go r1"));

    bench.ask(|island, window, cx| island.go("a", window, cx));
    bench.wait(300);
    assert!(!bench.shows("title r1") && !bench.shows("go r1"));

    bench.ask(|island, window, cx| {
        island.withdraw("@sub/part", "r1", window, cx);
        island.notify_user(deputy_notice("@other/part", "r2", "c"), window, cx);
    });
    bench.wait(300);
    assert!(bench.shows("title r2") && bench.shows("go r2"));
}

#[gpui::test]
fn loading_unrendered_or_failed_head_page_still_shows_deputy_reminder(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    for (standing, id) in [(Standing::Starting, "s1"), (Standing::Stuck, "s2")] {
        let mut entry = page("a");
        entry.standing = standing;
        bench.ask(|island, window, cx| {
            island.set_pages(vec![entry, page("b")], cx);
            island.unfold(OpenedBy::Click, window, cx);
            island.notify_user(deputy_notice("@sub/part", id, "a"), window, cx);
        });
        bench.wait(500);
        let title = format!("title {id}");
        let go = format!("go {id}");
        assert!(bench.shows(&title) && bench.shows(&go));
        bench.ask(|island, window, cx| island.withdraw("@sub/part", id, window, cx));
    }

    bench.host.drawn_pages.borrow_mut().remove("a");
    bench.host.missing_body.borrow_mut().insert("a".into());
    bench.ask(|island, window, cx| {
        island.set_pages(vec![page("a"), page("b")], cx);
        island.unfold(OpenedBy::Click, window, cx);
        island.notify_user(deputy_notice("@sub/part", "s3", "a"), window, cx);
    });
    bench.wait(500);
    assert!(bench.shows("title s3") && bench.shows("go s3"));

    bench.host.missing_body.borrow_mut().remove("a");
    bench.redraw();
    bench.redraw();
    assert!(bench.shows("inside a"));
    assert!(!bench.shows("title s3"));
}

#[gpui::test]
fn unsealed_approval_from_deputy_is_never_hidden_by_open_head_page(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    assert!(bench.shows("inside a"));

    let mut card = approval("ask1");
    card.banner.plugin = "@sub/part".to_owned();
    card.banner.sealed = false;
    card.head = Some("a".into());
    bench.ask(|island, window, cx| island.notify_user(card, window, cx));
    bench.wait(1_000);
    assert!(bench.shows("title ask1") && bench.shows("allow") && bench.shows("deny"));
    assert!(key(&mut bench, YES));
    assert_eq!(answers(&bench), ["allow"]);
}

#[gpui::test]
fn closing_a_tall_blocking_card_shows_queued_deputy_reminder_without_leaving_ghost(
    cx: &mut TestAppContext,
) {
    let mut settings = crate::tests::plain();
    settings
        .page_sizes
        .insert("a".into(), PanelSize { width: 480.0, height: 240.0 });
    let mut bench = bench_with(cx, settings);
    bench.host.missing_body.borrow_mut().insert("a".into());
    let mut tall = asking("long");
    tall.banner.cause = Cause::NeedsAnswer;
    let queued = deputy_notice("@sub/part", "after", "a");

    bench.ask(|island, window, cx| {
        island.unfold(OpenedBy::Click, window, cx);
        island.notify_user(tall, window, cx);
        island.notify_user(queued, window, cx);
    });
    bench.wait(1_000);
    assert!(bench.shows("title long") && !bench.shows("inside a"));
    bench.deeds();

    bench.press("go long");
    assert_eq!(
        bench.deeds(),
        [
            crate::Deed::BannerPressed {
                plugin: "a".to_owned(),
                id: "long".to_owned(),
                action: "go".to_owned(),
            },
            closed("a", "long", Closed::Acted),
            shown("@sub/part", "after"),
        ]
    );
    bench.redraw();
    assert!(!bench.shows("title long") && !bench.shows("go long"));
    assert!(bench.shows("title after") && bench.shows("go after"));

    bench.host.missing_body.borrow_mut().remove("a");
    bench.ask(|island, window, cx| island.withdraw("@sub/part", "after", window, cx));
    bench.redraw();
    assert!(bench.shows("inside a"));

    let mut second_tall = asking("long2");
    second_tall.banner.cause = Cause::NeedsAnswer;
    bench.ask(|island, window, cx| {
        island.notify_user(second_tall, window, cx);
        island.notify_user(deputy_notice("@sub/part", "after2", "a"), window, cx);
    });
    bench.wait(1_000);
    assert!(bench.shows("title long2") && !bench.shows("inside a"));
    bench.press("go long2");
    bench.redraw();
    assert!(!bench.shows("title long2") && !bench.shows("title after2"));
    assert!(bench.shows("inside a"));
}

#[gpui::test]
fn panel_behind_windows_or_under_fullscreen_does_not_suppress_or_lose_missed_reminder(
    cx: &mut TestAppContext,
) {
    let mut settings = crate::tests::plain();
    settings.collapse = CollapseMode::Manual;
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, window, cx| {
        island.configure_notices(
            Notices {
                missed: true,
                ..Notices::default()
            },
            Default::default(),
            window,
            cx,
        );
        island.unfold(OpenedBy::Click, window, cx);
    });
    bench.wait(1_000);
    assert!(bench.shows("inside a"));

    bench.ask(|island, window, cx| {
        island.go_behind("Ctrl+Alt+L", window, cx);
    });
    bench.wait(3_000);
    bench.ask(|island, window, cx| {
        island.notify_user(deputy_notice("@sub/part", "bg1", "a"), window, cx);
    });
    bench.wait(300);
    assert!(bench.shows("title bg1"));
    bench.wait(USUAL_MS as u64 + 100);
    assert!(bench.ask(|island, _, _| island.has_missed()));

    let mut fullscreen_bench = bench_with(cx, {
        let mut settings = crate::tests::plain();
        settings.collapse = CollapseMode::Manual;
        settings.scenes.tucks_in.clear();
        settings.scenes.quiet_in_fullscreen = false;
        settings
    });
    fullscreen_bench.ask(|island, window, cx| {
        island.configure_notices(
            Notices {
                missed: true,
                ..Notices::default()
            },
            Default::default(),
            window,
            cx,
        );
        island.unfold(OpenedBy::Click, window, cx);
    });
    fullscreen_bench.wait(1_000);
    fullscreen_bench.ask(|island, window, cx| {
        island.fullscreen = Fullscreen {
            somewhere: true,
            here: true,
        };
        island.look_around(None, window, cx);
        island.notify_user(deputy_notice("@sub/part", "fs1", "a"), window, cx);
    });
    assert!(fullscreen_bench.ask(|island, _, _| island.is_open()));
    fullscreen_bench.wait(300);
    assert!(fullscreen_bench.shows("title fs1"));
    fullscreen_bench.wait(USUAL_MS as u64 + 100);
    assert!(fullscreen_bench.ask(|island, _, _| island.has_missed()));
}
