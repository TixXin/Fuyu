use std::{cell::RefCell, rc::Rc};

use app_kit::{Spec, Theme, install, stage};
use app_render::{Event, Page};
use fuyu_view::{column, preview};
use gpui::{AppContext, Context, Entity, IntoElement, ParentElement, Render, Role, Styled, TestAppContext, Window, div, px, size};

use super::{BOTH, Seen, activate, open, sent, set, show, target};

struct Screen {
    page: Entity<Page>,
    visible: bool,
}

impl Render for Screen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(Theme::of(cx), div().size_full().children(self.visible.then(|| self.page.clone())))
    }
}

#[gpui::test]
fn unmounting_a_page_cancels_its_queued_pick_even_if_the_page_is_kept(cx: &mut TestAppContext) {
    for runtime in BOTH {
        let told = Rc::new(RefCell::new(Vec::new()));
        let events = Rc::clone(&told);
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let (screen, cx) = cx.add_window_view(|_, cx| {
            let page = cx.new(|_| Page::new(move |event| {
                if let Event::Act(act) = event {
                    events.borrow_mut().push(serde_json::to_value(act).unwrap());
                }
            }));
            Screen { page, visible: true }
        });
        cx.simulate_resize(size(px(420.0), px(800.0)));
        cx.simulate_accessibility_activation();
        let page = cx.update(|_, cx| screen.read(cx).page.clone());
        set(&page, cx, runtime.menu("A"));
        open(cx);
        let id = target(cx);
        cx.update(|window, cx| {
            assert!(activate(id, window, cx));
            let screen = screen.clone();
            window.defer(cx, move |window, cx| {
                screen.update(cx, |screen, cx| {
                    screen.visible = false;
                    cx.notify();
                });
                window.refresh();
                window.draw(cx).clear(cx);
            });
        });
        cx.redraw();
        assert!(cx.node(Role::Button, "操作").is_none());
        assert!(told.take().is_empty());
        screen.update(cx, |screen, cx| {
            screen.visible = true;
            cx.notify();
        });
        open(cx);
        cx.keys("enter");
        assert_eq!(told.take(), [sent("A")]);
    }
}

#[gpui::test]
fn a_preview_never_borrows_the_live_menu_beside_it(cx: &mut TestAppContext) {
    for runtime in BOTH {
        let tree = column([fuyu_view::Node::from(preview("预览", 320, 80, runtime.menu("A"))), runtime.menu("A").into()]);
        let (_, told, cx) = show(cx, tree);
        cx.press(Role::Image, "预览");
        cx.keys("secondary-e");
        assert!(cx.node(Role::MenuItem, "更多项").is_none());
        assert!(told.take().is_empty());
        open(cx);
        cx.keys("enter");
        assert_eq!(told.take(), [sent("A")]);
    }
}
