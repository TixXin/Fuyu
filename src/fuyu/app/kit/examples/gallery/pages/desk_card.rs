use app_kit::{Theme, desk_card::{DeskCard, Wall}, tab_pill::TabPill, unit};
use gpui::{App, AppContext, Bounds, IntoElement, ParentElement, SharedString, Styled, Window, div, point, px, size};

use super::{State, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let picked = cx.new(|_| SharedString::from("closed"));
    vec![
        overlap(cx),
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

#[derive(Clone, Copy, Default)]
struct Demo {
    open: bool,
    toggles: usize,
    picks: [usize; 2],
    selected: Option<usize>,
}

fn overlap(cx: &mut App) -> State {
    let demo = cx.new(|_| Demo::default());
    state("one button behind two items", move |window, cx| {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let now = *demo.read(cx);
        let one = unit(1.0).to_pixels(window.rem_size());
        let height: f32 = if now.open { 102.0 } else { 54.0 };
        let body = Bounds::new(point(one * 12.0, px(0.0)), size(one * 212.0, one * height));
        let labels = [say(cx, "时钟 · Rust", "Clock · Rust"), say(cx, "时钟 · Node", "Clock · Node")];
        let action = if now.open { say(cx, "收起预览", "Close preview") } else { say(cx, "展开预览", "Open preview") };
        let places = [(20.0_f32, 86.0_f32), (110.0, 98.0)].map(|(left, width)| {
            Bounds::new(point(one * left, one * (height / 2.0 - 15.0)), size(one * width, one * 30.0))
        });
        let names = labels.clone();
        let toggle = demo.clone();
        let mut card = DeskCard::new("overlap", say(cx, "桌面预览", "Desktop preview"), 126.0)
            .picture(theme, move |_, _, _| {
                let tiles = places.into_iter().enumerate().map(|(index, at)| {
                    let on = now.selected == Some(index);
                    div().absolute().left(at.left()).top(at.top()).w(at.size.width).h(at.size.height)
                        .rounded_full().flex().items_center().justify_center()
                        .bg(if on { colors.accent } else { colors.hover })
                        .text_color(if on { colors.on_accent } else { colors.text })
                        .child(labels[index].clone())
                });
                div().relative().size_full().text_size(unit(12.0))
                    .child(div().absolute().left(body.left()).top(body.top()).w(body.size.width).h(body.size.height).rounded(unit(20.0)).bg(colors.base))
                    .children(tiles).into_any_element()
            })
            .spot(body, action, move |_, cx| {
                toggle.update(cx, |demo, cx| {
                    demo.open = !demo.open;
                    demo.toggles += 1;
                    cx.notify();
                });
            });
        for (index, at) in places.into_iter().enumerate() {
            let pick = demo.clone();
            card = card.mark(["rust", "node"][index], at, names[index].clone(), move |_, cx| {
                pick.update(cx, |demo, cx| {
                    demo.selected = Some(index);
                    demo.picks[index] += 1;
                    cx.notify();
                });
            }, |_, _, _| {});
        }
        let label = say(cx, "收展", "Toggle");
        let counts = format!("{label} {}   ·   Rust {}   ·   Node {}", now.toggles, now.picks[0], now.picks[1]);
        div().flex().flex_col().gap(unit(6.0)).child(card).child(div().text_color(colors.dim).text_size(unit(12.0)).child(counts))
    })
}
