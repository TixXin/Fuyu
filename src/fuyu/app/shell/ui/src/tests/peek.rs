use std::{path::PathBuf, sync::Arc, time::Duration};

use app_kit::{
    Live, Tone,
    button::ButtonStyle,
    icon::IconSource,
    text::Span,
    timed_text::{Fill, Sung, TimedLine, TimedWord},
};
use app_shell_core::{
    arbiter::lane::Lane,
    bar::{
        lanes::Side,
        peek::{PeekLayout, WhenEmpty},
        room::WidthMode,
    },
    open::{collapse::Trigger, scenes::Scene},
    place::Notch,
    settings::IslandSettings,
};
use gpui::{
    ExternalPaths, FileDropEvent, ImageFrame, Modifiers, ModifiersChangedEvent, MouseButton,
    MouseDownEvent, MouseUpEvent, Pixels, PlatformInput, Point, RenderImage, Role, ScrollDelta,
    ScrollEvent, TestAppContext, point, px,
};

use super::{AWAY, BAR, Bench, bench_with, notice, trail};
use crate::{Deed, Face, HoverButton, HoverCover, HoverEntry, LineEntry, Room, TrailEntry};

fn preview_settings() -> IslandSettings {
    IslandSettings {
        trigger: Trigger::Preview,
        ..IslandSettings::default()
    }
}

fn card(plugin: &'static str, title: &'static str) -> HoverEntry {
    HoverEntry {
        key: format!("{plugin}#card").into(),
        plugin: plugin.into(),
        title: title.into(),
        body: format!("detail {plugin}").into(),
        icon: Some(IconSource::Name("music".into())),
        tone: Tone::Accent,
        lane: Lane::Ongoing,
        page: Some(plugin.into()),
        ..HoverEntry::default()
    }
}

fn button(action: &'static str, label: &'static str) -> HoverButton {
    HoverButton {
        action: action.to_owned(),
        label: label.into(),
        name: label.into(),
        style: ButtonStyle::Primary,
        ..HoverButton::default()
    }
}

fn cover_image() -> HoverCover {
    let frame =
        ImageFrame::from_bgra(8, 8, vec![180; 8 * 8 * 4], Duration::ZERO).expect("cover frame");
    HoverCover::Image(Arc::new(RenderImage::from_frames(vec![frame])))
}

fn middle(bench: &mut Bench<'_>, label: &str) -> Point<Pixels> {
    let (left, top, right, bottom) = bench.sides(label).expect("node bounds");
    point(
        px(((left + right) / 2.0) as f32),
        px(((top + bottom) / 2.0) as f32),
    )
}

fn replace_while_pressed(bench: &mut Bench<'_>, label: &str, cards: Vec<HoverEntry>) {
    let position = middle(bench, label);
    bench.move_to(position);
    let button = MouseButton::Left;
    bench.cx.simulate_event(MouseDownEvent { position, button, click_count: 1, ..Default::default() });
    bench.ask(|island, _, cx| island.set_hovers(cards, cx));
    bench.redraw();
    bench.cx.simulate_event(MouseUpEvent { position, button, click_count: 1, ..Default::default() });
    assert!(bench.deeds().is_empty());
}

fn scroll_x(bench: &mut Bench<'_>, at: Point<Pixels>, dx: f32) {
    bench.cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(dx), px(0.0))),
        ..ScrollEvent::default()
    });
    bench.redraw();
}

