use std::{cell::Cell, sync::Arc};

use app_kernel::{AnswerOutcome::{NotQueued, Queued, Stale, Unknown}, News};
use app_shell_ui::{Island, Room};
use gpui::WindowHandle;

use super::*;
use super::super::{Msg, receipt::{Attempt, WAIT}};

fn attempt(rig: &Rig, card: &HoverEntry, index: usize) -> Attempt {
    rig.bridge.hovered.borrow().outstanding(&card.key, index).unwrap().clone()
}

fn finished(rig: &Rig, card: &HoverEntry, index: usize) {
    assert!(rig.bridge.hovered.borrow().outstanding(&card.key, index).is_none());
}

fn reject_old(rig: &Rig, cx: &mut TestAppContext, old: &HoverEntry, index: usize, ticket: &Attempt) {
    let before = rig.current();
    rig.tell(cx, press(old, index));
    cx.update(|cx| {
        rig.bridge.show_receipt(ticket, Some(NotQueued), cx);
        rig.bridge.show_receipt(ticket, Some(Queued), cx);
    });
    cx.run_until_parked();
    assert_eq!(rig.current(), before);
}

#[gpui::test]
fn a_new_confirmation_only_posts_again_after_explicit_refusal(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let rig = Rig::with(kind, fake::quick(), script);
        for (outcome, words) in [
            (Some(Queued), "已排队"), (Some(Unknown), "结果不明"), (Some(Stale), "已失效"),
            (None, "结果不明"), (Some(NotQueued), "没排上"),
        ] {
            rig.change(json!(sample(&format!("{outcome:?}"))));
            let card = rig.draw(cx).remove(0);
            let posts = Cell::new(0);
            let start = rig.bridge.hovered.borrow().next_attempt;
            for _ in 0..2 {
                cx.update(|cx| {
                    rig.bridge.press_hover_with(&card.key, Some(card.buttons[1].action.clone()), cx, |kernel, placed, owner, index| {
                        assert_eq!((placed.revision, index), (card.revision, 1));
                        assert_eq!(placed.surface, surface());
                        assert!(Arc::ptr_eq(&placed.content, &kernel.placed(Point::Hover)[0].content));
                        assert!(owner.upgrade().is_some());
                        posts.set(posts.get() + 1);
                        let (send, receive) = oneshot::channel();
                        if let Some(outcome) = outcome {
                            send.send(outcome).unwrap();
                        }
                        receive
                    });
                });
            }
            assert_eq!(posts.get(), 1);
            assert_eq!(rig.bridge.hovered.borrow().next_attempt, start + 1);
            cx.run_until_parked();
            finished(&rig, &card, 1);
            let now = rig.current();
            let button = &now.buttons[1];
            assert!(!button.busy && button.label.contains(words));
            assert!(button.name.contains("Save") && button.name.contains(words));
            assert!(!button.name.contains("record") && !button.name.contains("command"));
            assert_eq!(button.disabled, outcome != Some(NotQueued));
            assert_eq!(press(&card, 1) != press(&now, 1), outcome == Some(NotQueued));
            assert_eq!(button.confirm, card.buttons[1].confirm);
            assert_eq!(button.delay_ms, 500);
            assert_eq!(button.shortcut.as_ref(), "Ctrl+S");
            assert_eq!(now.buttons[0], card.buttons[0]);
            rig.tell(cx, press(&card, 1));
            assert!(rig.acts(ONE).is_empty());
            for _ in 0..2 {
                rig.tell(cx, press(&now, 1));
            }
            let retries = usize::from(outcome == Some(NotQueued));
            assert_eq!(rig.acts(ONE), vec![Action::new(RAW.into()); retries]);
            cx.run_until_parked();
            assert_eq!(rig.bridge.hovered.borrow().next_attempt, start + 1 + retries as u64);
            assert!(rig.current().buttons[1].disabled);
        }
        rig.finish();
    }
}

