use app_kit::{Size, stack::{Align, Fill, Stack}, text::Text};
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
        state("pressed as a whole", |_, cx| block(cx, "s", "整块能点", "Press anywhere").name(say(cx, "打开", "Open")).on_press(|_, _| {})),
    ]
}
