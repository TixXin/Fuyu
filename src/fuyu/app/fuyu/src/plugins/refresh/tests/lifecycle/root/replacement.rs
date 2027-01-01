use super::*;

fn hold_invalid_reply(rig: &Rig, at: &At, cx: &mut TestAppContext) -> Msg {
    let kernel = &rig.world.kernel;
    let request = cx.update(|cx| rig.bridge.retry_piece(at, cx).unwrap());
    let job = Queued::capture(kernel, at, request, false).unwrap();
    let (serial, job, stopped) = rig.bridge.refresh.borrow_mut().schedule(at, job).unwrap();
    let tree = rig.runtime.block_on(job.draw(at, kernel, None, stopped)).unwrap();
    assert!(matches!(tree, Err(Issue::Invalid)));
    rig.frame(cx, &[(at, "l")]);
    Msg::Drawn { at: at.clone(), serial, request: Box::new(job.request), tree }
}

#[gpui::test]
fn an_old_root_error_cannot_retry_or_replace_a_same_version_card(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for after_install in [false, true] {
            let rig = Rig::with(cx, kind);
            rig.upgrade("first", kind, vec![fake::page(), unknown()], vec![]);
            rig.feed(cx);
            let card = piece("resize", WidgetSize::L);
            let at = surface_of(&card);
            cx.update(|cx| rig.bridge.showing(Place::Home, vec![card], cx));
            rig.frame(cx, &[(&at, "l")]);
            rig.success(&at, cx);
            let old = installed(&rig.world.kernel, &at).unwrap();
            let late = hold_invalid_reply(&rig, &at, cx);
            rig.upgrade("same-version", kind, vec![], vec![]);
            assert!(matching_install(&rig.world.kernel, &at, &old).is_none());

            let draw_new = |cx: &mut TestAppContext| {
                cx.update(|cx| rig.bridge.redraw_widgets(&at, cx));
                rig.frame(cx, &[(&at, "l")]);
                rig.success(&at, cx)
            };
            let current = after_install.then(|| {
                rig.bridge.refresh.borrow_mut().stop(ONE);
                draw_new(cx)
            });
            rig.bridge.inbox.unbounded_send(late).unwrap();
            rig.frame(cx, &[]);
            assert!(rig.bridge.failed.borrow().is_empty() && !rig.bridge.refresh.borrow().loading(&at));
            if let Some(version) = current {
                assert_eq!(rig.success(&at, cx), version);
            } else {
                draw_new(cx);
            }
            rig.finish(cx);
        }
    }
}
