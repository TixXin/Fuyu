use std::sync::mpsc;
use std::time::Duration;

use app_kernel::Preferences;
use app_shell_settings::Desk;
use app_shell_ui::desktop::Eyes;

use super::*;

fn attach(bridge: &Bridge, desk: &Arc<Desk>, cx: &mut App) {
    let eyes = Eyes { desks: Arc::new(Vec::new), points: false, ..Eyes::default() };
    bridge.attach_settings_desktop(eyes, desk.clone(), cx);
}

fn fixture() -> (tempfile::TempDir, Preferences, Arc<Desk>) {
    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    let desk = Arc::new(Desk::new(kept.clone()));
    desk.set_desktop(&pair()).unwrap();
    (dir, kept, desk)
}

#[gpui::test]
fn only_the_confirmed_board_and_its_own_source_can_edit(cx: &mut TestAppContext) {
    let host = Host::new(Rust, cx);
    let (_home, _, desk) = fixture();
    let (_second, _, other) = fixture();
    let kernel = host.bridge.kernel().unwrap();
    other.ready(kernel.clone());
    let (second, _) = Bridge::new(false);
    cx.update(|cx| {
        assert!(other.desktop_with_origins().2.is_empty());
        attach(&host.bridge, &desk, cx);
        host.bridge.set_desktop(pair(), cx);
        assert!(desk.desktop_with_origins().2.is_empty());
        desk.ready(kernel.clone());
        let old = desk.desktop_with_origins().2;
        assert_eq!(old.len(), 2);
        attach(&second, &other, cx);
        assert!(other.desktop_with_origins().2.is_empty());
        second.set_desktop(pair(), cx);
        let separate = other.desktop_with_origins().2;
        assert_eq!(other.set_desktop_through_at(&old["1"], true, false), Ok(Conflict));
        attach(&host.bridge, &desk, cx);
        assert!(desk.desktop_with_origins().2.is_empty());
        host.bridge.set_desktop(pair(), cx);
        assert_eq!(desk.set_desktop_through_at(&old["1"], true, false), Ok(Conflict));
        assert_eq!(desk.set_desktop_through_at(&old["2"], false, true), Ok(Conflict));
        let fresh = desk.desktop_with_origins().2;
        desk.ready(Arc::new(kernel.downgrade().upgrade().unwrap()));
        desk.ready(kernel);
        assert_eq!(desk.set_desktop_through_at(&fresh["1"], true, false), Ok(Conflict));
        assert!(desk.desktop_with_origins().2.is_empty());
        assert_eq!(other.set_desktop_through_at(&separate["1"], true, false), Ok(Written));
        assert_eq!(desk.desktop().0, pair());
    });
    host.close();
}

#[gpui::test]
fn geometry_and_new_config_survive_but_a_replaced_package_cannot_undo(cx: &mut TestAppContext) {
    for runtime in [Rust, Node] {
        let host = Host::new(runtime, cx);
        let (_home, _, desk) = fixture();
        desk.ready(host.bridge.kernel().unwrap());
        let mut saved = pair();
        saved.cards.items[0].frame = Frame::default();
        desk.set_desktop(&saved).unwrap();
        cx.update(|cx| {
            attach(&host.bridge, &desk, cx);
            host.bridge.set_desktop(saved.clone(), cx);
        });
        let old = desk.desktop_with_origins().2;
        saved.cards.items[0].frame = pair().cards.items[0].frame;
        desk.set_desktop(&saved).unwrap();
        assert!(!desk.desktop_with_origins().2.contains_key("1"));
        cx.update(|cx| host.bridge.set_desktop(saved.clone(), cx));
        saved.cards.items[0].home.id = "second".into();
        saved.cards.items[0].frame = Frame::new(96., 48., 240., 160.);
        saved.cards.items[1].frame.left = 480.;
        city(&mut saved, 0, 1, "Paris");
        desk.set_desktop(&saved).unwrap();
        cx.update(|cx| host.bridge.set_desktop(saved.clone(), cx));
        assert_eq!(desk.set_desktop_through_at(&old["1"], true, false), Ok(Written));
        saved.cards.items[0].click_through = false;
        assert_eq!(desk.desktop().0, saved);
        assert_eq!(desk.set_desktop_through_at(&old["1"], true, false), Ok(Conflict));
        host.install("second");
        assert_eq!(desk.set_desktop_through_at(&old["1"], false, true), Ok(Conflict));
        assert_eq!(desk.set_desktop_through_at(&old["2"], false, true), Ok(Conflict));
        assert_eq!(desk.desktop().0, saved);
        host.close();
    }
}

