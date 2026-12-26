mod world;

use fuyu_plugin::Failure;
use fuyu_plugin::Plugin;
use fuyu_plugin::api::{Frame, UserAct};
use fuyu_plugin::fake::{LOCALES, assert_texts};
use fuyu_plugin::view::{Action, Node};
use fuyu_system_machine::sysinfo::{BatteryInfo, GpuSource};
use system_monitor::old::{CONFIG_DIR, MAX_OLD_BYTES};
use system_monitor::{Act, PROGRAMS_LIST_ID, SystemMonitor, WIDGET_APPS_LIST_ID};
use world::{
    World, bar, network_widget, page, render_at_frame, status_widget, tick,
};

#[test]
fn texts_have_identical_keys() {
    assert_texts(SystemMonitor::TEXT);
}

#[test]
fn every_surface_and_state_passes_shared_audit_in_zh_and_en() {
    for locale in LOCALES {
        let idle_world = World::windows();
        let mut loading_fake = idle_world.fake().locale(locale).start();
        loading_fake.audit(&page());
        loading_fake.audit(&status_widget());
        loading_fake.audit(&network_widget());

        let unserved_world = World::windows();
        let mut not_ready_fake = unserved_world.fake_without_sysinfo().locale(locale).start();
        not_ready_fake.show(&page());
        let call_id = not_ready_fake.calls().first().expect("base call").id;
        not_ready_fake.fail(call_id, Failure::NOT_READY, "service unavailable");
        not_ready_fake.audit(&page());

        let err_world = World::windows();
        err_world.sysinfo.fail_with("failed", "sensor timeout");
        let mut err_fake = err_world.fake().locale(locale).start();
        err_fake.show(&page());
        err_fake.audit(&page());

        let win_world = World::windows();
        win_world.desk.refuse_with("permission denied");
        let mut win_fake = win_world
            .fake()
            .locale(locale)
            .setting("barCpu", true)
            .setting("barMemory", true)
            .setting("barCpuTemperature", true)
            .setting("barGpuTemperature", true)
            .setting("barVram", true)
            .setting("barNetwork", true)
            .setting("barDisk", true)
            .setting("barBattery", true)
            .start();
        win_fake.show(&bar());
        win_fake.show(&page());
        tick(&mut win_fake, 2_000);
        win_fake.audit(&page());
        win_fake.audit(&bar());

        let open_btn = if locale.starts_with("zh") {
            "打开任务管理器"
        } else {
            "Open Task Manager"
        };
        win_fake.click(&page(), open_btn);
        win_fake.audit(&page());

        win_fake.show(&status_widget());
        win_fake.show(&network_widget());
        tick(&mut win_fake, 2_000);
        win_fake.audit(&status_widget());
        win_fake.audit(&network_widget());

        win_fake.act(
            &status_widget(),
            UserAct {
                action: Action::of(&Act::ShowWidgetMemoryTop(true)),
                ..UserAct::default()
            },
        );
        win_fake.audit(&status_widget());

        let desktop_world = World::windows();
        desktop_world.sysinfo.set_battery(None);
        desktop_world.sysinfo.set_gpu(GpuSource::default());
        desktop_world.sysinfo.set_programs(Vec::new());
        let mut desktop_fake = desktop_world.fake().locale(locale).start();
        desktop_fake.show(&page());
        desktop_fake.audit(&page());

        let mac_world = World::macos();
        mac_world.sysinfo.set_battery(Some(BatteryInfo {
            percent: 12.0,
            charging: false,
            plugged_in: false,
        }));
        let mut mac_fake = mac_world
            .fake()
            .system("macos")
            .locale(locale)
            .setting("barVram", true)
            .setting("barNetwork", true)
            .setting("barDisk", true)
            .setting("barBattery", true)
            .start();
        mac_fake.show(&bar());
        mac_fake.show(&page());
        tick(&mut mac_fake, 2_000);
        mac_fake.audit(&page());
        mac_fake.audit(&bar());

        let big_world = World::windows();
        big_world.legacy.set_home("C:/Users/me/.fuyu");
        big_world.fs.put(
            &format!("C:/Users/me/.fuyu/{CONFIG_DIR}/config.json"),
            vec![b'x'; (MAX_OLD_BYTES as usize) + 1024],
        );
        let mut big_fake = big_world.fake().locale(locale).start();
        big_fake.audit(&page());
    }
}

fn has_stack_key(node: &Node, wanted: &str) -> bool {
    match node {
        Node::Stack(s) => s.key == wanted || s.children.iter().any(|c| has_stack_key(c, wanted)),
        _ => false,
    }
}

fn list_row_count(node: &Node, list_id: &str) -> Option<usize> {
    match node {
        Node::List(l) if l.id == list_id => Some(l.rows.len()),
        Node::Stack(s) => s.children.iter().find_map(|c| list_row_count(c, list_id)),
        _ => None,
    }
}

#[test]
fn responsive_frames_switch_columns_at_600px_adapt_program_rows_and_switch_widget_sizes() {
    let narrow_auto = render_at_frame(
        "windows",
        "zh-CN",
        "auto",
        &page(),
        Frame {
            width: 420,
            height: 400,
            dark: true,
        },
        true,
    );
    assert!(
        !has_stack_key(&narrow_auto, "monitor-columns"),
        "width < 600px in auto layout must render a single vertical column"
    );

    let wide_auto = render_at_frame(
        "windows",
        "en",
        "auto",
        &page(),
        Frame {
            width: 720,
            height: 400,
            dark: true,
        },
        true,
    );
    assert!(
        has_stack_key(&wide_auto, "monitor-columns"),
        "width >= 600px in auto layout must render two columns"
    );

    let forced_single = render_at_frame(
        "windows",
        "zh-CN",
        "single",
        &page(),
        Frame {
            width: 720,
            height: 400,
            dark: true,
        },
        true,
    );
    assert!(!has_stack_key(&forced_single, "monitor-columns"));

    let forced_double = render_at_frame(
        "windows",
        "en",
        "double",
        &page(),
        Frame {
            width: 420,
            height: 400,
            dark: true,
        },
        true,
    );
    assert!(has_stack_key(&forced_double, "monitor-columns"));

    let short_panel = render_at_frame(
        "windows",
        "en",
        "double",
        &page(),
        Frame {
            width: 720,
            height: 170,
            dark: true,
        },
        true,
    );
    let tall_panel = render_at_frame(
        "windows",
        "en",
        "double",
        &page(),
        Frame {
            width: 720,
            height: 460,
            dark: true,
        },
        true,
    );
    let short_rows = list_row_count(&short_panel, PROGRAMS_LIST_ID).expect("short rows");
    let tall_rows = list_row_count(&tall_panel, PROGRAMS_LIST_ID).expect("tall rows");
    assert!(short_rows < tall_rows, "{short_rows} vs {tall_rows}");
    assert_eq!(tall_rows, 10);

    let small_widget = render_at_frame(
        "windows",
        "en",
        "auto",
        &status_widget(),
        Frame {
            width: 208,
            height: 144,
            dark: true,
        },
        true,
    );
    assert_eq!(list_row_count(&small_widget, WIDGET_APPS_LIST_ID), None);

    let medium_widget = render_at_frame(
        "windows",
        "en",
        "auto",
        &status_widget(),
        Frame {
            width: 320,
            height: 176,
            dark: true,
        },
        true,
    );
    assert_eq!(list_row_count(&medium_widget, WIDGET_APPS_LIST_ID), Some(5));
}
