use app_kit::{Tone, side_nav::{NavItem, NavMark, NavSection, NavState, SideNav}, unit};
use gpui::{App, AppContext, ParentElement, Styled, Window, div};

use super::{State, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let nav = cx.new(|cx| NavState::new("look", cx));
    let bare = cx.new(|cx| NavState::new("about", cx));
    let short = cx.new(|cx| NavState::new("plugins", cx));
    let hint = cx.new(|cx| NavState::new("", cx));
    let twins = cx.new(|cx| NavState::new("rust/log", cx));
    vec![
        state("短栏里的空提示 / Empty group", move |_, cx| {
            let group = NavSection::default()
                .titled(say(cx, "更多", "More"))
                .icon("ellipsis")
                .empty(say(cx, "暂无选项", "No options yet"));
            div().w(unit(200.0)).h(unit(72.0)).child(SideNav::new("hint", &hint).section(group))
        }),
        state("groups that fold and one at the bottom", move |_, cx| {
            let pages = NavSection::new([
                NavItem::new("home", say(cx, "首页", "Home")).icon("house"),
                NavItem::new("look", say(cx, "外观", "Appearance")).icon("palette").mark(Some(NavMark { count: 2, tone: Tone::Danger, says: say(cx, "2 个出了问题", "2 need attention") })),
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
        state("短栏 / More below the last page", move |_, cx| {
            let pages = NavSection::new([
                NavItem::new("home", say(cx, "首页", "Home")).icon("house"),
                NavItem::new("keys", say(cx, "快捷键", "Shortcuts")).icon("keyboard"),
                NavItem::new("plugins", say(cx, "插件", "Plugins")).icon("blocks"),
            ]);
            let more = NavSection::default()
                .titled(say(cx, "更多", "More"))
                .icon("ellipsis")
                .empty(say(cx, "暂无选项", "No options yet"));
            let nav = SideNav::new("short", &short)
                .section(pages)
                .section(more)
                .foot(NavItem::new("about", say(cx, "关于", "About")).icon("info"));
            div().w(unit(200.0)).h(unit(184.0)).child(nav)
        }),
        state("a group with nothing in it", move |_, cx| {
            let empty = NavSection::default().titled(say(cx, "第三方插件", "Community plugins")).icon("puzzle").empty(say(cx, "还没有", "Nothing yet"));
            let nav = SideNav::new("bare", &bare).section(empty).foot(NavItem::new("about", say(cx, "关于", "About")).icon("info"));
            div().w(unit(200.0)).h(unit(140.0)).child(nav)
        }),
        state("同名组 / Same name, separate groups", move |_, cx| {
            let title = say(cx, "工作区同步设置和记录", "Workspace synchronization settings and history");
            let rust = NavSection::new([NavItem::new("rust/log", say(cx, "Rust 插件记录", "Rust plugin log"))])
                .titled(title.clone())
                .icon("box");
            let node = NavSection::default()
                .titled(title)
                .icon("hexagon")
                .empty(say(cx, "Node 插件暂无记录", "No Node plugin logs"));
            let nav = SideNav::new("twins", &twins)
                .keyed_section("rust/sync", rust)
                .keyed_section("node/sync", node);
            div().w(unit(200.0)).h(unit(116.0)).child(nav)
        }),
    ]
}
