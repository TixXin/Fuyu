use std::time::Instant;

use app_kernel::Kernel;
use app_kit::{Spec, install};
use fuyu_api::{Inbound, PAGE_NSH, PageMisfit, Point};
use fuyu_contracts_island::OpenInstance;
use gpui::TestAppContext;
use tokio::runtime::{Builder, Runtime};

use super::*;
use crate::{page_program::PageProgram, offer::fake::{World, plain}, plugins::bridge::At};

const ID: &str = "@a/board";
const POINTS: &str = r#"points = [{ kind = "plugin-window/v1", id = "board", title = { zh = "板", en = "Board" }, native_page = "assets/board/main.js", nsh = "NSH" }]"#;

fn setup(cx: &mut TestAppContext) -> (Runtime, World, Rc<Bridge>) {
    setup_with(PAGE_NSH, cx)
}

fn setup_with(nsh: &str, cx: &mut TestAppContext) -> (Runtime, World, Rc<Bridge>) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let runtime = Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(async {
        let world = World::new();
        world.fakes.script("views", || plain(&[], |message, out| {
            if let Inbound::Command { id, .. } = message { out.done(*id, json!(null)); }
            Ok(())
        }));
        world.install(ID, "views", &POINTS.replace("NSH", nsh)).await;
        world.up(ID).await;
        world
    });
    let (bridge, _) = Bridge::new(false);
    bridge.kernel.replace(Some(world.kernel.clone()));
    (runtime, world, bridge)
}

fn close(runtime: &Runtime, kernel: &Kernel) {
    runtime.block_on(kernel.close());
}

#[gpui::test]
fn without_the_page_program_the_plugin_draws_its_own_window(cx: &mut TestAppContext) {
    let (runtime, world, bridge) = setup(cx);
    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let host = cx.update(|cx| bridge.show_window(ID, request, true, cx)).unwrap();
    assert!(host.page.borrow().is_none());
    assert!(bridge.popup(&At::new(ID, Point::Window, "board")).is_some());
    cx.update(|cx| bridge.close_popup(ID, "board", cx));
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn a_page_program_that_does_not_start_leaves_a_window_that_says_so(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (runtime, world, bridge) = setup(cx);
    let program = PageProgram::given(std::env::temp_dir().join("no-such-page-program"));
    bridge.runs_native_pages_with(std::sync::Arc::new(program.into()));
    let request = OpenInstance { window: "board".into(), ..Default::default() };
    let host = cx.update(|cx| bridge.show_window(ID, request, true, cx)).unwrap();
    let at = At::new(ID, Point::Window, "board");
    assert!(bridge.runs_page(&at) && bridge.is_web_window(&at));
    let start = Instant::now();
    while host.trouble.get().is_none() {
        assert!(start.elapsed() < Duration::from_secs(10), "nothing was said");
        std::thread::sleep(Duration::from_millis(5));
        cx.run_until_parked();
    }
    assert!(!bridge.runs_page(&at) && bridge.popup(&at).is_some() && bridge.is_web_window(&at));
    assert!(host.page.borrow().is_none() && !host.info.borrow().closed);
    cx.update(|cx| bridge.close_popup(ID, "board", cx));
    assert!(bridge.popups.borrow().is_empty());
    close(&runtime, &world.kernel);
}

#[gpui::test]
fn a_page_made_for_another_fuyu_leaves_a_window_that_says_who_has_to_update(cx: &mut TestAppContext) {
    for (nsh, why) in [("99.0.0", PageMisfit::TooNew), ("0.1.0", PageMisfit::TooOld)] {
        let (runtime, world, bridge) = setup_with(nsh, cx);
        bridge.runs_native_pages_with(std::sync::Arc::new(PageProgram::given(std::env::temp_dir().join("no-such-page-program")).into()));
        let request = OpenInstance { window: "board".into(), ..Default::default() };
        let host = cx.update(|cx| bridge.show_window(ID, request, true, cx)).unwrap();
        let at = At::new(ID, Point::Window, "board");
        assert_eq!(host.trouble.get(), Some(Trouble::Misfit(why)));
        assert!(!bridge.runs_page(&at) && bridge.popup(&at).is_some());
        cx.update(|cx| bridge.close_popup(ID, "board", cx));
        close(&runtime, &world.kernel);
    }
}

#[test]
fn the_first_look_has_what_the_page_program_reads() {
    let look = dress(&Theme::new(&Spec::default()));
    assert!(look["dark"].is_boolean() && look["seen"]["colors"]["accent"].is_string());
    assert_eq!(look["base"].as_array().unwrap().len(), 3);
    for shade in ["light", "dark"] {
        assert!(look["theme"]["cssVars"][shade]["primary"].as_str().unwrap().starts_with("rgb("));
    }
}
