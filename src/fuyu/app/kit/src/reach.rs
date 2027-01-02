use std::{
    cell::Cell,
    collections::HashMap,
    rc::{Rc, Weak},
};

use gpui::{App, ClickEvent, Global, InteractiveElement, Modifiers, MouseButton, MouseClickEvent, MouseDownEvent, MouseUpEvent, ParentElement, Pixels, PlatformInput, Point, StatefulInteractiveElement, Styled, Window, accesskit, canvas};

use crate::control::Press;

type Read = dyn Fn(&mut Window, &mut App);

const MOST_READERS: usize = 4096;

#[derive(Default)]
struct Readers(HashMap<(i32, i32), Weak<Read>>);

impl Global for Readers {}

impl Readers {
    fn key(at: Point<Pixels>) -> (i32, i32) {
        (f32::from(at.x).round() as i32, f32::from(at.y).round() as i32)
    }

    fn note(at: Point<Pixels>, read: &Press, cx: &mut App) {
        if !cx.has_global::<Self>() {
            return;
        }
        let held = &mut cx.global_mut::<Self>().0;
        if held.len() >= MOST_READERS {
            held.clear();
        }
        held.insert(Self::key(at), Rc::downgrade(read));
    }

    fn at(at: Point<Pixels>, cx: &App) -> Option<Press> {
        let (x, y) = Self::key(at);
        let held = cx.try_global::<Self>()?;
        (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
            .find_map(|near| held.0.get(&near).and_then(Weak::upgrade))
    }
}

#[doc(hidden)]
pub fn track_reader_presses(cx: &mut App) {
    cx.set_global(Readers::default());
}

#[doc(hidden)]
pub fn trigger_reader_press(at: Point<Pixels>, cx: &App) -> Option<Press> {
    Readers::at(at, cx)
}

pub trait Reached: StatefulInteractiveElement + ParentElement + Sized {
    fn on_activate(self, listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        let listener = Rc::new(listener);
        let read = Rc::clone(&listener);
        self.reached(move |middle, window, cx| {
            let (down, up) = pressed_and_let_go(middle);
            read(&ClickEvent::Mouse(MouseClickEvent { down, up }), window, cx);
        })
        .on_click(move |event, window, cx| listener(event, window, cx))
    }

    fn reached(self, unseen: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static) -> Self {
        let spot = Rc::new(Cell::new(None::<(Point<Pixels>, bool)>));
        let seen = Rc::clone(&spot);
        let read: Press = Rc::new(move |window, cx| match seen.get() {
            Some((middle, true)) => click(middle, window, cx),
            Some((middle, false)) => unseen(middle, window, cx),
            None => {}
        });
        let noted = Rc::clone(&read);
        let watch = canvas(
            move |bounds, window, cx| {
                let middle = bounds.center();
                spot.set(Some((middle, !bounds.is_empty() && window.content_mask().bounds.contains(&middle))));
                Readers::note(middle, &noted, cx);
            },
            |_, (), _, _| {},
        );
        self.child(watch.absolute().top_0().left_0().size_full()).on_a11y_action(accesskit::Action::Click, move |_, window, cx| read(window, cx))
    }
}

impl<E: StatefulInteractiveElement + ParentElement + InteractiveElement> Reached for E {}

fn pressed_and_let_go(position: Point<Pixels>) -> (MouseDownEvent, MouseUpEvent) {
    let button = MouseButton::Left;
    let modifiers = Modifiers::default();
    (MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false }, MouseUpEvent { button, position, modifiers, click_count: 1 })
}

fn click(position: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let (down, up) = pressed_and_let_go(position);
    window.dispatch_event(PlatformInput::MouseDown(down), cx);
    window.dispatch_event(PlatformInput::MouseUp(up), cx);
}

#[cfg(test)]
mod tests {
    use gpui::{InteractiveElement, ParentElement, Role, StatefulInteractiveElement, Styled, TestAppContext, div, px};

    use crate::{
        Opt,
        button::Button,
        crumbs::Crumbs,
        tab_pill::TabPill,
        tabs::{Tab, Tabs},
        choice::Choice,
        side_nav::{NavItem, NavRail, NavSection, NavState, SideNav},
        testing::{Log, Seen, show},
        toggle::Toggle,
    };

    const PAGES: [&str; 8] = ["一", "二", "三", "四", "五", "六", "七", "八"];

    fn pages() -> NavSection {
        NavSection::new(PAGES.map(|name| NavItem::new(name, name)))
    }

    #[gpui::test]
    fn a_reader_press_on_a_rail_item_scrolled_out_of_sight_picks_that_item(cx: &mut TestAppContext) {
        let log = Log::default();
        let heard = log.clone();
        let cx = show(cx, move |_, _| {
            let heard = heard.clone();
            let rail = NavRail::new("rail", "一").section(pages()).foot(NavItem::new("退出", "退出")).on_pick(move |id, _, _| heard.add(id.to_string()));
            div().w(px(60.0)).h(px(150.0)).child(rail)
        });
        for name in PAGES {
            cx.reader_press(Role::Tab, name);
            assert_eq!(log.take(), [name]);
        }
    }

