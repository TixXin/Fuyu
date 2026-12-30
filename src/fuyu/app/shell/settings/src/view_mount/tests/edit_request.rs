use std::{cell::Cell, rc::Rc};

use app_kit::{Lang, Spec, Theme};
use fuyu_api::PluginRuntime::{Node, Rust};
use gpui::{IntoElement, TestAppContext, div};

use super::{deliver, fixture::{KEY, Page, World, close, done, finish, start}};
use crate::view_mount::ViewHost;

#[gpui::test]
fn redraw_retires_the_draw_before_the_load_subscriber_runs(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let world = World::new(cx, kind);
        let page = world.open(cx, true);
        world.mounted(cx, 1);
        let slot = page.update(cx, |page, _, _| page.slot().unwrap()).unwrap();
        let a = slot.request();
        page.update(cx, |page, _, cx| {
            assert!(slot.showing(a, cx));
            assert!(!page.form.read(cx).current(KEY, a));
            slot.redraw(cx);
            assert_eq!(page.requests, [a]);
            assert_eq!(slot.request(), a);
            assert!(slot.accepts_edit());
            assert!(!slot.showing(a, cx));
        }).unwrap();

        let b = slot.request();
        assert_ne!(a, b);
        page.update(cx, |page, _, cx| {
            assert_eq!(page.requests, [a, b]);
            assert!(slot.pending(b, cx));
            assert!(!slot.showing(a, cx));
            assert!(!slot.showing(b, cx));
        }).unwrap();
        world.mounted(cx, 2);
        cx.update(|cx| {
            assert!(slot.showing(b, cx));
            assert!(!slot.pending(b, cx));
            assert!(!slot.showing(a, cx));
        });
        world.counts(&[("first", kind); 2], 2);
        close(page, cx);
    }
}

#[gpui::test]
fn building_the_draw_does_not_yet_accept_edits(cx: &mut TestAppContext) {
    let world = World::new(cx, Rust);
    let mounts = Rc::new(Cell::new(0));
    let count = mounts.clone();
    let host = ViewHost::new(world.kernel.clone(), move |slot, _, _, _, cx| {
        assert!(slot.pending(slot.request(), cx));
        assert!(!slot.showing(slot.request(), cx));
        count.set(count.get() + 1);
        Some(Rc::new(|_, _| div().into_any_element()))
    });
    cx.update(|cx| ViewHost::provide(cx, move |_| Some(host.clone())));
    let page = world.open(cx, false);
    deliver(&world, page, cx);
    let slot = page.update(cx, |page, _, _| page.slot().unwrap()).unwrap();
    cx.update(|cx| slot.redraw(cx));
    deliver(&world, page, cx);
    assert_eq!(mounts.get(), 2);
    assert!(cx.update(|cx| slot.showing(slot.request(), cx)));
    close(page, cx);
}

#[gpui::test]
fn returning_to_the_first_language_never_restores_either_earlier_ticket(cx: &mut TestAppContext) {
    let world = World::new(cx, Rust);
    let page = world.open(cx, false);
    deliver(&world, page, cx);
    let slot = page.update(cx, |page, _, _| page.slot().unwrap()).unwrap();
    let first = slot.request();
    page.update(cx, |page, window, cx| page.show(Lang::Zh, window, cx)).unwrap();
    let middle = start(page, cx);
    let late = world.runtime.block_on(middle.render).unwrap();
    page.update(cx, |page, window, cx| page.show(Lang::En, window, cx)).unwrap();
    let last = start(page, cx);
    let current = last.load.request;
    assert_ne!(first, current);
    assert_ne!(middle.load.request, current);
    assert!(cx.update(|cx| slot.pending(current, cx) && !slot.showing(current, cx)));
    let node = world.runtime.block_on(last.render).unwrap();
    finish(page, cx, &last.load, Some(node));
    finish(page, cx, &middle.load, Some(late));
    finish(page, cx, &middle.load, None);
    page.update(cx, |page, _, cx| {
        assert!(slot.showing(current, cx));
        let form = page.form.read(cx);
        assert!(!form.showing(KEY, first));
        assert!(!form.showing(KEY, middle.load.request));
        assert!(!form.showing("another", current));
        let mut other = current;
        other.width += 1;
        assert!(!form.showing(KEY, other));
        other = current;
        other.height += 1;
        assert!(!form.showing(KEY, other));
        other = current;
        other.dark = !current.dark;
        assert!(!form.showing(KEY, other));
    }).unwrap();
    world.counts(&[("first", Rust); 3], 2);
    close(page, cx);
}

