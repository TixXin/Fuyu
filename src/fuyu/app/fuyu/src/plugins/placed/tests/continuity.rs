use std::sync::Arc;

use super::*;

const BOTH: [(&str, &str, &str); 2] = [(RUST, BASIC, "@a/basic#main"), (NODE, MULTI, PAGE)];

fn progress(action: &Action, percent: u32) -> Value {
    json!(Trail::new()
        .with_name("item".into())
        .with_text("download".into())
        .with_progress(Some(fuyu_view::Amount::Value(f64::from(percent) / 100.0)))
        .with_on(action.clone()))
}

fn rebound(rig: &Rig, cx: &mut TestAppContext, held: &TrailTarget, release_first: bool) -> TrailTarget {
    if release_first {
        assert_eq!(rig.release(cx, held), TrailReply::Rejected);
    }
    rig.draw(cx);
    let current = rig.held(cx, held.key().as_ref());
    assert_ne!(held.id(), current.id());
    assert_eq!(rig.release(cx, held), TrailReply::Rejected);
    current
}

#[gpui::test]
fn unseen_withdrawals_and_action_round_trips_require_a_new_press(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let at = slot(Point::Collapsed, "");
    for (plugin, key, _) in BOTH {
        let mut expected = Vec::new();
        for (action, middle) in [
            (Action::of(&"go"), Value::Null),
            (Action::of(&"go"), progress(&Action::of(&"stop"), 10)),
            (Action::of(&false), progress(&Action::of(&0), 10)),
            (Action::of(&"go"), progress(&Action::default(), 10)),
            (Action::of(&"go"), json!(7)),
        ] {
            let original = progress(&action, 10);
            rig.change(plugin, &at, original.clone());
            rig.draw(cx);
            for release_first in [false, true] {
                let held = rig.held(cx, key);
                assert!(held.id().interactive());
                rig.change(plugin, &at, middle.clone());
                rig.change(plugin, &at, original.clone());
                let current = rebound(&rig, cx, &held, release_first);
                assert_eq!(current.page(), None);
                assert_eq!(rig.acts(plugin), expected);
                assert_eq!(rig.release(cx, &current), TrailReply::Accepted);
                expected.push((at.clone(), action.clone()));
                assert_eq!(rig.acts(plugin), expected);
            }
        }
    }
    assert!(rig.retries().is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn progress_and_neighbour_updates_keep_each_original_button(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let at = slot(Point::Collapsed, "");
    let buttons = [(RUST, BASIC, Action::of(&false)), (NODE, MULTI, Action::of(&0))];
    for (plugin, _, action) in &buttons {
        rig.change(plugin, &at, progress(action, 1));
    }
    rig.draw(cx);
    let held = buttons.map(|(plugin, key, action)| (plugin, rig.held(cx, key), action));
    for (changed, _, action) in &held {
        for percent in [10, 25, 60, 99] {
            rig.change(changed, &at, progress(action, percent));
        }
        for (_, target, _) in &held {
            assert_eq!(rig.release(cx, target), TrailReply::Accepted);
        }
        rig.draw(cx);
        let mut styled = progress(action, 99);
        styled["text"] = json!("finishing");
        styled["icon"] = json!(fuyu_view::IconSource::Name("cloud".into()));
        rig.change(changed, &at, styled);
        rig.draw(cx);
        for (_, target, _) in &held {
            assert_eq!(&rig.held(cx, target.key().as_ref()), target);
        }
    }
    for (plugin, target, action) in held {
        assert_eq!(rig.release(cx, &target), TrailReply::Accepted);
        assert_eq!(rig.acts(plugin), vec![(at.clone(), action); 3]);
    }
    assert!(rig.retries().is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn an_empty_action_keeps_the_page_only_while_continuous(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let kernel = &rig.world.kernel;
    let pages = kernel.plugins().iter().flat_map(|plugin| rig.bridge.entries(kernel, plugin)).collect();
    rig.island.update(cx, |island, _, cx| island.set_pages(pages, cx)).unwrap();
    let at = slot(Point::Collapsed, "");
    for (plugin, key, page) in BOTH {
        rig.change(plugin, &at, progress(&Action::default(), 1));
        rig.draw(cx);
        let held = rig.held(cx, key);
        let original = progress(&Action::default(), 50);
        rig.change(plugin, &at, original.clone());
        assert_eq!(rig.release(cx, &held), TrailReply::Open(page.into()));
        rig.draw(cx);
        assert_eq!(rig.held(cx, key), held);
        for middle in [Value::Null, progress(&Action::of(&false), 50), json!(7)] {
            let held = rig.held(cx, key);
            rig.change(plugin, &at, middle);
            rig.change(plugin, &at, original.clone());
            let current = rebound(&rig, cx, &held, true);
            assert_eq!(current.page().unwrap().as_ref(), page);
            rig.island.update(cx, |island, window, cx| {
                assert!(!island.is_open());
                let TrailReply::Open(requested) = rig.bridge.try_trail(&current, cx) else { panic!() };
                assert_eq!(requested.as_ref(), page);
                island.open_at(Some(&requested), OpenedBy::Click, window, cx);
                assert!(island.is_open());
                assert_eq!(island.active_page().unwrap().as_ref(), page);
                island.fold(window, cx);
            }).unwrap();
        }
        assert!(rig.acts(plugin).is_empty());
    }
    assert!(rig.retries().is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn a_named_conflict_breaks_the_binding_despite_unchanged_content_and_revision(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let at = slot(Point::Collapsed, "one#two");
    let other = slot(Point::Collapsed, "second");
    let action = Action::of(&"go");
    for (plugin, key, _) in BOTH {
        let current = || rig.world.kernel.placed_trails().into_iter()
            .find(|(one, _)| one.plugin.as_ref() == plugin && one.surface == at).unwrap();
        rig.change(plugin, &at, progress(&action, 10));
        rig.draw(cx);
        let mut expected = Vec::new();
        for release_first in [false, true] {
            let (first, before) = current();
            let held = rig.held(cx, key);
            rig.change(plugin, &other, progress(&action, 10));
            rig.change(plugin, &other, Value::Null);
            let (last, after) = current();
            assert_eq!(last.revision, first.revision);
            assert!(Arc::ptr_eq(&first.content, &last.content));
            assert!(before.is_unique() && after.is_unique());
            assert!(!before.same_presence(&after));
            let fresh = rebound(&rig, cx, &held, release_first);
            assert_eq!(rig.acts(plugin), expected);
            assert_eq!(rig.release(cx, &fresh), TrailReply::Accepted);
            expected.push((at.clone(), action.clone()));
            assert_eq!(rig.acts(plugin), expected);
        }
    }
    assert!(rig.retries().is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn a_first_decode_finishing_after_repost_never_presents_the_withdrawn_frame(cx: &mut TestAppContext) {
    #[derive(Default)]
    struct Shown(Vec<(Arc<str>, u64)>);
    impl gpui::Global for Shown {}

    fn show(bridge: &Bridge, items: Vec<(app_kernel::Placed, Trail)>, island: &mut Island, cx: &mut gpui::Context<Island>) {
        for (one, _) in &items {
            cx.global_mut::<Shown>().0.push((one.plugin.clone(), one.revision));
        }
        bridge.trails(items, island, cx);
    }

    let rig = Rig::new(cx);
    let at = slot(Point::Collapsed, "");
    let action = Action::of(&"go");
    cx.update(|cx| cx.set_global(Shown::default()));
    rig.island.update(cx, |_, _, cx| {
        for (plugin, _, _) in BOTH {
            rig.change(plugin, &at, progress(&action, 10));
        }
        rig.bridge.read_all(Point::Collapsed, show, cx);
        for (plugin, _, _) in BOTH {
            rig.change(plugin, &at, Value::Null);
            rig.change(plugin, &at, progress(&action, 10));
        }
    }).unwrap();
    cx.run_until_parked();
    let mut shown = cx.update(|cx| std::mem::take(&mut cx.global_mut::<Shown>().0));
    shown.sort();
    let latest = rig.world.kernel.placed_trails().into_iter().map(|(one, _)| (one.plugin, one.revision)).collect::<Vec<_>>();
    assert_eq!(shown, latest);
    for (plugin, key, _) in BOTH {
        let fresh = rig.held(cx, key);
        assert!(fresh.id().interactive());
        assert!(rig.acts(plugin).is_empty());
        assert_eq!(rig.release(cx, &fresh), TrailReply::Accepted);
        assert_eq!(rig.acts(plugin), [(at.clone(), action.clone())]);
    }
    assert!(rig.retries().is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn only_the_current_broken_frame_can_retry_even_if_its_action_is_malformed(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let at = slot(Point::Collapsed, "");
    for (plugin, key, _) in BOTH {
        for broken in [json!(7), progress(&Action::new("[".into()), 2)] {
            rig.change(plugin, &at, broken.clone());
            rig.draw(cx);
            let held = rig.held(cx, key);
            rig.draw(cx);
            assert_eq!(rig.held(cx, key), held);
            assert_eq!(rig.release(cx, &held), TrailReply::Accepted);
            assert_eq!(rig.retries(), [At { plugin: plugin.into(), surface: at.clone() }]);
            rig.change(plugin, &at, Value::Null);
            rig.change(plugin, &at, broken);
            let current = rebound(&rig, cx, &held, true);
            assert!(rig.retries().is_empty());
            assert_eq!(rig.release(cx, &current), TrailReply::Accepted);
            assert_eq!(rig.retries(), [At { plugin: plugin.into(), surface: at.clone() }]);
        }
        let retry = rig.held(cx, key);
        let action = Action::of(&"retry-view");
        rig.change(plugin, &at, progress(&action, 100));
        let fixed = rebound(&rig, cx, &retry, true);
        assert!(rig.retries().is_empty());
        assert!(rig.acts(plugin).is_empty());
        assert_eq!(rig.release(cx, &fixed), TrailReply::Accepted);
        assert_eq!(rig.acts(plugin), [(at.clone(), action)]);
    }
    assert!(rig.retries().is_empty());
    rig.finish(cx);
}
