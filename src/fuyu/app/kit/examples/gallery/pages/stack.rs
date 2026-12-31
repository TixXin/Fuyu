use app_kit::{Dress, Paint, Radius, Size, button::{Button, ButtonStyle}, stack::{Align, Backdrop, Dressed, Fill, Stack}, text::Text};
use gpui::{App, ParentElement, Window};

use super::{State, say, state};

fn block(cx: &App, id: &'static str, zh: &'static str, en: &'static str) -> Stack {
    Stack::new(id).fill(Fill::Card).padded(Size::M).child(Text::plain("t", say(cx, zh, en)))
}

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("across", |_, cx| Stack::new("s").across().child(block(cx, "a", "左", "Left")).child(block(cx, "b", "中", "Middle")).child(block(cx, "c", "右", "Right"))),
        state("between", |_, cx| Stack::new("s").across().align(Align::Between).child(block(cx, "a", "两头", "Both")).child(block(cx, "b", "对齐", "Ends"))),
        state("narrow turns into a column", |_, cx| Stack::new("s").across().narrow(280.0).child(block(cx, "a", "列表", "List").grow(true)).child(block(cx, "b", "详情", "Details").grow(true))),
        state("wrap", |_, cx| {
            Stack::new("s").across().wrap(true).gap(Size::S).children((0_u32..9).map(|at| Stack::new(("w", at)).fill(Fill::Sunken).padded(Size::S).child(Text::plain("t", format!("{} {at}", say(cx, "标签", "Tag"))))))
        }),
        state("title, folds", |_, cx| {
            Stack::new("s").child(Stack::new("open").title(say(cx, "进行中", "In progress")).open(true).child(block(cx, "a", "写预览程序", "Write the gallery"))).child(Stack::new("shut").title(say(cx, "已完成", "Done")).open(false).child(block(cx, "b", "看不见", "Hidden")))
        }),
        state("own colours: a light ground, a gradient, only the accent", |_, cx| {
            let inside = |cx: &App| Stack::new("i").padded(Size::L).child(Text::plain("t", say(cx, "自己的配色", "Own colours"))).child(Button::new("go", say(cx, "开始", "Start")).style(ButtonStyle::Primary));
            let light = Dress { accent: Some(Paint::Custom(0xc2_410c)), base: Some(Paint::Custom(0xff_f7ed)), ink: None };
            let fading = Backdrop { to: Some(Paint::Custom(0x7c_3aed)), border: Some(Paint::Custom(0xa7_8bfa)), radius: Radius::Medium, ..Backdrop::new(Paint::Custom(0x1e_1b4b)) };
            Stack::new("s")
                .child(Dressed::new(light, inside(cx)))
                .child(Dressed::new(Dress::default(), inside(cx)).backdrop(Some(fading)))
                .child(Dressed::new(Dress { accent: Some(Paint::Custom(0xe0_4f9b)), ..Dress::default() }, inside(cx)))
        }),
        state("pressed as a whole", |_, cx| block(cx, "s", "整块能点", "Press anywhere").name(say(cx, "打开", "Open")).on_press(|_, _| {})),
    ]
}
