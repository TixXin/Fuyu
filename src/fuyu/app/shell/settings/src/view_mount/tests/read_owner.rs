use std::sync::Arc;

use app_kit::{Lang, form::FormSpec};
use fuyu_api::PluginRuntime::{Node, Rust};
use gpui::{TestAppContext, VisualTestContext, WindowHandle, px, size};
use serde_json::json;

use super::fixture::{ID, KEY, Page, TARGET, World, close, done};
use crate::{Entry, Store, spec, view_mount::ViewHost};

fn read(world: &World) -> Entry {
    let mut entries = Store::read(world.kernel.as_ref());
    assert_eq!(entries.len(), 1);
    entries.pop().unwrap()
}

fn settled(page: WindowHandle<Page>, cx: &mut TestAppContext, loads: usize, active: bool) {
    cx.run_until_parked();
    page.update(cx, |page, _, _| assert_eq!(page.requests.len(), loads)).unwrap();
    done(page, cx, active);
}

fn leave(page: WindowHandle<Page>, cx: &mut TestAppContext) {
    page.update(cx, |page, window, cx| {
        page.views.respec(&page.form, FormSpec::default(), &page.entries, Lang::En, window, cx);
    }).unwrap();
    cx.run_until_parked();
}

fn show(page: WindowHandle<Page>, cx: &mut TestAppContext, entry: Entry) {
    page.update(cx, |page, window, cx| {
        page.entries = vec![entry];
        page.typed.clear();
        page.show(Lang::En, window, cx);
    }).unwrap();
    cx.run_until_parked();
}

#[gpui::test]
fn the_first_form_cannot_borrow_a_replacement_even_with_identical_read_times(cx: &mut TestAppContext) {
    for (from, to) in [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)] {
        let world = World::new(cx, from);
        let original = world.fresh();
        let old = &original.facts.entries[0];
        world.install("second", to);
        let page = Page::open(old.clone(), cx, true);
        settled(page, cx, 1, false);
        show(page, cx, old.clone());
        settled(page, cx, 1, false);
        page.update(cx, |page, _, cx| {
            page.form.update(cx, |form, cx| form.retry(KEY, cx));
        }).unwrap();
        settled(page, cx, 2, false);
        world.counts(&[], 0);
        world.notifications(&[]);

        let mut new = world.fresh().facts.entries.remove(0);
        new.values.read_at = old.values.read_at;
        show(page, cx, new);
        world.mounted(cx, 1);
        settled(page, cx, 3, true);
        show(page, cx, read(&world));
        settled(page, cx, 3, true);
        world.counts(&[("second", to)], 1);
        world.notifications(&[("second", true)]);
        close(page, cx);
        world.notifications(&[("second", true), ("second", false)]);
    }
}

#[gpui::test]
fn returning_without_a_read_cannot_disturb_the_window_showing_the_new_package(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let world = World::new(cx, kind);
        let original = Arc::downgrade(&world.kernel.plugins().pop().unwrap().manifest.unwrap());
        let first = Page::open(read(&world), cx, true);
        world.mounted(cx, 1);
        settled(first, cx, 1, true);
        leave(first, cx);
        settled(first, cx, 1, false);
        world.notifications(&[("first", true), ("first", false)]);
        world.counts(&[("first", kind)], 1);
        world.runtime.block_on(world.kernel.uninstall(ID, false)).unwrap();
        world.wait(|| original.upgrade().is_none());
        world.install("second", kind);

        let second = Page::open(read(&world), cx, true);
        world.mounted(cx, 2);
        settled(second, cx, 1, true);
        let live = second.update(cx, |page, _, _| page.slot().unwrap()).unwrap();
        let visible = [("first", true), ("first", false), ("second", true)];
        world.notifications(&visible);
        first.update(cx, |page, window, cx| page.show(Lang::En, window, cx)).unwrap();
        settled(first, cx, 2, false);
        settled(second, cx, 1, true);
        world.counts(&[("first", kind), ("second", kind)], 2);
        world.notifications(&visible);

        show(first, cx, read(&world));
        world.mounted(cx, 3);
        settled(first, cx, 3, true);
        world.counts(&[("first", kind), ("second", kind), ("second", kind)], 3);
        close(first, cx);
        assert!(live.render_owner().is_some());
        second.update(cx, |page, _, cx| page.caption(Some("other window"), cx)).unwrap();
        world.mounted(cx, 4);
        settled(second, cx, 2, true);
        assert_eq!(world.mounted.borrow()[3], (second.window_id(), json!("other window")));
        world.counts(&[("first", kind), ("second", kind), ("second", kind), ("second", kind)], 4);
        world.notifications(&visible);
        close(second, cx);
        world.notifications(&[("first", true), ("first", false), ("second", true), ("second", false)]);
    }
}

