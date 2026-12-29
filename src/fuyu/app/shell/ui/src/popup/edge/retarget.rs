use app_shell_core::{place::Edge, popup::{Anchor, EdgeOwner, WindowStyle}};
use app_shell_native::Pixels;
use gpui::{AnyElement, App, AppContext, Empty, IntoElement, TestAppContext, Window};

use super::*;
use crate::{PopupDeed, PopupHost, PopupSpec, popup::Looked};

struct Host;

impl PopupHost for Host {
    fn content(&self, _: &mut Window, _: &mut App) -> AnyElement {
        Empty.into_any_element()
    }

    fn told(&self, _: PopupDeed, _: &mut Window, _: &mut App) {
        panic!("a hidden window should not be shown");
    }

    fn changed(&self, _: Rect, _: bool, _: &mut App) {
        panic!("a hidden window has not moved on screen");
    }
}

fn screens() -> [Screen; 2] {
    [
        Screen {
            id: "main".into(), area: Pixels::new(0, 0, 1200, 900), work: Pixels::new(0, 24, 1200, 810),
            primary: true, scale: 1.0, notch: None,
        },
        Screen {
            id: "external".into(), area: Pixels::new(-1600, -100, 1600, 900), work: Pixels::new(-1600, -60, 1600, 810),
            primary: false, scale: 1.5, notch: None,
        },
    ]
}

#[gpui::test]
fn switching_to_primary_or_an_absent_screen_forgets_the_previous_device(cx: &mut TestAppContext) {
    let screens = screens();
    let area = rect(screens[1].area);
    let main = Rect::new(0, 786, 1200, 48);
    let external = Rect::new(-1600, 678, 1600, 72);
    let popup = cx.update(|cx| cx.new(|cx| {
        let spec = PopupSpec {
            name: "bar".into(), size: size(200.0, 48.0), anchor: Anchor::Center,
            pinned: None, keep: None, stays: Stays::UntilClosed,
        };
        let bar = EdgeBar { side: Edge::Bottom, thickness: 48, length: None };
        Popup::seeing(Rc::new(Looked::default), spec, Rc::new(Host), cx)
            .managed(WindowStyle { click_through: true, ..WindowStyle::default() }, false)
            .on_edge(bar, true)
            .resizable_edge(|_| EdgeOwner::Active)
    }));
    cx.update(|cx| popup.update(cx, |popup, cx| {
        popup.retarget_edge(Some(area), cx);
        popup.aim_edge_among(&screens);
        assert_eq!(popup.at, Some(external));
        assert_eq!(popup.size(), size(1067.0, 48.0));
        popup.edge_screen(None, cx);
        popup.aim_edge_among(&screens[..1]);
        assert_eq!(popup.at, Some(main));
        popup.aim_edge_among(&screens);
        assert_eq!(popup.at, Some(external));
        popup.retarget_edge(None, cx);
        popup.aim_edge_among(&screens);
        assert_eq!(popup.at, Some(main));
        popup.retarget_edge(Some(area), cx);
        popup.aim_edge_among(&screens);
        assert_eq!(popup.at, Some(external));
        popup.retarget_edge(Some(Rect::new(1200, 0, 800, 600)), cx);
        popup.aim_edge_among(&screens);
        assert_eq!(popup.at, Some(main));
        assert!(popup.through() && !popup.is_open());
    }));
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}
