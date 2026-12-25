use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use app_kernel::{News, Status};
use fuyu_api::{Frame, Inbound, Surface};
use gpui::TestAppContext;

use crate::{
    asks::{Rig, point, searching},
    fake,
};

static MAY_START: AtomicBool = AtomicBool::new(false);

fn starting_when_allowed() -> fake::Act {
    let mut then = searching();
    Box::new(move |message, out| {
        while matches!(message, Inbound::Start(_)) && !MAY_START.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(1));
        }
        then(message, out)
    })
}

fn frame_keeping_back_running(rig: &mut Rig, cx: &mut TestAppContext, kept: &mut Vec<News>) -> String {
    let all: Vec<News> = fake::lock(&rig.world.news).drain(..).collect();
    for news in all {
        if matches!(news, News::Status { status: Status::Running, .. }) {
            kept.push(news);
        } else {
            rig.told(cx, news);
        }
    }
    cx.run_until_parked();
    rig.window.executor().advance_clock(Duration::from_millis(16));
    rig.window.update(|window, _| window.refresh());
    rig.window.run_until_parked();
    rig.window.update(|window, _| window.last_a11y_tree_update().map(|tree| format!("{:?}", tree.nodes)).unwrap_or_default())
}

fn holder(rig: &mut Rig) -> Option<String> {
    rig.window.update(|window, _| {
        let tree = window.last_a11y_tree_update().expect("a tree");
        tree.nodes.iter().find(|(id, _)| *id == tree.focus).and_then(|(_, node)| node.label().map(str::to_owned))
    })
}

#[gpui::test]
fn a_page_drawn_before_the_island_hears_that_its_plugin_runs_still_gives_its_box_the_keyboard(cx: &mut TestAppContext) {
    let page = [point("island.page/v2", "main", "")];
    let mut rig = Rig::with(cx, starting_when_allowed, &[("@a/one", &page)], |_| {});
    rig.ready(cx);
    rig.open(cx, "@a/one#main");
    rig.see(cx, "the loading view", |frame, _| frame.contains("加载中"));
    MAY_START.store(true, Ordering::Release);
    let mut kept = Vec::new();
    let began = Instant::now();
    while kept.is_empty() {
        frame_keeping_back_running(&mut rig, cx, &mut kept);
        assert!(began.elapsed() < Duration::from_secs(20), "the plugin did not start");
        std::thread::sleep(Duration::from_millis(5));
    }
    let asked_after_the_island = rig.world.kernel.render("@a/one", Surface::page("main"), Frame { width: 640, height: 360, dark: true });
    rig.runtime.block_on(asked_after_the_island).expect("a page");
    let mut frame = String::new();
    for _ in 0..3 {
        frame = frame_keeping_back_running(&mut rig, cx, &mut kept);
    }
    assert!(frame.contains("加载中") && !frame.contains("搜索"), "{frame}");
    for news in kept {
        rig.told(cx, news);
    }
    rig.see(cx, "the page", |frame, _| frame.contains("搜索"));
    rig.frame(cx);
    assert_eq!(holder(&mut rig).as_deref(), Some("搜索"));
    rig.close(cx);
}