#[gpui::test]
fn an_unmounted_form_keeps_its_read_owner_when_the_host_arrives_late(cx: &mut TestAppContext) {
    for (delayed, replaced) in [(false, true), (true, true), (true, false)] {
        let world = World::new(cx, Node);
        let original = world.fresh();
        if delayed { cx.update(|cx| ViewHost::provide(cx, |_| None)); }
        let page = Page::open(original.facts.entries[0].clone(), cx, false);
        page.update(cx, |page, _, cx| {
            assert_eq!(page.requests.len(), 1);
            assert!(page.form.read(cx).current(KEY, page.requests[0]));
            assert!(page.slot().is_none());
        }).unwrap();
        if replaced { world.install("second", Node); }
        page.update(cx, |page, window, cx| {
            page.views.listen(&page.form, window, cx, |page, _| Some(page.view()), Some(world.host.clone()));
        }).unwrap();
        if !replaced {
            world.mounted(cx, 1);
            settled(page, cx, 2, true);
            world.counts(&[("first", Node)], 1);
            close(page, cx);
            world.notifications(&[("first", true), ("first", false)]);
            continue;
        }
        settled(page, cx, 2, false);
        world.counts(&[], 0);
        world.notifications(&[]);
        show(page, cx, read(&world));
        world.mounted(cx, 1);
        settled(page, cx, 3, true);
        world.counts(&[("second", Node)], 1);
        close(page, cx);
        world.notifications(&[("second", true), ("second", false)]);
    }
}

#[gpui::test]
fn a_reread_retires_the_unclaimed_request_even_when_its_revision_matches(cx: &mut TestAppContext) {
    let world = World::new(cx, Rust);
    let old = read(&world);
    let page = Page::open(old.clone(), cx, false);
    let first = page.update(cx, |page, _, cx| {
        let request = page.requests[0];
        assert!(page.form.read(cx).current(KEY, request));
        request
    }).unwrap();
    world.install("second", Rust);
    let mut new = read(&world);
    new.values.read_at = old.values.read_at;
    show(page, cx, new);
    page.update(cx, |page, _, cx| {
        assert_eq!(page.requests.len(), 2);
        assert!(!page.form.read(cx).current(KEY, first));
        page.form.update(cx, |form, cx| form.loaded(KEY, first, None, cx));
        assert!(page.form.read(cx).current(KEY, page.requests[1]));
    }).unwrap();
    world.counts(&[], 0);
    world.notifications(&[]);
    super::deliver(&world, page, cx);
    settled(page, cx, 2, true);
    world.counts(&[("second", Rust)], 1);
    close(page, cx);
    world.notifications(&[("second", true), ("second", false)]);
}