#[gpui::test]
fn waiting_write_checks_the_original_copy_inside_the_edit(cx: &mut TestAppContext) {
    for runtime in [Rust, Node] {
        let host = Host::new(runtime, cx);
        let (_home, kept, desk) = fixture();
        desk.ready(host.bridge.kernel().unwrap());
        cx.update(|cx| {
            attach(&host.bridge, &desk, cx);
            host.bridge.set_desktop(pair(), cx);
        });
        let old = desk.desktop_with_origins().2;
        std::thread::scope(|scope| {
            let (send, entered) = mpsc::channel();
            let mut writer = None;
            let source = &desk;
            let first = &old["1"];
            kept.edit(|_| {
                writer = Some(scope.spawn(move || {
                    send.send(()).unwrap();
                    source.set_desktop_through_at(first, true, false)
                }));
                entered.recv_timeout(Duration::from_secs(5)).unwrap();
                let mut missing = pair();
                missing.cards.remove("1").unwrap();
                cx.update(|cx| {
                    host.bridge.set_desktop(missing, cx);
                    host.bridge.set_desktop(pair(), cx);
                });
                Ok(())
            }).unwrap();
            assert_eq!(writer.unwrap().join().unwrap(), Ok(Conflict));
        });
        assert_eq!(desk.desktop().0, pair());
        assert_eq!(desk.set_desktop_through_at(&old["2"], false, true), Ok(Written));
        let new = desk.desktop_with_origins().2;
        assert_eq!(desk.set_desktop_through_at(&new["1"], true, false), Ok(Written));
        host.close();
    }
}

#[gpui::test]
fn a_gap_seen_first_by_settings_retires_only_that_instance(cx: &mut TestAppContext) {
    let host = Host::new(Rust, cx);
    let (_home, _, desk) = fixture();
    desk.ready(host.bridge.kernel().unwrap());
    cx.update(|cx| {
        attach(&host.bridge, &desk, cx);
        host.bridge.set_desktop(pair(), cx);
    });
    let old = desk.desktop_with_origins().2;
    let mut missing = pair();
    missing.cards.remove("1").unwrap();
    desk.set_desktop(&missing).unwrap();
    let left = desk.desktop_with_origins().2;
    assert!(!left.contains_key("1") && left.contains_key("2"));
    desk.set_desktop(&pair()).unwrap();
    assert!(!desk.desktop_with_origins().2.contains_key("1"));
    cx.update(|cx| host.bridge.set_desktop(pair(), cx));
    assert_eq!(desk.set_desktop_through_at(&old["1"], true, false), Ok(Conflict));
    assert_eq!(desk.set_desktop_through_at(&old["2"], false, true), Ok(Written));
    let fresh = desk.desktop_with_origins().2;
    assert_eq!(desk.set_desktop_through_at(&fresh["1"], true, false), Ok(Written));
    host.close();
}

#[gpui::test]
fn ambiguous_numbers_and_mismatched_providers_are_not_origins(cx: &mut TestAppContext) {
    let host = Host::new(Node, cx);
    let (_home, kept, desk) = fixture();
    desk.ready(host.bridge.kernel().unwrap());
    cx.update(|cx| {
        attach(&host.bridge, &desk, cx);
        host.bridge.set_desktop(pair(), cx);
    });
    let (saved, _, origins) = desk.desktop_with_origins();
    let origin = &origins["1"];
    let mut card = saved.cards.items[0].clone();
    let mut owner = host.owner();
    assert!(origin.matches_provider(&card, Some(&owner)));
    owner.runtime = Rust;
    assert!(!origin.matches_provider(&card, Some(&owner)));
    card.plugin = "@other/clock".into();
    assert!(!origin.matches_provider(&card, Some(&host.owner())));
    let mut duplicate = pair();
    duplicate.cards.items[1].id = "1".into();
    kept.set("desktop", &duplicate).unwrap();
    assert!(desk.desktop_with_origins().2.is_empty());
    kept.set("desktop", &pair()).unwrap();
    host.uninstall();
    assert_eq!(desk.set_desktop_through_at(origin, true, false), Ok(Conflict));
    let absent = desk.desktop_with_origins().2;
    assert_eq!(desk.set_desktop_through_at(&absent["2"], false, true), Ok(Conflict));
    assert_eq!(desk.set_desktop_through_at(&absent["1"], true, false), Ok(Written));
    host.close();
}
