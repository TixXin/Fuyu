use app_kit::{Ground, side_shell::{SideShell, Sides}, crumbs::Crumbs, text::Text, unit};
use gpui::{App, AppContext, Entity, IntoElement, ParentElement, Styled, Window, div};

use super::{State, say, state};

fn shell(sides: &Entity<Sides>, ground: Ground, cx: &App) -> impl IntoElement + use<> {
    let (item, inside) = (say(cx, "侧栏里的一项", "An item in the sidebar"), say(cx, "卡片里的内容", "Inside the card"));
    let made = SideShell::new(sides, ground)
        .trail(Crumbs::new("trail", say(cx, "位置", "Where you are")).crumb("home", say(cx, "设置", "Settings")).crumb("look", say(cx, "外观", "Appearance")))
        .sidebar(say(cx, "页面", "Pages"), move |_, _, _| div().p(unit(12.0)).child(Text::plain("item", item.clone())))
        .sheet(div().p(unit(16.0)).child(Text::plain("words", inside)));
    div().w_full().h(unit(260.0)).child(made)
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let made = |open, on_right, cx: &mut App| cx.new(|cx| Sides::new(open, on_right, cx));
    let (left, right, shut, light) = (made(true, false, cx), made(true, true, cx), made(false, false, cx), made(true, false, cx));
    vec![
        state("soft dark, sidebar on the left", move |_, cx| shell(&left, Ground::SoftDark, cx)),
        state("dark, sidebar on the right", move |_, cx| shell(&right, Ground::Dark, cx)),
        state("soft light, sidebar hidden", move |_, cx| shell(&shut, Ground::SoftLight, cx)),
        state("light", move |_, cx| shell(&light, Ground::Light, cx)),
    ]
}
