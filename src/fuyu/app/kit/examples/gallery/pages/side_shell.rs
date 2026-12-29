#[path = "../../../src/side_shell/guide.rs"]
mod guide;

use app_kit::{Ground, Lang, Theme, capsule::Capsule, side_shell::{SideShell, Sides}, crumbs::Crumbs, strip::{Strip, StripButton}, text::Text, unit};
use gpui::{App, AppContext, Entity, InteractiveElement, IntoElement, ParentElement, Styled, Window, div};

use super::{State, say, state};

fn shell(sides: &Entity<Sides>, ground: Ground, cx: &App) -> SideShell {
    let (item, inside) = (say(cx, "侧栏里的一项", "An item in the sidebar"), say(cx, "卡片里的内容", "Inside the card"));
    SideShell::new(sides, ground)
        .trail(Crumbs::new("trail", say(cx, "位置", "Where you are")).crumb("home", say(cx, "设置", "Settings")).crumb("look", say(cx, "外观", "Appearance")))
        .sidebar(say(cx, "页面", "Pages"), move |_, _, _| div().p(unit(12.0)).child(Text::plain("item", item.clone())))
        .sheet(move |_, _, _| div().p(unit(16.0)).child(Text::plain("words", inside)))
}

fn preview(sides: &Entity<Sides>, ground: Ground, right: bool, cx: &App) -> impl IntoElement + use<> {
    let tabs = ["left", "right"].map(|id| {
        Capsule::new(id, say(cx, "侧栏", "Sidebar"))
            .option("menu", say(cx, "菜单", "Menu"), "menu")
            .option("search", say(cx, "搜索", "Search"), "search")
            .option("changed", say(cx, "改过的设置", "Changed settings"), "pencil-line")
            .picked("menu")
    });
    let strip = Strip::new()
        .right(StripButton::icon("size", say(cx, "窗口大小", "Window size"), "two-corners"))
        .right(StripButton::icon("look", say(cx, "深浅", "Appearance"), "sun"));
    let made = shell(sides, ground, cx).strip(strip).tabs(Capsule::wide(3), tabs);
    let mark = guide::landing(right, &Theme::of(cx).on(ground));
    div().relative().w_full().h(unit(156.0)).child(made).child(div().absolute().inset_0().occlude().child(mark))
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let made = |open, on_right, cx: &mut App| cx.new(|cx| Sides::new(open, on_right, cx));
    let live = |name, ground, sides| state(name, move |_, cx| div().w_full().h(unit(156.0)).child(shell(&sides, ground, cx)));
    let (from_left, from_right) = (made(true, false, cx), made(true, true, cx));
    let zh = Theme::of(cx).lang == Lang::Zh;
    vec![
        live("soft dark, sidebar on the left", Ground::SoftDark, made(true, false, cx)),
        live("dark, sidebar on the right", Ground::Dark, made(true, true, cx)),
        live("soft light, sidebar hidden", Ground::SoftLight, made(false, false, cx)),
        live("light", Ground::Light, made(true, false, cx)),
        state(if zh { "右侧落点（静态）" } else { "Drop on the right (static)" }, move |_, cx| preview(&from_left, Ground::SoftDark, true, cx)),
        state(if zh { "左侧落点（静态）" } else { "Drop on the left (static)" }, move |_, cx| preview(&from_right, Ground::SoftLight, false, cx)),
    ]
}