#[gpui::test]
fn a_static_preview_and_another_kernel_cannot_claim_an_installed_view(cx: &mut TestAppContext) {
    let world = World::new(cx, Rust);
    let installed = world.kernel.plugins().pop().unwrap().manifest.unwrap();
    let preview = Entry::from_manifest(installed.as_ref(), world.kernel.settings(ID), true);
    assert_eq!(preview.plugin_views().next().unwrap().0.as_ref(), KEY);
    let sample = Page::open(preview, cx, true);
    settled(sample, cx, 1, false);
    close(sample, cx);
    let old = world.entry();
    let other = World::new(cx, Rust);
    let page = Page::open(old, cx, true);
    settled(page, cx, 1, false);
    world.counts(&[], 0);
    world.notifications(&[]);
    other.counts(&[], 0);
    other.notifications(&[]);
    other.reload(page, cx);
    other.mounted(cx, 1);
    settled(page, cx, 2, true);
    other.counts(&[("first", Rust)], 1);
    close(page, cx);
    other.notifications(&[("first", true), ("first", false)]);
}

fn show_target(page: WindowHandle<Page>, cx: &mut TestAppContext, entries: Vec<Entry>) {
    page.update(cx, |page, window, cx| {
        page.entries = entries;
        let sections = spec::sections(&page.entries, Lang::En).into_iter()
            .filter_map(|(id, section)| (id == TARGET).then_some(section)).collect::<Vec<_>>();
        assert!(sections.iter().flat_map(|s| &s.fields).any(|field| field.key.as_ref() == KEY));
        let made = FormSpec { sections, ..FormSpec::default() };
        page.views.respec(&page.form, made, &page.entries, Lang::En, window, cx);
    }).unwrap();
    cx.run_until_parked();
}

#[gpui::test]
fn a_block_on_another_category_belongs_to_the_provider_alone(cx: &mut TestAppContext) {
    let world = World::new(cx, Node);
    world.install_target("target-a");
    world.install_provider("provider-a");
    let original = world.fresh();
    let target = original.facts.entries.iter().find(|entry| entry.plugin == TARGET).unwrap();
    world.install_target("target-b");
    let page = Page::open(target.clone(), cx, true);
    show_target(page, cx, original.facts.entries.clone());
    world.mounted(cx, 1);
    settled(page, cx, 1, true);
    world.counts(&[("provider-a", Node)], 1);
    leave(page, cx);
    let hidden = [("provider-a", true), ("provider-a", false)];
    world.notifications(&hidden);

    let before = world.fresh();
    world.install_provider("provider-b");
    show_target(page, cx, before.facts.entries.clone());
    settled(page, cx, 2, false);
    world.counts(&[("provider-a", Node)], 1);
    world.notifications(&hidden);
    show_target(page, cx, world.fresh().facts.entries);
    world.mounted(cx, 2);
    settled(page, cx, 3, true);
    world.counts(&[("provider-a", Node), ("provider-b", Node)], 2);
    close(page, cx);
    world.notifications(&[("provider-a", true), ("provider-a", false), ("provider-b", true), ("provider-b", false)]);
}

#[gpui::test]
fn a_live_read_survives_wakeup_language_input_and_resize(cx: &mut TestAppContext) {
    let world = World::new(cx, Rust);
    let page = Page::open(read(&world), cx, true);
    world.mounted(cx, 1);
    page.update(cx, |page, window, cx| page.show(Lang::Zh, window, cx)).unwrap();
    world.mounted(cx, 2);
    page.update(cx, |page, _, cx| page.caption(Some("draft"), cx)).unwrap();
    world.mounted(cx, 3);
    world.notifications(&[("first", true)]);
    let visual = VisualTestContext::from_window(page.into(), cx);
    visual.simulate_resize(size(px(643.0), px(900.0)));
    world.mounted(cx, 4);
    settled(page, cx, 4, true);
    page.update(cx, |page, _, _| assert_ne!(page.requests[0].width, page.requests[3].width)).unwrap();
    assert_eq!(world.mounted.borrow()[3], (page.window_id(), json!("draft")));
    world.counts(&[("first", Rust); 4], 4);
    close(page, cx);
    world.notifications(&[("first", true), ("first", false), ("first", true), ("first", false)]);
}
