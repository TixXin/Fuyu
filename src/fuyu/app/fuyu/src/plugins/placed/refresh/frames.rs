use super::*;

#[gpui::test]
fn a_rust_button_and_a_node_page_get_their_first_frames_during_updates(cx: &mut TestAppContext) {
    progress(cx, RUST, PAGE);
}

#[gpui::test]
fn a_node_button_and_a_rust_page_get_their_first_frames_during_updates(cx: &mut TestAppContext) {
    progress(cx, NODE, "@a/basic#main");
}

fn progress(cx: &mut TestAppContext, button: &'static str, page: &'static str) {
    struct Frames {
        rig: std::rc::Weak<Rig>,
        button: &'static str,
        seen: Vec<(u32, u64, TrailTarget)>,
    }
    impl gpui::Global for Frames {}

    fn tick(rig: &Rig, button: &str, plugin: &str, n: u32) {
        let action = match (plugin == button, n) {
            (true, 5) => "finish",
            (true, _) => "working",
            _ => "",
        };
        let point = Point::Collapsed;
        let mut content = view(point, &n.to_string(), action);
        content["progress"] = json!(fuyu_view::Amount::Value(f64::from(n) / 10.0));
        rig.change(plugin, &slot(point, "one#two"), content);
    }

    fn show(bridge: &Bridge, items: Vec<(app_kernel::Placed, Trail)>, island: &mut Island, cx: &mut gpui::Context<Island>) {
        let Some((one, trail)) = items.first() else {
            return bridge.trails(items, island, cx);
        };
        let plugin = one.plugin.clone();
        let revision = one.revision;
        let n = trail.text.parse::<u32>().unwrap();
        assert_eq!(trail.progress, Some(fuyu_view::Amount::Value(f64::from(n) / 10.0)));
        assert_eq!(&serde_json::from_str::<Trail>(one.content.get()).unwrap(), trail);
        bridge.trails(items, island, cx);
        let target = island.trail_target(if &*plugin == RUST { BASIC } else { MULTI }).unwrap();
        if n < 5 {
            assert!(!target.id().interactive());
            assert_eq!(target.page(), None);
            assert_eq!(bridge.try_trail(&target, cx), TrailReply::Rejected);
        }
        cx.global_mut::<Frames>().seen.push((n, revision, target));
        if n <= 3 {
            bridge.read_all(Point::Collapsed, show, cx);
            let frames = cx.global::<Frames>();
            tick(&frames.rig.upgrade().unwrap(), frames.button, &plugin, n + 2);
        }
    }

    let rig = Rc::new(Rig::new(cx));
    let kernel = &rig.world.kernel;
    let pages = kernel.plugins().iter().flat_map(|plugin| rig.bridge.entries(kernel, plugin)).collect();
    cx.update(|cx| cx.set_global(Frames { rig: Rc::downgrade(&rig), button, seen: Vec::new() }));
    rig.island.update(cx, |island, _, cx| {
        island.set_pages(pages, cx);
        for (plugin, key) in [(RUST, BASIC), (NODE, MULTI)] {
            assert!(island.trail_target(key).is_none());
            tick(&rig, button, plugin, 1);
        }
        rig.bridge.read_all(Point::Collapsed, show, cx);
        for plugin in [RUST, NODE] {
            tick(&rig, button, plugin, 2);
        }
        rig.bridge.read_all(Point::Collapsed, show, cx);
    }).unwrap();
    cx.run_until_parked();
    let seen = cx.update(|cx| std::mem::take(&mut cx.global_mut::<Frames>().seen));
    for (plugin, key) in [(RUST, BASIC), (NODE, MULTI)] {
        let frames: Vec<_> = seen.iter().filter(|(_, _, target)| target.key().as_ref() == key).collect();
        assert_eq!(frames.iter().map(|frame| frame.0).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
        assert!(frames.windows(2).all(|pair| pair[0].1 < pair[1].1));
        let last = rig.world.kernel.placed(Point::Collapsed).into_iter().find(|one| &*one.plugin == plugin).unwrap();
        assert_eq!(frames[4].1, last.revision);
        let current = rig.held(cx, key);
        assert_eq!(current, frames[4].2);
        assert!(current.id().interactive());
        for (_, _, old) in &frames[..4] {
            assert_ne!(old.id(), current.id());
            assert_eq!(rig.release(cx, old), TrailReply::Rejected);
        }
        assert!(rig.acts(plugin).is_empty());
    }
    let (action_key, page_key, other) = if button == RUST { (BASIC, MULTI, NODE) } else { (MULTI, BASIC, RUST) };
    let action = rig.held(cx, action_key);
    let open = rig.held(cx, page_key);
    assert_eq!(rig.release(cx, &action), TrailReply::Accepted);
    rig.island.update(cx, |island, window, cx| {
        assert!(!island.is_open());
        let TrailReply::Open(requested) = rig.bridge.try_trail(&open, cx) else { panic!() };
        assert_eq!(requested.as_ref(), page);
        island.open_at(Some(&requested), OpenedBy::Click, window, cx);
        assert!(island.is_open());
        assert_eq!(island.active_page().unwrap().as_ref(), page);
        island.fold(window, cx);
    }).unwrap();
    assert_eq!(rig.acts(button), [(slot(Point::Collapsed, "one#two"), Action::of(&"finish"))]);
    assert!(rig.acts(other).is_empty());
    assert!(rig.retries().is_empty());
    Rc::into_inner(rig).unwrap().finish(cx);
}