#[gpui::test]
fn hovering_waits_out_the_delay_keeps_words_still_and_waits_the_close_delay(
    cx: &mut TestAppContext,
) {
    let settings = IslandSettings {
        open_delay_ms: 200.0,
        close_delay_ms: 200.0,
        ..preview_settings()
    };
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, _, cx| island.set_hovers(vec![card("a", "Song A")], cx));

    bench.move_to(BAR);
    bench.wait(100);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(AWAY);
    bench.wait(300);
    assert_eq!(bench.face(), Face::Bar);
    assert!(bench.deeds().is_empty());

    bench.move_to(BAR);
    bench.wait(210);
    assert_eq!(bench.face(), Face::Peek);
    assert_eq!(
        bench.deeds(),
        [Deed::HoverSeen {
            keys: vec!["a#card".into()],
        }]
    );
    let label = "a：Song A";
    bench.wait(100);
    let first_spot = bench.sides(label).expect("card drawn");
    bench.wait(400);
    let settled_spot = bench.sides(label).expect("card settled");
    assert!((first_spot.0 - settled_spot.0).abs() < 0.5);
    assert!((first_spot.1 - settled_spot.1).abs() < 0.5);

    bench.move_to(AWAY);
    bench.wait(150);
    assert_eq!(bench.face(), Face::Peek);
    bench.move_to(BAR);
    bench.wait(200);
    assert_eq!(bench.face(), Face::Peek);
    assert!(bench.deeds().is_empty());

    bench.move_to(AWAY);
    bench.wait(240);
    assert_eq!(bench.face(), Face::Bar);
    assert_eq!(bench.deeds(), [Deed::HoverSeen { keys: Vec::new() }]);
}

#[gpui::test]
fn changing_the_hover_action_or_seal_restarts_the_wait_and_confirmation(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, preview_settings());
    let change = |bench: &mut Bench<'_>, action: &'static str, revision, title| {
        let approve = HoverButton {
            delay_ms: 500,
            confirm: Some("再按一次".into()),
            ..button(action, "允许")
        };
        let entry = HoverEntry { revision, buttons: vec![approve], ..card("a", title) };
        bench.ask(|island, _, cx| island.set_hovers(vec![entry], cx));
    };
    change(&mut bench, "sealed a\n1", 1, "请求");
    bench.move_to(BAR);
    bench.wait(600);
    bench.wait(510);
    bench.deeds();
    for (action, revision, title) in [
        ("sealed a\n1", 2, "请求"),
        ("sealed a\n1", 2, "新请求"),
        ("sealed a\n2", 2, "新请求"),
        ("sealed b\n2", 2, "新请求"),
    ] {
        bench.press("a：允许");
        assert!(bench.shows("a：再按一次"));
        change(&mut bench, action, revision, title);
        assert!(!bench.shows("a：再按一次"));
        assert!(bench.nodes().iter().any(|node| node.label() == Some("a：允许") && node.is_disabled()));
        bench.wait(510);
    }
    assert!(bench.deeds().is_empty());
    bench.press("a：允许");
    bench.wait(300);
    bench.press("a：再按一次");
    assert_eq!(bench.deeds(), [Deed::HoverPressed {
        key: "a#card".into(),
        action: Some("sealed b\n2".to_owned()),
    }]);
}