#[gpui::test]
fn a_late_refusal_survives_rotation_and_only_a_new_confirmation_can_retry(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let rig = Rig::with(kind, fake::quick(), script);
        rig.runtime.block_on(install(&rig.world, TWO, "cards", if kind == Node { Rust } else { Node }));
        let card = rig.draw(cx).remove(0);
        assert_eq!(card.plugin.as_ref(), ONE);
        let reply = pending(&rig, &card, 1);
        let old = attempt(&rig, &card, 1);
        cx.run_until_parked();
        let busy = rig.current();
        assert!(busy.buttons[1].disabled && busy.buttons[1].busy);
        assert_eq!(busy.buttons[0], card.buttons[0]);
        let next = rig.bridge.hovered.borrow().entries[1].clone();
        rig.tell(cx, Deed::HoverSeen { keys: vec![next.key.clone()] });
        rig.tell(cx, press(&card, 1));
        reply.send(NotQueued).unwrap();
        cx.run_until_parked();
        finished(&rig, &card, 1);
        let retry = rig.current();
        assert!(!retry.buttons[1].busy && !retry.buttons[1].disabled);
        assert_ne!(press(&retry, 1), press(&card, 1));
        assert_eq!(rig.bridge.hovered.borrow().entries[1], next);
        assert_eq!(retry.body_press(), card.body_press());
        assert_eq!(retry.revision, card.revision);
        assert_eq!(retry.buttons[1].confirm.as_deref(), Some("Sure?"));
        rig.tell(cx, press(&retry, 1));
        rig.tell(cx, Deed::HoverSeen { keys: vec![card.key.clone()] });
        reject_old(&rig, cx, &card, 1, &old);
        assert!(rig.acts(ONE).is_empty());
        assert!(rig.acts(TWO).is_empty());
        rig.tell(cx, press(&retry, 1));
        cx.run_until_parked();
        assert!(rig.current().buttons[1].busy);
        reject_old(&rig, cx, &card, 1, &old);
        rig.tell(cx, press(&retry, 1));
        assert_eq!(rig.acts(ONE), [Action::new(RAW.into())]);
        cx.run_until_parked();
        assert!(rig.current().buttons[1].name.contains("已排队"));
        reject_old(&rig, cx, &card, 1, &old);
        assert_eq!(rig.bridge.hovered.borrow().next_attempt, 2);
        assert_eq!(rig.acts(ONE), [Action::new(RAW.into())]);
        rig.finish();
    }
}

#[gpui::test]
fn distinct_buttons_finish_in_reverse_order_without_borrowing_each_others_confirmation(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let rig = Rig::with(kind, fake::quick(), script);
        rig.bridge.speak(false);
        let name = "Save this draft with all the attached photos and notes";
        let icon = Button::icon_only("save", name).on(false).seals("record").confirm("Overwrite?");
        let other = button("Save").on(false).seals("record").confirm("Save a copy?");
        let view = Hover::new().with_level(fuyu_view::Level::Urgent).with_title("Document".into()).with_body("Draft".into())
            .with_badge("New".into()).with_urgent_ms(3200).with_buttons(vec![icon, other]);
        rig.change(json!(view));
        let first = rig.draw(cx).remove(0);
        let later = pending(&rig, &first, 0);
        cx.run_until_parked();
        assert_eq!(rig.current().buttons[1], first.buttons[1]);
        rig.tell(cx, press(&first, 1));
        cx.run_until_parked();
        assert!(rig.current().buttons.iter().all(|button| button.busy && button.disabled));
        assert_eq!(rig.acts(ONE), [Action::of(&false)]);
        cx.run_until_parked();
        let half = rig.current();
        assert!(half.buttons[0].busy && half.buttons[1].name.contains("Queued"));
        assert!(!half.buttons[1].busy && half.buttons[1].disabled);
        later.send(NotQueued).unwrap();
        cx.run_until_parked();
        let retry = rig.current();
        assert_eq!(retry.buttons[1], half.buttons[1]);
        let button = &retry.buttons[0];
        assert!(button.name.contains(name) && button.name.contains("Not queued"));
        assert!(button.label.contains("Not queued") && button.label.chars().count() <= 24);
        assert_eq!(button.icon, first.buttons[0].icon);
        assert_eq!(button.confirm.as_deref(), Some("Overwrite?"));
        assert_eq!(button.delay_ms, first.buttons[0].delay_ms);
        let mut restored = retry.clone();
        restored.buttons.clone_from(&first.buttons);
        assert_eq!(restored, first);
        rig.tell(cx, press(&first, 0));
        rig.tell(cx, press(&retry, 1));
        assert_eq!(rig.acts(ONE), [Action::of(&false)]);
        rig.tell(cx, press(&retry, 0));
        assert_eq!(rig.acts(ONE), vec![Action::of(&false); 2]);
        cx.run_until_parked();
        assert!(rig.current().buttons.iter().all(|button| button.disabled && button.name.contains("Queued")));
        rig.finish();
    }
}

