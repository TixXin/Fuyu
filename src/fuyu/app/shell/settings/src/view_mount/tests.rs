mod fixture;
mod read_owner;
mod edit_request;

use std::collections::HashMap;

use app_kernel::{Status, Why};
use app_kit::form::{FormTyped, Value};
use fuyu_api::PluginRuntime::{Node, Rust};
use gpui::{SharedString, TestAppContext, VisualTestContext, WindowHandle, px, size};
use serde_json::json;

use super::{FormAction, Lang, Rc};
use crate::spec;
use fixture::{ID, KEY, Page, World, close, done, finish, start};

fn deliver(world: &World, page: WindowHandle<Page>, cx: &mut TestAppContext) {
    let next = start(page, cx);
    let node = world.runtime.block_on(next.render).unwrap();
    finish(page, cx, &next.load, Some(node));
    done(page, cx, true);
}

#[gpui::test]
fn a_queued_frame_cannot_reach_a_same_version_replacement_or_another_runtime(cx: &mut TestAppContext) {
    for (from, to) in [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)] {
        let world = World::new(cx, from);
        let page = world.open(cx, false);
        let old = start(page, cx);
        let slot = old.load.slot.upgrade().unwrap();
        let owner = slot.render_owner().unwrap();
        let manifest = world.kernel.plugins().pop().unwrap().manifest.unwrap();
        assert_eq!(owner.matches_manifest(&manifest), Some(true));
        world.install("second", to);
        assert!(slot.render_owner().is_none());
        assert!(world.runtime.block_on(old.render).is_none());
        finish(page, cx, &old.load, None);
        done(page, cx, false);
        world.counts(&[], 0);
        page.update(cx, |page, _, _| assert_eq!(page.requests.len(), 1)).unwrap();

        world.reload(page, cx);
        deliver(&world, page, cx);
        world.counts(&[("second", to)], 1);
        cx.update(|cx| {
            world.host.forget(ID, cx);
            world.host.prune(cx);
        });
        assert_eq!(world.mounted.borrow()[0], (page.window_id(), json!("saved")));
        finish(page, cx, &old.load, None);
        done(page, cx, true);
        close(page, cx);
    }
}

#[gpui::test]
fn a_decoded_frame_cannot_mount_after_uninstall_and_reinstall(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let world = World::new(cx, kind);
        let page = world.open(cx, false);
        let first = start(page, cx);
        let node = world.runtime.block_on(first.render).unwrap();
        world.counts(&[("first", kind)], 0);
        let original = std::sync::Arc::downgrade(&world.kernel.plugins().pop().unwrap().manifest.unwrap());
        world.runtime.block_on(world.kernel.uninstall(ID, false)).unwrap();
        world.wait(|| original.upgrade().is_none());
        world.install("second", kind);
        finish(page, cx, &first.load, Some(node));
        done(page, cx, false);
        world.counts(&[("first", kind)], 0);

        world.reload(page, cx);
        deliver(&world, page, cx);
        world.counts(&[("first", kind), ("second", kind)], 1);
        close(page, cx);
    }
}

#[gpui::test]
fn restoring_the_same_version_from_a_snapshot_is_a_new_installation(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let world = World::new(cx, kind);
        let page = world.open(cx, false);
        let first = start(page, cx);
        let original = first.load.slot.upgrade().unwrap().render_owner().unwrap();
        world.install("second", kind);
        let before = world.kernel.snapshots(ID).remove(0);
        world.runtime.block_on(world.kernel.go_back_to(ID, &before.name)).unwrap();
        world.wait(|| matches!(world.kernel.status(ID), Some(Status::Idle | Status::Running)));
        assert!(world.runtime.block_on(first.render).is_none());
        finish(page, cx, &first.load, None);
        done(page, cx, false);
        world.counts(&[], 0);

        world.reload(page, cx);
        deliver(&world, page, cx);
        let restored = page.update(cx, |page, _, _| page.slot().unwrap().render_owner().unwrap()).unwrap();
        assert_eq!(original.same_package(&restored), Some(false));
        world.counts(&[("first", kind)], 1);
        close(page, cx);
    }
}

#[gpui::test]
fn an_update_in_progress_revokes_both_queued_and_new_work(cx: &mut TestAppContext) {
    let world = World::new(cx, Rust);
    let page = world.open(cx, false);
    let pending = start(page, cx);
    let slot = pending.load.slot.upgrade().unwrap();
    world.during_update(|| {
        assert_eq!(world.kernel.status(ID), Some(Status::Updating));
        assert!(slot.render_owner().is_none());
        assert!(slot.render().is_none());
        assert!(world.runtime.block_on(pending.render).is_none());
        finish(page, cx, &pending.load, None);
        done(page, cx, false);
        world.counts(&[], 0);
    });
    world.reload(page, cx);
    deliver(&world, page, cx);
    world.counts(&[("trial", Node)], 1);
    close(page, cx);
}