    #[gpui::test]
    fn a_reader_press_on_a_nav_row_scrolled_out_of_sight_picks_that_row(cx: &mut TestAppContext) {
        let log = Log::default();
        let heard = log.clone();
        let state = cx.update(|cx| {
            use gpui::AppContext;
            let state = cx.new(|cx| NavState::new("退出", cx));
            cx.subscribe(&state, move |_, picked: &crate::side_nav::NavPicked, _| heard.add(picked.0.to_string())).detach();
            state
        });
        let cx = show(cx, move |_, _| {
            let nav = SideNav::new("nav", &state).section(pages()).foot(NavItem::new("退出", "退出"));
            div().w(px(200.0)).h(px(150.0)).child(nav)
        });
        for name in PAGES.iter().rev().chain(&PAGES) {
            cx.reader_press(Role::Tab, name);
            assert_eq!(log.take(), [*name]);
        }
    }

    #[gpui::test]
    fn a_reader_press_on_a_control_under_the_footer_works_that_control_once(cx: &mut TestAppContext) {
        let log = Log::default();
        let heard = log.clone();
        let cx = show(cx, move |_, _| {
            let (button, toggle, choice, foot) = (heard.clone(), heard.clone(), heard.clone(), heard.clone());
            let rows = div()
                .id("rows")
                .h(px(40.0))
                .w_full()
                .overflow_y_scroll()
                .child(div().h(px(48.0)))
                .child(Button::new("go", "执行").on_press(move |_, _| button.add("执行")))
                .child(Toggle::new("on", "开关", false).on_change(move |_, _, _| toggle.add("开关")))
                .child(Choice::new("pick", "样子", [Opt::new("a", "纯色")]).on_pick(move |_, _, _| choice.add("纯色")));
            div().w(px(200.0)).flex().flex_col().child(rows).child(Button::new("quit", "退出").wide(true).on_press(move |_, _| foot.add("退出")))
        });
        for (role, name) in [(Role::Button, "执行"), (Role::Switch, "开关"), (Role::RadioButton, "纯色"), (Role::Button, "退出")] {
            cx.reader_press(role, name);
            assert_eq!(log.take(), [name]);
        }
        cx.wait(1_000);
        cx.press(Role::Button, "退出");
        assert_eq!(log.take(), ["退出"]);
    }

    #[gpui::test]
    fn a_reader_press_on_anything_scrolled_out_of_its_box_works_that_thing_alone(cx: &mut TestAppContext) {
        let log = Log::default();
        let heard = log.clone();
        let cx = show(cx, move |_, _| {
            let (tab, day, option, under) = (heard.clone(), heard.clone(), heard.clone(), heard.clone());
            let rows = div()
                .id("rows")
                .h(px(20.0))
                .w_full()
                .overflow_y_scroll()
                .child(div().h(px(40.0)))
                .child(Tabs::new("tabs", "页", [Tab::new("a", "甲"), Tab::new("b", "乙")], "a").on_pick(move |id, _, _| tab.add(id.to_string())))
                .child(TabPill::new("pill", "材质").tab("c", "丙", "palette").tab("d", "丁", "layout-grid").picked("c").on_pick(move |id, _, _| day.add(id.to_string())))
                .child(Crumbs::new("way", "路").crumb("e", "戊").crumb("f", "己").on_pick(move |id, _, _| option.add(id.to_string())));
            div().w(px(300.0)).flex().flex_col().child(rows).child(Button::new("quit", "退出").wide(true).on_press(move |_, _| under.add("退出".to_string())))
        });
        for (role, name, told) in [(Role::Tab, "乙", "b"), (Role::Tab, "丁", "d"), (Role::Link, "戊", "e")] {
            cx.reader_press(role, name);
            assert_eq!(log.take(), [told], "{name}");
        }
    }

    #[gpui::test]
    fn a_reader_press_out_of_sight_keeps_the_question_and_the_wait(cx: &mut TestAppContext) {
        let log = Log::default();
        let heard = log.clone();
        let cx = show(cx, move |_, _| {
            let (delete, busy, under) = (heard.clone(), heard.clone(), heard.clone());
            let rows = div()
                .id("rows")
                .h(px(20.0))
                .w_full()
                .overflow_y_scroll()
                .child(div().h(px(28.0)))
                .child(Button::new("delete", "删除").confirm("确认删除").on_press(move |_, _| delete.add("删除".to_string())))
                .child(Button::new("wait", "保存").busy(true).on_press(move |_, _| busy.add("保存".to_string())));
            div().w(px(300.0)).flex().flex_col().child(rows).child(Button::new("quit", "退出").wide(true).on_press(move |_, _| under.add("退出".to_string())))
        });
        cx.reader_press(Role::Button, "删除");
        assert!(log.take().is_empty(), "it asks first");
        cx.wait(1_000);
        cx.reader_press(Role::Button, "确认删除");
        assert_eq!(log.take(), ["删除"]);
        cx.reader_press(Role::Button, "保存");
        assert!(log.take().is_empty());
    }
}