#[gpui::test]
fn clicking_a_button_keeps_the_card_while_clicking_the_card_or_bar_acts_or_expands(
    cx: &mut TestAppContext,
) {
    let mut bench = bench_with(cx, preview_settings());
    let rich = HoverEntry {
        badge: "2".into(),
        cover: Some(cover_image()),
        buttons: vec![button("pause", "暂停"), button("next", "下一首")],
        page: Some("b".into()),
        ..card("a", "Track")
    };
    bench.ask(|island, _, cx| island.set_hovers(vec![rich], cx));

    bench.move_to(BAR);
    bench.wait(600);
    assert_eq!(bench.face(), Face::Peek);
    let cover_nodes = bench
        .nodes()
        .into_iter()
        .filter(|node| node.role() == Role::Image && node.label() == Some("Track"))
        .count();
    assert_eq!(cover_nodes, 1);
    bench.deeds();

    bench.press("暂停");
    assert_eq!(bench.face(), Face::Peek);
    assert_eq!(bench.deeds(), [Deed::HoverPressed {
        key: "a#card".into(), action: Some("pause".to_owned()),
    }]);

    bench.press("a：Track 2");
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("b"));

    bench.ask(|island, window, cx| island.fold(window, cx));
    bench.move_to(AWAY);
    bench.wait(400);

    let custom = HoverEntry {
        has_action: true,
        press_id: Some("body".into()),
        ..card("a", "Custom")
    };
    bench.ask(|island, _, cx| island.set_hovers(vec![custom], cx));
    bench.move_to(BAR);
    bench.wait(600);
    assert_eq!(bench.face(), Face::Peek);
    bench.deeds();

    let next = HoverEntry { has_action: true, press_id: Some("next".into()), ..card("a", "Custom") };
    replace_while_pressed(&mut bench, "a：Custom", vec![next]);
    bench.press("a：Custom");
    assert_eq!(bench.face(), Face::Bar);
    assert_eq!(
        bench.deeds(),
        [
            Deed::HoverPressed {
                key: "a#card".into(),
                action: Some("next".into()),
            },
            Deed::HoverSeen { keys: Vec::new() },
        ]
    );
    bench.wait(300);
    assert_eq!(bench.face(), Face::Bar);

    bench.move_to(AWAY);
    bench.move_to(BAR);
    bench.wait(600);
    assert_eq!(bench.face(), Face::Peek);
    bench.click(BAR);
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn cards_rotate_pause_on_hover_switch_by_dots_and_answer_the_wheel(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, preview_settings());
    bench.ask(|island, _, cx| {
        island.set_hovers(
            vec![
                card("a", "Card One"),
                card("b", "Card Two"),
                card("c", "Card Three"),
            ],
            cx,
        );
    });

    bench.move_to(BAR);
    bench.wait(600);
    assert!(bench.shows("a：Card One"));

    bench.wait(4_000);
    assert!(bench.shows("b：Card Two"));

    let on_card = middle(&mut bench, "b：Card Two");
    bench.move_to(on_card);
    bench.wait(9_000);
    assert!(bench.shows("b：Card Two"));

    bench.move_to(BAR);
    bench.wait(4_100);
    assert!(bench.shows("c：Card Three"));

    bench.press("Card One");
    assert!(bench.shows("a：Card One"));

    scroll_x(&mut bench, BAR, -40.0);
    assert!(bench.shows("b：Card Two"));

    bench.wheel(BAR, 40.0);
    assert_eq!(bench.face(), Face::Bar);

    bench.move_to(AWAY);
    bench.move_to(BAR);
    bench.wait(600);
    assert_eq!(bench.face(), Face::Peek);
    bench.wheel(BAR, -40.0);
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn pointing_at_a_bar_item_shows_its_plugin_card_while_bar_buttons_hold_back_peek(
    cx: &mut TestAppContext,
) {
    let settings = IslandSettings {
        bar_mode: WidthMode::Fixed,
        ..preview_settings()
    };
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, _, cx| {
        island.set_trail(vec![trail("play", None), trail("b", Some("b"))], cx);
        island.set_hovers(vec![card("a", "Alpha"), card("b", "Beta")], cx);
    });
    bench.redraw();

    let play = middle(&mut bench, "trail play：some words");
    bench.move_to(play);
    bench.wait(1_500);
    assert_eq!(bench.face(), Face::Bar);

    let item_b = middle(&mut bench, "trail b：some words");
    bench.move_to(item_b);
    assert_eq!(bench.face(), Face::Peek);
    bench.move_to(AWAY);
    bench.wait(500);
    bench.wait(500);
    bench.move_to(item_b);
    bench.wait(600);
    assert!(bench.shows("b：Beta"));

    let beta_card = middle(&mut bench, "b：Beta");
    bench.move_to(beta_card);
    bench.wait(200);
    assert!(bench.shows("b：Beta"));
}

