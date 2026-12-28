use app_kit::{Theme, desk_card::{DeskCard, Wall}, tab_pill::TabPill, unit};
use gpui::{App, AppContext, IntoElement, ParentElement, SharedString, Styled, Window, div};

use super::{State, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let picked = cx.new(|_| SharedString::from("closed"));
    vec![
        state("something hangs from the top", move |_, cx| {
            let (now, picked) = (picked.read(cx).clone(), picked.clone());
            let theme = Theme::of(cx);
            let ground = theme.colors.base;
            let is_open = now == "open";
            DeskCard::new("desk", say(cx, "桌面", "Desktop"), 260.0)
                .picture(theme, move |size, _, _| {
                    let (wide, tall) = if is_open { (320.0, f32::from(size.height) - DeskCard::DOCK - 12.0) } else { (180.0, 38.0) };
                    div().flex().justify_center().child(div().w(unit(wide)).h(unit(tall)).rounded_b(unit(18.0)).bg(ground)).into_any_element()
                })
                .option("closed", say(cx, "收起", "Closed"))
                .option("open", say(cx, "展开", "Open"))
                .picked(now)
                .on_pick(move |id, _, cx| {
                    picked.update(cx, |picked, cx| {
                        *picked = id;
                        cx.notify();
                    });
                })
        }),
        state("a row of tabs and an open hint at the foot", |_, cx| {
            let (one, two) = (say(cx, "组件", "Items"), say(cx, "主题", "Themes"));
            DeskCard::new("foot", say(cx, "桌面", "Desktop"), 160.0)
                .foot(move |_, _, _| TabPill::new("tabs", one.clone()).tab("one", one, "layout-grid").tab("two", two, "palette").picked("one").into_any_element())
                .hint(say(cx, "点岛收起", "Click the island to close it"), true)
        }),
        state("the wallpaper is still being read", |_, cx| DeskCard::new("coming", say(cx, "桌面", "Desktop"), 120.0).wall(Wall::Coming)),
    ]
}
