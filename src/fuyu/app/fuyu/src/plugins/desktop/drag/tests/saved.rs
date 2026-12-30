use std::sync::atomic::AtomicUsize;

use app_kernel::Preferences;
use app_shell_settings::{Desk as Store, Source};

use super::*;

#[gpui::test]
fn replacing_the_package_after_mouse_up_discards_only_the_landed_screen_change(cx: &mut TestAppContext) {
    for (before, after) in [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)] {
        let rig = Rig::new(Some(before), cx);
        let kept = Preferences::open(rig.world.home.path().join("desktop.json")).0;
        let store = Arc::new(Store::new(kept.clone()));
        store.ready(rig.world.kernel.clone());
        store.set_desktop(&pair()).unwrap();
        let writes = Arc::new(AtomicUsize::new(0));
        let count = writes.clone();
        kept.on_change(move |part| {
            assert_eq!(part, "desktop");
            count.fetch_add(1, Ordering::SeqCst);
        });
        let cursor = rig.cursor.clone();
        let eyes = Eyes {
            cursor: Rc::new(move || Some(cursor.get())),
            desks: Arc::new(screens),
            points: false,
            ..Eyes::default()
        };
        cx.update(|cx| {
            rig.bridge.keeps_desktop_from(eyes, store.clone(), cx);
            rig.bridge.set_desktop(pair(), cx);
        });
        rig.refresh(cx);
        let mut pane = rig.cross(cx);
        let original = rig.owner();
        pane.update(|window, cx| {
            window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                position: point(px(20.0), px(20.0)),
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }), cx);
            let mut landed = pair();
            moved_first(&mut landed);
            assert_eq!(rig.bridge.desktop().unwrap().read(cx).cards(), &landed.cards);
            assert_eq!(store.desktop(), (pair(), None));
            rig.install(after, "replacement", "clock");
            let replacement = rig.owner();
            assert_eq!(original.version, replacement.version);
            assert_eq!(replacement.runtime, after);
            assert_eq!(original.same_package(&replacement), Some(false));
        });
        rig.expect(&pair(), 0, cx);
        assert_eq!(writes.load(Ordering::SeqCst), 0);
        assert_eq!(store.desktop(), (pair(), None));
        rig.refresh(cx);
        release(rig.resize(cx));
        let mut expected = pair();
        expected.cards.items[1].frame.height = 272.0;
        rig.expect(&expected, 0, cx);
        assert_eq!(writes.load(Ordering::SeqCst), 1);
        assert_eq!(store.desktop(), (expected, None));
        rig.close();
    }
}