#[gpui::test]
fn disabling_before_dispatch_or_after_the_reply_allows_only_a_new_load(cx: &mut TestAppContext) {
    for (kind, sent) in [(Rust, false), (Node, true)] {
        let world = World::new(cx, kind);
        let page = world.open(cx, false);
        let job = start(page, cx);
        let node = if sent {
            let node = world.runtime.block_on(job.render).unwrap();
            world.runtime.block_on(world.kernel.turn_off(ID, Why::User)).unwrap();
            Some(node)
        } else {
            world.runtime.block_on(world.kernel.turn_off(ID, Why::User)).unwrap();
            assert!(world.runtime.block_on(job.render).is_none());
            None
        };
        finish(page, cx, &job.load, node);
        done(page, cx, false);
        let mut expected = Vec::new();
        if sent { expected.push(("first", kind)); }
        world.counts(&expected, 0);
        world.runtime.block_on(world.kernel.turn_on(ID)).unwrap();
        world.wait(|| matches!(world.kernel.status(ID), Some(Status::Idle | Status::Running)));
        world.reload(page, cx);
        deliver(&world, page, cx);
        expected.push(("first", kind));
        world.counts(&expected, 1);
        close(page, cx);
    }
}

#[gpui::test]
fn an_old_success_and_failure_leave_a_new_ticket_pending(cx: &mut TestAppContext) {
    let world = World::new(cx, Node);
    let page = world.open(cx, false);
    let first = start(page, cx);
    let node = world.runtime.block_on(first.render).unwrap();
    let slot = first.load.slot.upgrade().unwrap();
    page.update(cx, |page, _, cx| {
        page.caption(Some("next"), cx);
        slot.redraw(cx);
    }).unwrap();
    cx.run_until_parked();
    let second = start(page, cx);
    assert_ne!(first.load.request, second.load.request);
    assert!(first.load.slot.ptr_eq(&second.load.slot));
    finish(page, cx, &first.load, Some(node));
    finish(page, cx, &first.load, None);
    assert!(cx.update(|cx| slot.pending(second.load.request, cx)));
    world.counts(&[("first", Node)], 0);
    let node = world.runtime.block_on(second.render).unwrap();
    finish(page, cx, &second.load, Some(node));
    world.counts(&[("first", Node), ("first", Node)], 1);
    assert_eq!(world.mounted.borrow()[0], (page.window_id(), json!("next")));
    done(page, cx, true);
    close(page, cx);
}

#[gpui::test]
fn two_windows_keep_separate_drafts_and_the_last_visible_copy(cx: &mut TestAppContext) {
    let world = World::new(cx, Rust);
    let entry = world.entry();
    let a = Page::open(entry.clone(), cx, false);
    let b = Page::open(entry, cx, false);
    let first = start(a, cx);
    let old = world.runtime.block_on(first.render).unwrap();
    let second = start(b, cx);
    assert_eq!(first.load.request, second.load.request);
    let fresh = world.runtime.block_on(second.render).unwrap();
    world.visible(&[true]);
    close(a, cx);
    b.update(cx, |page, _, cx| page.caption(Some("only b"), cx)).unwrap();
    finish(b, cx, &first.load, Some(old));
    assert!(cx.update(|cx| second.load.slot.upgrade().unwrap().pending(second.load.request, cx)));
    finish(b, cx, &second.load, Some(fresh));
    done(b, cx, true);
    world.counts(&[("first", Rust), ("first", Rust)], 1);
    assert_eq!(world.mounted.borrow()[0], (b.window_id(), json!("only b")));
    world.visible(&[true]);
    close(b, cx);
    world.visible(&[true, false]);
}

#[gpui::test]
fn duplicate_events_do_not_restart_the_same_load_and_preview_stays_local(cx: &mut TestAppContext) {
    let world = World::new(cx, Node);
    let page = world.open(cx, true);
    world.wait(|| world.kernel.status(ID) == Some(Status::Running));
    page.update(cx, |page, _, cx| {
        let request = page.slot().unwrap().request();
        assert!(page.form.read(cx).current(KEY, request));
        page.form.update(cx, |_, cx| {
            for _ in 0..2 { cx.emit(FormAction::Load { key: KEY.into(), request }); }
        });
    }).unwrap();
    world.mounted(cx, 1);
    world.counts(&[("first", Node)], 1);
    let original = page.update(cx, |page, _, _| page.slot().unwrap()).unwrap();
    for (index, value) in [Some("typed"), None].into_iter().enumerate() {
        page.update(cx, |page, _, cx| page.caption(value, cx)).unwrap();
        world.mounted(cx, index + 2);
    }
    page.update(cx, |page, window, cx| page.show(Lang::Zh, window, cx)).unwrap();
    world.mounted(cx, 4);
    world.counts(&[("first", Node); 4], 4);
    let drafts: Vec<_> = world.mounted.borrow().iter().map(|(_, caption)| caption.clone()).collect();
    assert_eq!(drafts, [json!("saved"), json!("typed"), json!("saved"), json!("saved")]);
    assert_eq!(world.kernel.settings(ID).unwrap()["caption"], json!("saved"));
    page.update(cx, |page, _, _| assert!(Rc::ptr_eq(&original, &page.slot().unwrap()))).unwrap();
    world.visible(&[true]);
    close(page, cx);
    world.visible(&[true, false]);
}