#[gpui::test]
fn neither_failure_nor_retry_counts_as_installed_content(cx: &mut TestAppContext) {
    let world = World::new(cx, Node);
    let page = world.open(cx, false);
    deliver(&world, page, cx);
    let old = page.update(cx, |page, _, _| page.slot().unwrap()).unwrap();
    cx.update(|cx| old.redraw(cx));
    let failed = start(page, cx);
    finish(page, cx, &failed.load, None);
    done(page, cx, false);
    page.update(cx, |page, _, cx| {
        assert!(!page.form.read(cx).showing(KEY, failed.load.request));
        assert!(!old.showing(failed.load.request, cx));
        page.form.update(cx, |form, cx| form.retry(KEY, cx));
    }).unwrap();
    cx.run_until_parked();
    deliver(&world, page, cx);
    page.update(cx, |page, _, cx| {
        let slot = page.slot().unwrap();
        assert!(!Rc::ptr_eq(&old, &slot));
        assert!(slot.showing(slot.request(), cx));
        page.form.update(cx, |form, cx| form.retry(KEY, cx));
        assert!(!slot.showing(slot.request(), cx));
        assert!(!slot.accepts_edit());
    }).unwrap();
    world.counts(&[("first", Node); 2], 2);
    close(page, cx);
}

#[gpui::test]
fn matching_requests_belong_only_to_their_own_live_form(cx: &mut TestAppContext) {
    let world = World::new(cx, Rust);
    let mut entry = world.entry();
    let a = Page::open(entry.clone(), cx, false);
    let b = Page::open(entry.clone(), cx, false);
    deliver(&world, a, cx);
    deliver(&world, b, cx);
    let first = a.update(cx, |page, _, _| page.slot().unwrap()).unwrap();
    let second = b.update(cx, |page, _, _| page.slot().unwrap()).unwrap();
    let request = first.request();
    assert_eq!(request, second.request());
    entry.values.read_at = None;
    let other = Page::open(entry, cx, false);
    let different_revision = other.update(cx, |page, _, _| page.requests[0]).unwrap();
    assert_ne!(request, different_revision);
    b.update(cx, |page, _, cx| assert!(!page.form.read(cx).showing(KEY, different_revision))).unwrap();
    close(other, cx);
    cx.update(|cx| {
        first.redraw(cx);
        assert!(!first.showing(request, cx));
        assert!(second.showing(request, cx));
        assert!(first.accepts_edit());
        assert!(!second.accepts_edit());
    });
    close(a, cx);
    cx.update(|cx| {
        assert!(!first.showing(request, cx));
        assert!(second.showing(request, cx));
        assert!(second.accepts_edit());
    });
    close(b, cx);
    assert!(!cx.update(|cx| second.showing(request, cx)));
}

#[gpui::test]
fn a_font_change_and_a_plain_reread_keep_the_same_draw(cx: &mut TestAppContext) {
    let world = World::new(cx, Node);
    let page = world.open(cx, false);
    deliver(&world, page, cx);
    let slot = page.update(cx, |page, _, _| page.slot().unwrap()).unwrap();
    let request = slot.request();
    cx.update(|cx| Theme::new(&Spec { font_scale: 0.9, ..Spec::default() }).install(cx));
    cx.run_until_parked();
    assert!(cx.update(|cx| slot.showing(request, cx)));
    world.reload(page, cx);
    page.update(cx, |page, _, cx| {
        assert_eq!(page.requests, [request]);
        assert!(slot.showing(request, cx));
        assert!(slot.accepts_edit());
    }).unwrap();
    world.counts(&[("first", Node)], 1);
    close(page, cx);
}
