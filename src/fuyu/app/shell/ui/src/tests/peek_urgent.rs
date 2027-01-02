use app_kit::{Tone, button::ButtonStyle, icon::IconSource};
use app_shell_core::{
    arbiter::{
        attention::Demotion,
        lane::Lane,
        notices::{Mode, Notices, Route},
    },
    open::collapse::Trigger,
    settings::IslandSettings,
};
use gpui::TestAppContext;

use super::{AWAY, BAR, Bench, bench_with, notice, question_like};
use crate::{Face, HoverButton, HoverEntry};

fn preview_settings() -> IslandSettings {
    IslandSettings {
        trigger: Trigger::Preview,
        ..crate::tests::plain()
    }
}

fn card(plugin: &'static str, title: &'static str, body: &'static str) -> HoverEntry {
    HoverEntry {
        key: format!("{plugin}#card").into(),
        plugin: plugin.into(),
        title: title.into(),
        body: body.into(),
        icon: Some(IconSource::Name("bell".into())),
        tone: Tone::Accent,
        lane: Lane::Ongoing,
        page: Some(plugin.into()),
        ..HoverEntry::default()
    }
}

fn urgent_card(
    plugin: &'static str,
    title: &'static str,
    body: &'static str,
    urgent_ms: f64,
) -> HoverEntry {
    HoverEntry {
        lane: Lane::NeedsYou,
        urgent_ms: Some(urgent_ms),
        ..card(plugin, title, body)
    }
}

fn button(action: &'static str, label: &'static str, busy: bool, disabled: bool) -> HoverButton {
    HoverButton {
        action: action.to_owned(),
        label: label.into(),
        name: label.into(),
        style: ButtonStyle::Primary,
        busy,
        disabled,
        ..HoverButton::default()
    }
}

fn open_peek(bench: &mut Bench<'_>) {
    bench.move_to(BAR);
    bench.wait(600);
    assert_eq!(bench.face(), Face::Peek);
}

#[gpui::test]
fn reposting_same_urgent_content_ten_times_or_receipt_updates_does_not_extend_its_time(
    cx: &mut TestAppContext,
) {
    let mut bench = bench_with(cx, preview_settings());
    let calm = card("a", "Calm", "steady");
    let first = HoverEntry {
        revision: 1,
        press_id: Some("hover/1/1".to_owned()),
        buttons: vec![button("allow", "允许", false, false)],
        ..urgent_card("b", "审批 1", "运行命令", 5_000.0)
    };
    bench.ask(|island, _, cx| island.set_hovers(vec![calm.clone(), first.clone()], cx));
    open_peek(&mut bench);
    assert!(bench.shows("b：审批 1"));

    for step in 1..=10 {
        bench.wait(400);
        let repost = HoverEntry {
            revision: 1 + step,
            press_id: Some(format!("hover/{}/{}", 1 + step, step)),
            urgent_ms: Some(30_000.0),
            buttons: vec![button(
                "allow",
                if step % 2 == 0 { "已排队 · 允许" } else { "等回执 · 允许" },
                step % 2 == 1,
                true,
            )],
            ..first.clone()
        };
        bench.ask(|island, _, cx| island.set_hovers(vec![calm.clone(), repost], cx));
    }
    assert!(bench.shows("b：审批 1"));

    bench.wait(600);
    assert!(bench.shows("a：Calm"), "same content reposts must not extend past 5s");

    let after_expiry = HoverEntry {
        revision: 99,
        press_id: Some("hover/99/1".to_owned()),
        urgent_ms: Some(120_000.0),
        buttons: vec![button("allow", "没排上 · 允许", false, false)],
        ..first
    };
    bench.ask(|island, _, cx| island.set_hovers(vec![calm, after_expiry], cx));
    bench.wait(200);
    assert!(bench.shows("a：Calm"), "expired urgent card must not revive on same content");
}

#[gpui::test]
fn new_urgent_content_on_the_same_card_starts_its_own_window(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, preview_settings());
    let calm = card("a", "Calm", "steady");
    let first = urgent_card("b", "审批 1", "任务一", 5_000.0);
    bench.ask(|island, _, cx| island.set_hovers(vec![calm.clone(), first], cx));
    open_peek(&mut bench);
    assert!(bench.shows("b：审批 1"));

    bench.wait(5_200);
    assert!(bench.shows("a：Calm"));

    let second = urgent_card("b", "审批 2", "任务二", 5_000.0);
    bench.ask(|island, _, cx| island.set_hovers(vec![calm.clone(), second], cx));
    bench.wait(200);
    assert!(bench.shows("b：审批 2"));

    bench.wait(3_000);
    assert!(bench.shows("b：审批 2"));

    let third = urgent_card("b", "审批 2", "任务三", 5_000.0);
    bench.ask(|island, _, cx| island.set_hovers(vec![calm, third], cx));
    bench.wait(3_500);
    assert!(bench.shows("b：审批 2"), "body change should restart the 5s window");

    bench.wait(1_800);
    assert!(bench.shows("a：Calm"));
}