#[gpui::test]
fn stale_input_and_resized_fields_wait_for_a_fresh_entry(cx: &mut TestAppContext) {
    for resize in [false, true] {
        let world = World::new(cx, Rust);
        let page = world.open(cx, true);
        world.mounted(cx, 1);
        let original = world.kernel.plugins().pop().unwrap().manifest.unwrap();
        world.install("second", Rust);
        if resize {
            let visual = VisualTestContext::from_window(page.into(), cx);
            visual.simulate_resize(size(px(643.0), px(900.0)));
        } else {
            page.update(cx, |page, _, cx| page.caption(Some("old input"), cx)).unwrap();
        }
        cx.run_until_parked();
        done(page, cx, false);
        world.counts(&[("first", Rust)], 1);
        let count = page.update(cx, |page, _, cx| {
            assert!(page.slot().is_none());
            if resize { assert_ne!(page.requests[0].width, page.requests.last().unwrap().width); }
            page.form.update(cx, |form, cx| form.retry(KEY, cx));
            page.requests.len()
        }).unwrap();
        cx.run_until_parked();
        done(page, cx, false);
        page.update(cx, |page, _, _| assert_eq!(page.requests.len(), count + 1)).unwrap();
        world.counts(&[("first", Rust)], 1);
        drop(original);
        world.reload(page, cx);
        world.mounted(cx, 2);
        world.counts(&[("first", Rust), ("second", Rust)], 2);
        assert_eq!(world.mounted.borrow()[1], (page.window_id(), json!("saved")));
        close(page, cx);
    }
}

#[gpui::test]
fn another_kernel_cannot_take_over_a_decoded_tree(cx: &mut TestAppContext) {
    let world = World::new(cx, Rust);
    let page = world.open(cx, false);
    let first = start(page, cx);
    let node = world.runtime.block_on(first.render).unwrap();
    let other = World::new(cx, Rust);
    finish(page, cx, &first.load, Some(node));
    done(page, cx, false);
    world.counts(&[("first", Rust)], 0);
    other.counts(&[], 0);
    other.reload(page, cx);
    deliver(&other, page, cx);
    other.counts(&[("first", Rust)], 1);
    close(page, cx);
}

#[gpui::test]
fn replacing_an_unsent_request_and_closing_a_window_cancel_only_their_own_work(cx: &mut TestAppContext) {
    let world = World::new(cx, Rust);
    let page = world.open(cx, false);
    let first = start(page, cx);
    page.update(cx, |page, _, cx| page.slot().unwrap().redraw(cx)).unwrap();
    cx.run_until_parked();
    let second = start(page, cx);
    let other = world.open(cx, false);
    let closed = start(other, cx);
    close(other, cx);
    assert!(world.runtime.block_on(closed.render).is_none());
    assert!(world.runtime.block_on(first.render).is_none());
    finish(page, cx, &first.load, None);
    world.counts(&[], 0);
    let node = world.runtime.block_on(second.render).unwrap();
    finish(page, cx, &second.load, Some(node));
    done(page, cx, true);
    world.counts(&[("first", Rust)], 1);
    close(page, cx);
}

#[gpui::test]
fn failed_load_stays_settled_until_the_user_retries(cx: &mut TestAppContext) {
    let world = World::new(cx, Node);
    let page = world.open(cx, false);
    let first = start(page, cx);
    let old = world.runtime.block_on(first.render).unwrap();
    page.update(cx, |page, _, _| page.entries[0].values.blocks[0].watch.clear()).unwrap();
    finish(page, cx, &first.load, Some(old));
    done(page, cx, false);
    world.counts(&[("first", Node)], 0);
    page.update(cx, |page, _, cx| {
        assert_eq!(page.requests.len(), 1);
        page.entries[0].values.blocks[0].watch.push("caption".into());
        page.form.update(cx, |form, cx| form.retry(KEY, cx));
    }).unwrap();
    cx.run_until_parked();
    let retry = start(page, cx);
    finish(page, cx, &first.load, None);
    let node = world.runtime.block_on(retry.render).unwrap();
    finish(page, cx, &retry.load, Some(node));
    done(page, cx, true);
    world.counts(&[("first", Node); 2], 1);
    close(page, cx);
}

