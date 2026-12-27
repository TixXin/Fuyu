use app_kit::look_card::{Colors, LookCard, LookWall};
use gpui::{App, AppContext, ParentElement, SharedString, Styled, Window, div};

use super::{State, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let picked = cx.new(|_| SharedString::from("indigo"));
    let looks = [
        ("obsidian", "曜石", "Obsidian", 0x00_0000, 0x74_d6ff, 24.0),
        ("paper", "暖纸", "Warm paper", 0xf6_efe2, 0xb8_4f1d, 20.0),
        ("indigo", "星蓝", "Indigo", 0x0d_182e, 0x5e_b4ff, 30.0),
        ("sakura", "樱雾", "Sakura", 0xfc_f0f5, 0xc2_2764, 34.0),
    ];
    vec![state("one press puts a look on", move |_, cx| {
        let now = picked.read(cx).clone();
        let cards = looks.map(|(id, zh, en, base, accent, radius)| {
            let picked = picked.clone();
            LookCard::new(id, say(cx, zh, en), Colors { base, accent }).radius(radius).picked(now == id).on_press(move |_, cx| {
                picked.update(cx, |picked, cx| {
                    *picked = id.into();
                    cx.notify();
                });
            })
        });
        div().w_96().child(LookWall::new("looks", say(cx, "主题", "Themes"), 4).cards(cards))
    })]
}