#[gpui::test]
fn a_running_count_in_an_urgent_card_does_not_keep_it_in_front(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, preview_settings());
    let calm = card("a", "Calm", "steady");
    let bodies = ["还有 9 秒", "还有 8 秒", "还有 7 秒", "还有 6 秒", "还有 5 秒", "还有 4 秒"];
    bench.ask(|island, _, cx| {
        island.set_hovers(vec![calm.clone(), urgent_card("b", "会议", "还有 10 秒", 5_000.0)], cx);
    });
    open_peek(&mut bench);
    assert!(bench.shows("b：会议"));
    for body in bodies {
        bench.wait(900);
        bench.ask(|island, _, cx| island.set_hovers(vec![calm.clone(), urgent_card("b", "会议", body, 5_000.0)], cx));
    }
    bench.wait(200);
    assert!(bench.shows("a：Calm"));
}

#[gpui::test]
fn newer_urgent_card_leads_and_expired_or_hidden_cards_follow_normal_order(
    cx: &mut TestAppContext,
) {
    let mut bench = bench_with(cx, preview_settings());
    let first_a = urgent_card("a", "Alpha 1", "detail", 5_000.0);
    bench.ask(|island, _, cx| island.set_hovers(vec![first_a.clone()], cx));
    open_peek(&mut bench);
    assert!(bench.shows("a：Alpha 1"));

    bench.wait(1_500);
    let first_b = urgent_card("b", "Beta 1", "detail", 5_000.0);
    bench.ask(|island, _, cx| island.set_hovers(vec![first_a.clone(), first_b.clone()], cx));
    bench.wait(100);
    assert!(bench.shows("b：Beta 1"), "newer urgent card should lead when order is unset");

    let same_a = HoverEntry { revision: 5, ..first_a };
    bench.ask(|island, _, cx| island.set_hovers(vec![same_a, first_b.clone()], cx));
    bench.wait(100);
    assert!(bench.shows("b：Beta 1"), "reposting the same content must not jump ahead");

    let newer_a = urgent_card("a", "Alpha 2", "new detail", 5_000.0);
    bench.ask(|island, _, cx| island.set_hovers(vec![newer_a, first_b], cx));
    bench.wait(100);
    assert!(bench.shows("a：Alpha 2"), "genuinely new urgent content takes the lead");

    bench.move_to(AWAY);
    bench.wait(500);
    let mut notices = Notices::default();
    notices.wishes.order = vec!["a".to_owned(), "b".to_owned()];
    bench.ask(|island, window, cx| island.configure_notices(notices, Default::default(), window, cx));
    let calm_a = card("a", "Calm A", "normal");
    let urgent_b = urgent_card("b", "Urgent B", "now", 5_000.0);
    bench.ask(|island, _, cx| island.set_hovers(vec![calm_a, urgent_b], cx));
    open_peek(&mut bench);
    assert!(bench.shows("b：Urgent B"));

    bench.wait(5_500);
    assert!(bench.shows("a：Calm A"), "expired urgent card should fall back to normal order");

    bench.move_to(AWAY);
    bench.wait(500);
    bench.ask(|island, window, cx| island.set_own_pages(1, window, cx));
    open_peek(&mut bench);
    assert!(bench.shows("own page 0"), "expired urgent card must not force the now page");
}

#[gpui::test]
fn restoring_a_demoted_plugin_syncs_its_existing_urgent_card(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, preview_settings());
    let demoted = [("b".to_owned(), Demotion { at: 0.0, dismissals: 3 })].into();
    bench.ask(|island, window, cx| island.configure_notices(Notices::default(), demoted, window, cx));
    let calm = card("a", "Calm", "steady");
    let urgent = urgent_card("b", "Urgent B", "needs you", 5_000.0);
    bench.ask(|island, _, cx| island.set_hovers(vec![calm, urgent], cx));
    open_peek(&mut bench);
    assert!(bench.shows("a：Calm"));

    bench.ask(|island, window, cx| island.configure_notices(Notices::default(), Default::default(), window, cx));
    bench.wait(200);
    assert!(bench.shows("b：Urgent B"), "restoring demotion should let the urgent card lead");
}

#[gpui::test]
fn pending_request_tags_keep_leading_now_page_after_thirty_seconds(cx: &mut TestAppContext) {
    let mut settings = preview_settings();
    settings.peek.order = vec!["a".to_owned()];
    let mut bench = bench_with(cx, settings);
    let mut notices = Notices {
        mode: Mode::Glance,
        missed: true,
        routes: [("b#ask".to_owned(), Route { mode: Some(Mode::Tag), ..Route::default() })].into(),
        ..Notices::default()
    };
    notices.wishes.order = vec!["a".to_owned(), "b".to_owned()];
    bench.ask(|island, window, cx| {
        island.configure_notices(notices, Default::default(), window, cx);
        island.set_own_pages(1, window, cx);
        island.set_hovers(vec![card("a", "Calm A", "normal")], cx);
        island.notify_user(question_like("b", "ask"), window, cx);
    });
    for id in ["m1", "m2"] {
        let mut chat = notice("b", id);
        chat.banner.buttons.clear();
        bench.ask(|island, window, cx| island.notify_user(chat, window, cx));
    }
    open_peek(&mut bench);
    bench.ask(|island, window, cx| island.go_glance(1, window, cx));
    bench.wait(200);
    assert!(bench.shows("own page 0"));
    bench.move_to(AWAY);
    for _ in 0..7 {
        bench.wait(5_000);
    }

    open_peek(&mut bench);
    assert!(!bench.shows("own page 0"));
    assert!(
        bench.shows("title ask") && bench.shows("title m2"),
        "pending request tag must stay ahead of missed alerts and normal cards after 30s"
    );
}