#[gpui::test]
fn an_explicit_host_reloads_a_view_without_attaching_preview_values(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let world = World::new(cx, kind);
        world.install("view", kind);
        let page = world.open(cx, false);
        cx.update(|cx| super::ViewHost::provide(cx, |_| None));
        page.update(cx, |page, window, cx| {
            page.caption(Some("local"), cx);
            page.views.listen(&page.form, window, cx, |page, _| Some(page.view()), Some(world.host.clone()));
        }).unwrap();
        world.mounted(cx, 1);
        let previous = page.update(cx, |page, _, _| page.slot().unwrap()).unwrap();
        world.reload(page, cx);
        done(page, cx, true);
        world.counts(&[("view", kind)], 1);
        page.update(cx, |page, _, cx| {
            assert!(Rc::ptr_eq(&previous, &page.slot().unwrap()));
            page.form.update(cx, |form, cx| form.retry(KEY, cx));
        }).unwrap();
        world.mounted(cx, 2);
        assert!(previous.render_owner().is_none());
        world.counts(&[("view", kind); 2], 2);
        assert!(world.mounted.borrow().iter().all(|(_, value)| value.is_null()));
        close(page, cx);
    }
}

#[gpui::test]
fn reopening_a_window_transfers_edit_ownership_to_the_new_slot(cx: &mut TestAppContext) {
    let world = World::new(cx, Rust);
    let a = world.open(cx, false);
    let first = start(a, cx);
    let node = world.runtime.block_on(first.render).unwrap();
    finish(a, cx, &first.load, Some(node));
    assert!(a.update(cx, |page, _, _| page.slot().unwrap().accepts_edit()).unwrap());

    let b = world.open(cx, false);
    let second = start(b, cx);
    let node = world.runtime.block_on(second.render).unwrap();
    finish(b, cx, &second.load, Some(node));
    assert!(a.update(cx, |page, _, _| page.slot().unwrap().accepts_edit()).unwrap());
    assert!(!b.update(cx, |page, _, _| page.slot().unwrap().accepts_edit()).unwrap());

    close(a, cx);
    assert!(b.update(cx, |page, _, _| page.slot().unwrap().accepts_edit()).unwrap());
    close(b, cx);

    let c = world.open(cx, false);
    let third = start(c, cx);
    let node = world.runtime.block_on(third.render).unwrap();
    finish(c, cx, &third.load, Some(node));
    assert!(c.update(cx, |page, _, _| page.slot().unwrap().accepts_edit()).unwrap());
    close(c, cx);
}

#[gpui::test]
fn table_cell_form_typed_redraws_preview_with_draft(cx: &mut TestAppContext) {
    let world = World::new(cx, Rust);
    world.put("table-preview", Rust, &format!(
        "id = \"{ID}\"\n\
        points = [{{kind=\"settings.page/v2\", id=\"sample\", title={{zh=\"预览\", en=\"Preview\"}}}}]\n\
        settings = [{{key=\"hosts\", kind=\"list\", id_key=\"id\", default=[{{id=\"a\", name=\"one\"}}], item_fields=[{{key=\"id\", kind=\"text\", default=\"\", title={{zh=\"ID\", en=\"ID\"}}}}, {{key=\"name\", kind=\"text\", default=\"\", title={{zh=\"名称\", en=\"Name\"}}}}], title={{zh=\"主机\", en=\"Hosts\"}}}}]\n\
        settings_blocks = [{{id=\"swatch\", kind=\"preview\", view_id=\"sample\", watch=[\"hosts\"], height=160}}]"
    ));
    let page = world.open(cx, true);
    world.mounted(cx, 1);
    let mut drafts = HashMap::new();
    drafts.insert(spec::key(ID, "hosts"), json!([{"id": "a", "name": "edited"}]));
    page.update(cx, |page, _, _| {
        let preview = page.view().with_tables(&drafts).preview(&page.entries[0], &page.entries[0].values.blocks[0]);
        assert_eq!(preview.unwrap()["hosts"][0]["name"], json!("edited"));
    }).unwrap();
    let before = page.update(cx, |page, _, _| page.requests.len()).unwrap();
    page.update(cx, |page, _, cx| {
        let key: SharedString = format!("record {} 1:a name", spec::key(ID, "hosts")).into();
        page.form.update(cx, |_, cx| cx.emit(FormTyped { key, value: Some(Value::Text("edited".into())) }));
    }).unwrap();
    cx.run_until_parked();
    assert!(page.update(cx, |page, _, _| page.requests.len()).unwrap() > before);
    close(page, cx);
}