#[gpui::test]
fn removing_the_last_button_under_a_still_pointer_opens_one_preview(cx: &mut TestAppContext) {
    let mut settings = IslandSettings {
        bar_mode: WidthMode::Fixed,
        open_delay_ms: 900.0,
        ..preview_settings()
    };
    settings.peek.empty = WhenEmpty::Hide;
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, _, cx| {
        island.set_trail(vec![trail("node", None)], cx);
        island.set_hovers(vec![card("rust", "Waiting")], cx);
    });
    let at = middle(&mut bench, "trail node：some words");
    bench.move_to(at);
    bench.wait(60_000);
    bench.ask(|island, _, cx| island.set_hovers(vec![], cx));
    bench.ask(|island, _, cx| island.set_hovers(vec![card("rust", "Ready")], cx));
    bench.redraw();
    assert_eq!(bench.face(), Face::Bar);
    assert!(bench.deeds().is_empty());
    bench.ask(|island, _, cx| island.set_trail(vec![], cx));
    bench.redraw();
    bench.wait(50);
    assert_eq!(bench.face(), Face::Peek);
    bench.wait(1_000);
    assert_eq!(bench.deeds(), [Deed::HoverSeen { keys: vec!["rust#card".into()] }]);
    bench.move_to(AWAY);
    bench.wait(240);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn switching_hover_modes_keeps_only_the_selected_action(cx: &mut TestAppContext) {
    let settings = |trigger| IslandSettings {
        trigger,
        bar_mode: WidthMode::Fixed,
        open_delay_ms: 900.0,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings(Trigger::Hover));
    bench.ask(|island, _, cx| island.set_trail(vec![trail("rust", None)], cx));
    let at = middle(&mut bench, "trail rust：some words");
    for (trigger, face) in [(Trigger::Preview, Face::Peek), (Trigger::Hover, Face::Panel)] {
        bench.move_to(at);
        bench.wait(1_000);
        bench.ask(|island, _, cx| island.set_settings(settings(trigger), cx));
        bench.redraw();
        assert_eq!(bench.face(), Face::Bar);
        bench.move_to(BAR);
        assert_eq!(bench.face(), face);
        bench.move_to(AWAY);
        bench.wait(1_000);
        bench.wait(500);
        assert_eq!(bench.face(), Face::Bar);
    }
}

#[gpui::test]
fn an_urgent_card_leads_until_it_expires_and_auto_expand_opens_the_panel(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, preview_settings());
    let urgent = HoverEntry {
        lane: Lane::NeedsYou,
        urgent_ms: Some(5_000.0),
        ..card("b", "Urgent")
    };
    bench.ask(|island, _, cx| island.set_hovers(vec![card("a", "Calm"), urgent], cx));

    bench.move_to(BAR);
    bench.wait(600);
    assert!(bench.shows("b：Urgent"));

    bench.wait(4_100);
    assert!(bench.shows("b：Urgent"));

    bench.wait(1_000);
    assert!(bench.shows("a：Calm"));

    bench.move_to(AWAY);
    bench.wait(400);
    let mut auto_settings = preview_settings();
    auto_settings.peek_auto_expand_ms = 1_000.0;
    auto_settings.bar_mode = WidthMode::Fixed;
    bench.ask(|island, _, cx| {
        island.set_settings(auto_settings, cx);
        island.set_trail(vec![trail("play", None)], cx);
    });

    bench.move_to(BAR);
    bench.wait(400);
    assert_eq!(bench.face(), Face::Peek);
    let play = middle(&mut bench, "trail play：some words");
    bench.move_to(play);
    bench.wait(1_200);
    assert_eq!(bench.face(), Face::Peek);
    bench.move_to(BAR);
    bench.wait(700);
    assert_eq!(bench.face(), Face::Peek);
    bench.wait(350);
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn long_actions_and_confirmation_stay_on_their_own_preview(cx: &mut TestAppContext) {
    let mut settings = preview_settings();
    settings.peek.layout = PeekLayout::Dual;
    let mut bench = bench_with(cx, settings);
    let left = "Keep both recordings and rename the incoming one";
    let right = "Open the recording library in a separate window";
    let confirm = "Confirm keeping both the incoming and the original recordings";
    let first = HoverEntry {
        badge: "9,876,543,210".into(),
        buttons: vec![HoverButton {
            confirm: Some(confirm.into()),
            ..button("keep", left)
        }],
        ..card("a", "Take 1")
    };
    let second = HoverEntry {
        buttons: vec![button("open", right)],
        ..card("b", "Take 2")
    };
    let kept = format!("a：{left}");
    let asked = format!("a：{confirm}");
    bench.ask(|island, _, cx| island.set_hovers(vec![first.clone(), second.clone()], cx));
    bench.move_to(BAR);
    bench.wait(600);
    bench.deeds();
    for scale in [1.25, 1.5] {
        bench.cx.simulate_scale_factor_change(scale);
        bench.redraw();
        let a = bench.sides("a：Take 1 9,876,543,210").unwrap();
        let b = bench.sides("b：Take 2").unwrap();
        let first = bench.sides(&kept).unwrap();
        let second = bench.sides(right).unwrap();
        let region = bench.sides("悬停预览").unwrap();
        assert!(a.0 >= region.0 && a.2 <= first.0 && first.2 <= b.0);
        assert!(b.2 <= second.0 && second.2 <= region.2);
        assert!(first.0 < first.2 && second.0 < second.2);
    }
    let newer = HoverEntry { revision: 1, ..first };
    replace_while_pressed(&mut bench, &kept, vec![newer, second]);
    assert!(!bench.shows(&asked));
    bench.press(&kept);
    assert!(bench.sides(&asked).unwrap().2 <= bench.sides("b：Take 2").unwrap().0);
    bench.press(right);
    assert_eq!(bench.face(), Face::Peek);
    assert_eq!(bench.deeds(), [Deed::HoverPressed {
        key: "b#card".into(), action: Some("open".to_owned()),
    }]);
}

