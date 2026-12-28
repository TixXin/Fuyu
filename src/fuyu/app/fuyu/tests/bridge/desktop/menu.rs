use std::{rc::Rc, sync::{Arc, mpsc}};

use app_kit::Lang;
use app_shell_native::{Desk, Pixels, Point, Row, Screen, Seen};
use app_shell_ui::desktop::{Eyes, Word};
use gpui::{AnyWindowHandle, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};

pub(super) struct Menus(mpsc::Receiver<(AnyWindowHandle, Vec<Row>)>);

pub(super) fn eyes() -> (Eyes, Menus) {
    let (show, opened) = mpsc::channel();
    let area = Pixels::new(0, 0, 1920, 1080);
    let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
    let eyes = Eyes {
        cursor: Rc::new(|| Some(Point { x: 5, y: 5 })),
        desks: Arc::new(move || vec![Desk { screen: screen.clone(), seen: Seen::Open }]),
        menu: Rc::new(move |rows, window, _| show.send((window.window_handle(), rows)).unwrap()),
        points: false,
    };
    (eyes, Menus(opened))
}

impl Menus {
    pub(super) fn remove_row(&self, window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
        let mut card = VisualTestContext::from_window(window, cx);
        card.run_until_parked();
        assert_eq!(self.0.try_recv(), Err(mpsc::TryRecvError::Empty));
        card.simulate_mouse_down(point(px(80.0), px(80.0)), MouseButton::Right, Modifiers::default());
        let (source, rows) = self.0.try_recv().expect("右键打开桌面卡菜单");
        assert_eq!(source, window);
        assert_eq!(self.0.try_recv(), Err(mpsc::TryRecvError::Empty));
        rows.into_iter().find_map(|row| match row {
            Row::Command { id, label, enabled: true, .. } if label == Word::Remove.text(Lang::Zh) => Some(id),
            _ => None,
        }).expect("当前菜单可移除桌面卡")
    }
}
