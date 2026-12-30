use app_kernel::{
    Refusal, Status, SwitchAction::Enable, SwitchError::Conflict, SwitchOutcome::Enabled, SwitchStart::Requested,
};
use app_shell_ui::{Deed, Host, Standing};
use fuyu_api::Point;
use fuyu_view::Action;
use gpui::TestAppContext;
use tokio::runtime::Builder;

use super::{NODE, RUST, TARGETS, activity, fault, lock, mark, pair, roster, snapshot};
use crate::plugins::{bridge::At, failed::Issue, pages::standing};

#[gpui::test]
fn a_start_request_is_not_ready_and_a_late_retry_cannot_restart_a_recovered_plugin(cx: &mut TestAppContext) {
    let runtime = Builder::new_current_thread().enable_all().build().unwrap();
    for (id, _, other) in TARGETS {
        let (world, bridge) = runtime.block_on(pair());
        let untouched = activity(&world, other);
        runtime.block_on(async {
            world.kernel.turn_off(id, fault()).await.unwrap();
            lock(&world.fakes.refuse).push(Refusal::Suspended("cannot start".into()));
            let result = world.kernel.apply_plugin_switch(&snapshot(&world, id), Enable).await;
            assert_eq!(result, Ok(Enabled { written: true, start: Requested }));
            world.until(|w| matches!(w.kernel.status(id), Some(Status::Broken { .. }))).await;
        });
        assert_eq!(standing(&world.kernel.status(id).unwrap()), Some(Standing::Stuck));
        let before = mark(&world);
        let queued = bridge.prepare_retry(id).unwrap();
        cx.update(|cx| bridge.told(Deed::Retry { plugin: id.into() }, cx));
        cx.run_until_parked();
        runtime.block_on(world.up(id));
        cx.run_until_parked();
        assert_eq!(standing(&world.kernel.status(id).unwrap()), Some(Standing::Ready));
        assert_eq!(roster(&world), before.roster);
        assert_eq!(mark(&world).launches, before.launches + 1);
        assert_eq!(world.heard(id, "\"start\""), 2);
        assert_eq!(activity(&world, other), untouched);
        let recovered = mark(&world);
        assert_eq!(runtime.block_on(queued), Err(Conflict));
        assert_eq!(mark(&world), recovered);
        runtime.block_on(world.kernel.close());
    }
}

#[gpui::test]
fn a_view_retry_renders_only_the_failed_page_without_switching_either_plugin(cx: &mut TestAppContext) {
    let runtime = Builder::new_current_thread().enable_all().build().unwrap();
    let (world, _) = runtime.block_on(pair());
    let (bridge, island) = super::super::show_home(cx, &world);
    let at = At::new(NODE, Point::IslandPage, "main");
    cx.update(|cx| {
        bridge.view(&world.kernel, &at, cx);
        bridge.measured(&at, (400, 300), cx);
        bridge.shown.borrow_mut().insert(at.clone());
    });
    let before = mark(&world);
    let renders = world.heard(NODE, "\"render\"");
    let other = world.heard(RUST, "\"render\"");
    let _ = bridge.failed_tree(&at, Issue::Invalid);
    assert!(bridge.retry_failed(&at, &Action::of(&"retry-view")));
    cx.run_until_parked();
    runtime.block_on(world.kernel.command(NODE, "sync", None)).unwrap();
    cx.run_until_parked();
    assert_eq!(world.heard(NODE, "\"render\""), renders + 1);
    assert_eq!(world.heard(RUST, "\"render\""), other);
    assert_eq!(mark(&world), before);
    assert!(!bridge.failed.borrow().contains(&at));
    island.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
    runtime.block_on(world.kernel.close());
}