#[gpui::test]
fn dual_layout_empty_states_notch_clamping_and_sung_lyrics_work_during_peek(
    cx: &mut TestAppContext,
) {
    let mut settings = preview_settings();
    settings.peek.layout = PeekLayout::Dual;
    let mut bench = bench_with(cx, settings);
    let two_buttons = HoverEntry {
        buttons: vec![button("one", "Btn1"), button("two", "Btn2")],
        ..card("a", "Left Card")
    };
    bench.ask(|island, _, cx| {
        island.set_hovers(vec![two_buttons, card("b", "Right Card")], cx);
    });

    bench.move_to(BAR);
    bench.wait(600);
    assert!(bench.shows("a：Left Card") && bench.shows("b：Right Card"));
    assert!(bench.shows("Btn1") && !bench.shows("Btn2"));

    bench.ask(|island, _, cx| island.set_hovers(Vec::new(), cx));
    bench.redraw();
    assert!(bench.shows("悬停预览"));
    assert!(bench.nodes().iter().any(|node| {
        node.description().is_some_and(|l| l.contains("今日一切就绪"))
    }));

    let mut clock_settings = preview_settings();
    clock_settings.peek.empty = WhenEmpty::Clock;
    bench.ask(|island, _, cx| island.set_settings(clock_settings, cx));
    bench.redraw();
    let utc = bench
        .cx
        .executor()
        .utc_now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after 1970")
        .as_secs()
        / 60;
    let here = (utc + 480) % 1_440;
    let clock = format!("{:02}:{:02}", here / 60, here % 60);
    let nodes = bench.nodes();
    let mut labels = nodes.iter().filter_map(|node| node.label());
    assert!(labels.any(|label| label.contains(&clock)), "{clock}");

    let mut hide_settings = preview_settings();
    hide_settings.peek.empty = WhenEmpty::Hide;
    bench.ask(|island, _, cx| island.set_settings(hide_settings, cx));
    bench.redraw();
    assert_eq!(bench.face(), Face::Bar);

    let start_ms = u64::try_from(
        bench
            .cx
            .executor()
            .utc_now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(0);
    let line = TimedLine::of_words([
        TimedWord::new("晚风", 0, 1_000),
        TimedWord::new("吹过", 1_000, 2_000),
        TimedWord::new("旧码头", 2_000, 3_000),
    ]);
    let sung = TrailEntry {
        key: "music#sung".into(),
        plugin: "music".into(),
        name: "歌词".into(),
        icon: Some(IconSource::Name("music".into())),
        text: line.text.clone(),
        sung: Some(Sung {
            line,
            playhead: Live::walking(0.0, start_ms, 1.0),
            fill: Fill::Smooth,
            look: Default::default(),
        }),
        time: None,
        progress: None,
        tone: Tone::Plain,
        lane: Lane::Ongoing,
        side: Side::Left,
        center: false,
        rank: 0,
        page: None,
    };
    bench.move_to(AWAY);
    bench.ask(|island, _, cx| {
        island.set_settings(preview_settings(), cx);
        island.set_notch(Some(Notch::real(180.0, 36.0)), cx);
        island.set_lines(
            vec![LineEntry {
                key: "a#line".into(),
                plugin: "a".into(),
                name: "主行".into(),
                spans: vec![Span {
                    text: "刘海下文字".into(),
                    ..Span::default()
                }],
                page: Some("a".into()),
                ..LineEntry::default()
            }],
            cx,
        );
        island.set_trail(vec![sung], cx);
        island.set_hovers(vec![card("a", "Below Notch")], cx);
    });
    bench.move_to(BAR);
    bench.wait(300);
    assert_eq!(bench.face(), Face::Peek);
    let (_, card_top, _, _) = bench
        .sides("a：Below Notch")
        .expect("card below notch");
    assert!(card_top >= 36.0, "{card_top}");
    assert!(!bench.shows("主行：刘海下文字"));

    let before = bench.ask(|island, _, _| island.draws());
    for _ in 0..30 {
        bench.cx.executor().advance_clock(Duration::from_secs(1) / 100);
        bench.cx.run_until_parked();
    }
    let draws = bench.ask(|island, _, _| island.draws()) - before;
    assert!(draws >= 6, "{draws}");

    bench.ask(|island, _, cx| {
        island.set_room(
            Room {
                width: 360.0,
                height: 120.0,
            },
            cx,
        );
    });
    bench.redraw();
    let (peek_w, peek_h) = bench.ask(|island, _, _| island.peek_size());
    assert!(peek_w <= 360.0 && peek_h <= 120.0);
}

#[gpui::test]
fn press_alt_tuck_banners_quiet_hidden_yielding_files_stop_and_keys_govern_peek(
    cx: &mut TestAppContext,
) {
    let mut bench = bench_with(cx, preview_settings());
    bench.ask(|island, _, cx| {
        island.set_hovers(vec![card("a", "One"), card("b", "Two")], cx);
    });

    bench.move_to(BAR);
    bench.wait(500);
    assert_eq!(bench.face(), Face::Peek);
    let nodes = bench.nodes();
    let silent: Vec<_> = nodes
        .iter()
        .filter(|node| matches!(node.role(), Role::Button | Role::Tab | Role::MenuItem))
        .filter(|node| node.label().is_none_or(|label| label.trim().is_empty()))
        .collect();
    assert!(silent.is_empty(), "{silent:?}");
    assert!(
        nodes
            .iter()
            .any(|node| node.role() == Role::Region && node.label() == Some("悬停预览"))
    );

    bench.keys("right");
    assert!(bench.shows("b：Two"));
    bench.keys("left");
    assert!(bench.shows("a：One"));
    bench.keys("escape");
    assert_eq!(bench.face(), Face::Bar);
    bench.wait(300);
    assert_eq!(bench.face(), Face::Bar);

    bench.move_to(AWAY);
    bench.move_to(BAR);
    bench.wait(500);
    assert_eq!(bench.face(), Face::Peek);
    bench.cx.simulate_event(ModifiersChangedEvent {
        modifiers: Modifiers {
            alt: true,
            ..Modifiers::default()
        },
        capslock: Default::default(),
    });
    bench.redraw();
    assert_eq!(bench.face(), Face::Bar);
    bench.cx.simulate_event(ModifiersChangedEvent {
        modifiers: Modifiers::default(),
        capslock: Default::default(),
    });
    bench.wait(300);
    assert_eq!(bench.face(), Face::Bar);

    bench.move_to(AWAY);
    bench.move_to(BAR);
    bench.wait(500);
    assert_eq!(bench.face(), Face::Peek);
    let outside = point(px(100.0), px(300.0));
    bench.cx.simulate_event(MouseDownEvent {
        position: outside,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    bench.cx.simulate_event(MouseUpEvent {
        position: outside,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    bench.redraw();
    assert_eq!(bench.face(), Face::Bar);

    bench.move_to(AWAY);
    bench.ask(|island, window, cx| island.tuck_away(window, cx));
    bench.move_to(BAR);
    bench.wait(300);
    assert_ne!(bench.face(), Face::Peek);
    bench.ask(|island, window, cx| island.bring_out(window, cx));
    bench.move_to(AWAY);

    bench.ask(|island, window, cx| {
        island.notify_user(notice("a", "1"), window, cx);
    });
    bench.move_to(BAR);
    bench.wait(300);
    assert_eq!(bench.face(), Face::Card);
    bench.ask(|island, window, cx| island.withdraw("a", "1", window, cx));
    bench.move_to(AWAY);

    bench.ask(|island, window, cx| island.set_quiet(true, window, cx));
    bench.move_to(BAR);
    bench.wait(300);
    assert_eq!(bench.face(), Face::Bar);
    bench.ask(|island, window, cx| island.set_quiet(false, window, cx));
    bench.move_to(AWAY);

    bench.ask(|island, window, cx| island.show(false, window, cx));
    bench.move_to(BAR);
    bench.wait(300);
    assert_eq!(bench.face(), Face::Bar);
    bench.ask(|island, window, cx| island.show(true, window, cx));
    bench.move_to(AWAY);

    let mut yielding_settings = preview_settings();
    yielding_settings.scenes.tucks_in.insert(Scene::Fullscreen);
    bench.ask(|island, window, cx| {
        island.set_settings(yielding_settings, cx);
        island.fullscreen.somewhere = true;
        island.fullscreen.here = true;
        island.look_around(None, window, cx);
    });
    bench.move_to(BAR);
    bench.wait(300);
    assert_ne!(bench.face(), Face::Peek);
    bench.ask(|island, window, cx| {
        island.fullscreen.somewhere = false;
        island.fullscreen.here = false;
        island.look_around(None, window, cx);
        island.set_settings(preview_settings(), cx);
    });
    bench.move_to(AWAY);

    bench.ask(|island, _, cx| {
        let mut pages = vec![super::page("a")];
        pages[0].takes_files = true;
        island.set_pages(pages, cx);
    });
    bench.cx.update(|window, cx| {
        let entered = FileDropEvent::Entered {
            position: BAR,
            paths: ExternalPaths([PathBuf::from("a.txt")].into_iter().collect()),
        };
        window.dispatch_event(PlatformInput::FileDrop(entered), cx);
    });
    bench.wait(300);
    assert_ne!(bench.face(), Face::Peek);
    bench.cx.update(|window, cx| {
        window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Exited), cx);
    });
    bench.move_to(AWAY);
    bench.wait(400);

    bench.move_to(BAR);
    bench.wait(500);
    assert_eq!(bench.face(), Face::Peek);
    bench.ask(|island, window, cx| island.plugin_stopped("a", window, cx));
    assert!(bench.shows("b：Two"));
    bench.keys("up");
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_hidden_plugin_stays_out_of_a_reordered_preview(cx: &mut TestAppContext) {
    let mut settings = preview_settings();
    settings.peek.layout = PeekLayout::Dual;
    settings.peek.order = vec!["b".into(), "c".into(), "a".into()];
    settings.peek.hidden = vec!["b".into()];
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, _, cx| island.set_hovers(vec![card("a", "One"), card("b", "Two"), card("c", "Three")], cx));
    bench.move_to(BAR);
    bench.wait(1_000);
    assert_eq!(bench.deeds(), [Deed::HoverSeen { keys: vec!["c#card".into(), "a#card".into()] }]);
    assert!(!bench.shows("b：Two"));
}
