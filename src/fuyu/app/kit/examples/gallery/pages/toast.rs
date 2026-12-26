use std::time::Duration;

use app_kit::{Tone, toast::{Toast, Toasts}};
use gpui::{App, AppContext, ParentElement, SharedString, Styled, Window, div, rems};

use super::{State, say, state};

const LONG: Duration = Duration::from_secs(3600);

fn shown(name: &'static str, tall: f32, toasts: Vec<Toast>, cx: &mut App) -> State {
    let shown = cx.new(|cx| {
        let mut shown = Toasts::new(cx);
        for toast in toasts {
            shown.push(toast.stay(LONG), cx);
        }
        shown
    });
    state(name, move |_, _| div().relative().h(rems(tall / 16.0)).child(shown.clone()))
}

fn undo(id: &'static str, words: SharedString) -> Toast {
    Toast::new(id, words).undo()
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let deleted = undo("deleted", say(cx, "删了 3 条记录", "Deleted 3 records"));
    let copied = Toast::new("copied", say(cx, "复制好了", "Copied")).tone(Tone::Good).icon("circle-check");
    let failed = Toast::new("failed", say(cx, "没存上：磁盘满了，腾出一些地方再试一次，刚才写的字还在", "Not saved: the disk is full. Free some space and try again, your text is still here")).tone(Tone::Danger).icon("circle-alert");
    let archived = undo("archived", say(cx, "收起了「修好剪贴板里的图片」", "Archived “Fix images in the clipboard”"));
    vec![shown("undo", 70.0, vec![deleted.clone()], cx), shown("long and gone wrong", 90.0, vec![failed.clone()], cx), shown("three at once", 210.0, vec![copied, archived, failed, deleted], cx)]
}