#[gpui::test]
fn a_lost_receipt_or_a_timeout_cannot_replay_a_delivered_action(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for timeout in [false, true] {
            let rig = Rig::with(kind, fake::quick(), script);
            let card = rig.draw(cx).remove(0);
            let (send, receive) = oneshot::channel();
            cx.update(|cx| {
                rig.bridge.press_hover_with(&card.key, Some(card.buttons[1].action.clone()), cx, |kernel, placed, owner, index| {
                    drop(kernel.press_hover(placed, owner, index));
                    receive
                });
            });
            cx.run_until_parked();
            assert!(rig.current().buttons[1].busy);
            assert_eq!(rig.acts(ONE), [Action::new(RAW.into())]);
            if timeout {
                cx.executor().advance_clock(WAIT);
                cx.run_until_parked();
                assert!(send.send(NotQueued).is_err());
            } else {
                drop(send);
                cx.run_until_parked();
            }
            finished(&rig, &card, 1);
            let unknown = rig.current();
            assert!(unknown.buttons[1].name.contains("结果不明"));
            assert!(unknown.buttons[1].disabled && !unknown.buttons[1].busy);
            rig.tell(cx, press(&card, 1));
            rig.tell(cx, press(&unknown, 1));
            assert_eq!(rig.draw(cx), [unknown]);
            assert_eq!(rig.acts(ONE), [Action::new(RAW.into())]);
            assert_eq!(rig.bridge.hovered.borrow().next_attempt, 1);
            rig.finish();
        }
    }
}

fn notify(rig: &Rig, news: News, cx: &mut TestAppContext) {
    assert!(rig.bridge.inbox.unbounded_send(Msg::News(news)).is_ok());
    cx.run_until_parked();
}

fn placed(rig: &Rig, cx: &mut TestAppContext) {
    notify(rig, News::Placed { plugin: ONE.into(), surface: surface() }, cx);
}

fn feed(rig: &Rig, cx: &mut TestAppContext) -> WindowHandle<Island> {
    cx.update(|cx| {
        cx.set_quit_mode(gpui::QuitMode::Explicit);
        app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
    });
    let host = rig.bridge.clone();
    let island = cx.add_window(move |_, _| {
        Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
    });
    cx.update(|cx| rig.bridge.feed(island, cx));
    rig.app.get_or_init(|| cx.to_async());
    placed(rig, cx);
    rig.tell(cx, Deed::HoverSeen { keys: vec![rig.current().key] });
    island
}

#[gpui::test]
fn a_receipt_refreshes_the_island_once_without_a_press_or_an_author_update(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let rig = Rig::with(kind, fake::quick(), script);
        let island = feed(&rig, cx);
        let card = rig.current();
        let model = island.update(cx, |_, _, cx| cx.entity()).unwrap();
        let changes = Rc::new(Cell::new(0));
        let seen = changes.clone();
        cx.update(|cx| cx.observe(&model, move |_, _| seen.set(seen.get() + 1)).detach());
        let reply = pending(&rig, &card, 1);
        let first = attempt(&rig, &card, 1);
        cx.run_until_parked();
        assert_eq!(changes.get(), 1);
        assert!(rig.current().buttons[1].busy);
        rig.runtime.block_on(install(&rig.world, TWO, "cards", kind));
        assert_eq!(rig.world.kernel.placed(Point::Hover).len(), 2);
        assert_eq!(rig.bridge.hovered.borrow().entries.len(), 1);
        reply.send(NotQueued).unwrap();
        cx.run_until_parked();
        assert_eq!(changes.get(), 2);
        let retry = rig.current();
        assert_ne!(press(&retry, 1), press(&card, 1));
        reject_old(&rig, cx, &card, 1, &first);
        assert_eq!(changes.get(), 2);
        assert!(rig.acts(ONE).is_empty());
        rig.tell(cx, press(&retry, 1));
        cx.run_until_parked();
        assert_eq!(changes.get(), 3);
        assert_eq!(rig.acts(ONE), [Action::new(RAW.into())]);
        cx.run_until_parked();
        assert_eq!(changes.get(), 4);
        assert!(rig.current().buttons[1].name.contains("已排队"));
        notify(&rig, News::Placed { plugin: TWO.into(), surface: surface() }, cx);
        assert_eq!(rig.bridge.hovered.borrow().entries.len(), 2);
        assert!(rig.current().buttons[1].name.contains("已排队"));
        let visibility: Vec<_> = rig.heard(ONE).into_iter().filter_map(|message| match message {
            Inbound::Visible { visible, .. } => Some(visible),
            _ => None,
        }).collect();
        assert_eq!(visibility, [true]);
        island.update(cx, |_, window, _| window.remove_window()).unwrap();
        rig.finish();
    }
}

