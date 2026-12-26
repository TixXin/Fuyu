use app_kit::{side_nav::{NavItem, NavSection, NavState, SideNav}, unit};
use gpui::{App, AppContext, ParentElement, Styled, Window, div};

use super::{State, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let nav = cx.new(|cx| NavState::new("look", cx));
    let bare = cx.new(|cx| NavState::new("about", cx));
    vec![
        state("groups that fold and one at the bottom", move |_, cx| {
            let pages = NavSection::new([
                NavItem::new("home", say(cx, "首页", "Home")).icon("house"),
                NavItem::new("look", say(cx, "外观", "Appearance")).icon("palette"),
                NavItem::new("keys", say(cx, "快捷键", "Shortcuts")).icon("keyboard"),
            ]);
            let core = NavSection::new([
                NavItem::new("timer", say(cx, "计时器", "Timer")).icon("timer"),
                NavItem::new("long", say(cx, "一个名字特别长、侧栏里放不下的插件", "A plugin with a name far too long for the sidebar")).icon("puzzle"),
            ])
            .titled(say(cx, "核心插件", "Core plugins"))
            .icon("blocks")
            .picks("core");
            let nav = SideNav::new("nav", &nav).section(pages).section(core).foot(NavItem::new("about", say(cx, "关于", "About")).icon("info"));
            div().w(unit(200.0)).h(unit(320.0)).child(nav)
        }),
        state("a group with nothing in it", move |_, cx| {
            let empty = NavSection::default().titled(say(cx, "第三方插件", "Community plugins")).icon("puzzle").empty(say(cx, "还没有", "Nothing yet"));
            let nav = SideNav::new("bare", &bare).section(empty).foot(NavItem::new("about", say(cx, "关于", "About")).icon("info"));
            div().w(unit(200.0)).h(unit(140.0)).child(nav)
        }),
    ]
}
