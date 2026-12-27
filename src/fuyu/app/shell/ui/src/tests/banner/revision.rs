use app_kit::{Look, Spec, Theme};
use app_shell_core::settings::IslandSettings;
use gpui::{Modifiers, MouseButton, TestAppContext, point, px};

use super::{Bench, NO, Notice, OpenedBy, YES, answers, approval, bench, key};

fn request(id: &str, revision: u64) -> Notice {
    let mut card = approval(id);
    card.banner.revision = revision;
    card.banner.body = format!("request {revision}");
    card.banner.buttons[0].confirm = "confirm".into();
    card
}

fn read_to_end(bench: &mut Bench<'_>) {
    for _ in 0..20 {
        if !bench.ask(|island, _, cx| island.page_card(cx)) {
            return;
        }
        bench.redraw();
    }
    panic!("the last page was never reached");
}

fn locked(bench: &mut Bench<'_>, name: &str) -> bool {
    bench.nodes().iter().find(|node| node.label() == Some(name))
        .expect("button on the card").is_disabled()
}

#[gpui::test]
fn replacing_a_card_during_confirmation_requires_reading_the_new_text(cx: &mut TestAppContext) {
    for panel in [false, true] {
        let mut bench = bench(cx);
        bench.ask(|island, window, cx| {
            island.notify_user(request("long", 1), window, cx);
            if panel {
                island.unfold(OpenedBy::Click, window, cx);
            }
        });
        bench.wait(1_000);
        read_to_end(&mut bench);
        bench.wait(600);
        assert_eq!(bench.host.read.take(), [("long".into(), true)]);
        bench.press("allow");
        assert!(bench.shows("confirm"));
        bench.wait(300);
        bench.host.keys.take();
        bench.ask(|island, window, cx| {
            island.notify_user(request("long", 2), window, cx);
            assert!(island.press_card_key(YES, window, cx));
            assert!(island.press_card_key(NO, window, cx));
        });
        assert!(answers(&bench).is_empty());
        assert!(bench.host.keys.take().is_empty());
        assert_eq!(bench.host.read.take(), [("long".into(), false)]);
        assert!(bench.shows("往下还有") && !bench.shows("confirm"));
        assert!(locked(&mut bench, "allow") && locked(&mut bench, "deny"));
        bench.wait(600);
        assert!(locked(&mut bench, "allow") && !locked(&mut bench, "deny"));
        bench.press("allow");
        assert!(key(&mut bench, YES));
        assert!(bench.shows("往下还有"));
        read_to_end(&mut bench);
        assert_eq!(bench.host.read.take(), [("long".into(), true)]);
        assert!(locked(&mut bench, "allow"));
        assert!(key(&mut bench, YES));
        assert!(!bench.shows("confirm"));
        bench.wait(600);
        assert!(key(&mut bench, YES));
        assert!(bench.shows("confirm"));
        assert!(answers(&bench).is_empty());
        bench.ask(|island, window, cx| {
            island.notify_user(request("long", 2), window, cx);
            if panel {
                Theme::new(&Spec { look: Look::Light, ..Spec::default() }).install(cx);
                let mut settings = IslandSettings::default();
                settings.panel.width = 480.0;
                island.set_settings(settings, cx);
            }
        });
        bench.wait(600);
        assert!(bench.host.read.take().is_empty());
        bench.press("confirm");
        assert_eq!(answers(&bench), ["allow"]);
    }
}

#[gpui::test]
fn a_short_replacement_keeps_its_own_confirmation_timeout(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let patience = bench.cx.update(|_, cx| Theme::of(cx).motion.confirm.as_millis() as u64);
    bench.ask(|island, window, cx| island.notify_user(request("short", 1), window, cx));
    bench.wait(1_000);
    bench.wait(600);
    assert!(key(&mut bench, YES));
    assert!(bench.shows("confirm"));
    bench.wait(patience - 800);
    bench.ask(|island, window, cx| island.notify_user(request("short", 2), window, cx));
    assert!(locked(&mut bench, "allow"));
    bench.wait(600);
    bench.press("allow");
    bench.wait(300);
    assert!(bench.shows("confirm"));
    assert!(key(&mut bench, YES));
    assert_eq!(answers(&bench), ["allow"]);
}

#[gpui::test]
fn a_reissued_card_does_not_inherit_a_press_or_delay_even_with_the_same_revision(cx: &mut TestAppContext) {
    for plugin in ["a", "b"] {
        let mut bench = bench(cx);
        bench.ask(|island, window, cx| island.notify_user(request("long", 3), window, cx));
        bench.wait(1_000);
        bench.wait(600);
        let (left, top, right, bottom) = bench.sides("deny").expect("deny bounds");
        let pos = point(px(((left + right) / 2.0) as f32), px(((top + bottom) / 2.0) as f32));
        bench.cx.simulate_mouse_down(pos, MouseButton::Left, Modifiers::default());
        let mut next = request("long", 3);
        next.banner.plugin = plugin.into();
        bench.ask(|island, window, cx| {
            island.withdraw("a", "long", window, cx);
            island.notify_user(next, window, cx);
            assert!(island.press_card_key(NO, window, cx));
        });
        assert!(answers(&bench).is_empty());
        bench.wait(600);
        bench.cx.simulate_mouse_up(pos, MouseButton::Left, Modifiers::default());
        bench.redraw();
        assert!(answers(&bench).is_empty());
        assert!(bench.shows("往下还有"));
        bench.press("deny");
        assert_eq!(answers(&bench), ["deny"]);
    }
}