#[gpui::test]
fn a_lost_window_keeps_the_result_but_withdrawal_and_stop_release_waiters(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let rig = Rig::with(kind, fake::quick(), script);
        let island = feed(&rig, cx);
        let card = rig.current();
        let reply = pending(&rig, &card, 1);
        cx.run_until_parked();
        island.update(cx, |_, window, _| window.remove_window()).unwrap();
        rig.tell(cx, Deed::HoverSeen { keys: Vec::new() });
        cx.run_until_parked();
        reply.send(NotQueued).unwrap();
        cx.run_until_parked();
        finished(&rig, &card, 1);
        let retry = rig.current();
        assert!(retry.buttons[1].name.contains("没排上"));
        assert_eq!(rig.draw(cx).as_slice(), std::slice::from_ref(&retry));
        let held = pending(&rig, &retry, 1);
        cx.run_until_parked();
        rig.change(Value::Bool(false));
        placed(&rig, cx);
        assert!(held.is_closed());
        rig.change(json!(sample(&card.title)));
        let again = rig.draw(cx).remove(0);
        assert_ne!(again.revision, card.revision);
        assert_ne!(press(&again, 1), press(&retry, 1));
        let stop = pending(&rig, &again, 1);
        cx.run_until_parked();
        rig.runtime.block_on(rig.world.kernel.turn_off(ONE, Why::Paused)).unwrap();
        let status = rig.world.kernel.status(ONE).unwrap();
        notify(&rig, News::Status { plugin: ONE.into(), status }, cx);
        assert!(stop.is_closed());
        assert!(rig.bridge.hovered.borrow().entries.is_empty());
        rig.finish();
    }
}

#[gpui::test]
fn replacing_the_same_version_cancels_the_old_wait_before_any_new_draw(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let rig = Rig::with(kind, fake::quick(), script);
        let old = rig.draw(cx).remove(0);
        cx.update(|cx| rig.bridge.feed_settings(cx));
        let reply = pending(&rig, &old, 1);
        let first = attempt(&rig, &old, 1);
        cx.run_until_parked();
        rig.world.fakes.script("replacement", script);
        rig.runtime.block_on(install(&rig.world, ONE, "replacement", kind));
        notify(&rig, News::Plugins, cx);
        assert!(reply.send(NotQueued).is_err());
        let fresh = rig.draw(cx).remove(0);
        assert_ne!(press(&old, 1), press(&fresh, 1));
        assert_eq!(old.revision, fresh.revision);
        reject_old(&rig, cx, &old, 1, &first);
        assert!(rig.acts(ONE).is_empty());
        rig.tell(cx, press(&fresh, 1));
        rig.tell(cx, press(&fresh, 1));
        assert_eq!(rig.acts(ONE), [Action::new(RAW.into())]);
        cx.run_until_parked();
        assert!(rig.current().buttons[1].name.contains("已排队"));
        rig.finish();
    }
}

#[gpui::test]
fn replacing_the_kernel_and_shutting_down_cancel_unanswered_attempts(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let rig = Rig::with(kind, fake::quick(), script);
        let replacement = Rig::with(kind, fake::quick(), script);
        let old = rig.draw(cx).remove(0);
        cx.update(|cx| rig.bridge.feed_settings(cx));
        let held = pending(&rig, &old, 1);
        cx.run_until_parked();
        let kernel = &replacement.world.kernel;
        assert!(rig.bridge.inbox.unbounded_send(Msg::Ready(kernel.clone())).is_ok());
        cx.run_until_parked();
        assert!(held.is_closed());
        let items = kernel.placed(Point::Hover).into_iter().map(|placed| {
            let hover = decode::<Hover>(placed.content.get().as_bytes()).unwrap();
            (placed, hover)
        }).collect();
        let fresh = cx.update(|cx| rig.bridge.hover_entries(kernel, items, cx)).remove(0);
        assert_eq!(fresh.revision, old.revision);
        assert_ne!(press(&old, 1), press(&fresh, 1));
        rig.tell(cx, Deed::HoverSeen { keys: vec![fresh.key.clone()] });
        rig.tell(cx, press(&old, 1));
        let stop = pending(&rig, &fresh, 1);
        cx.run_until_parked();
        rig.bridge.stop_hovers();
        cx.run_until_parked();
        assert!(stop.is_closed());
        rig.tell(cx, press(&fresh, 1));
        assert!(rig.acts(ONE).is_empty());
        assert!(replacement.acts(ONE).is_empty());
        rig.finish();
        replacement.finish();
    }
}
