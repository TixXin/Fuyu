use std::rc::Rc;

use app_kit::{chat::{Block, Chat, Turn}, code::Code, diff::Diff, unit};
use gpui::{App, AppContext, IntoElement, ParentElement, Styled, Window, div};

use super::{State, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let question = Turn {
        id: "q".into(), author: say(cx, "我", "Me"), mine: true,
        blocks: vec![Block::Text(say(cx, "怎么让数字翻倍？", "How do I double a number?"))],
    };
    let answer = Turn {
        id: "a".into(), author: say(cx, "助手", "Assistant"), mine: false,
        blocks: vec![
            Block::Tool(say(cx, "读取", "Read"), "math.rs".into()),
            Block::Tool(say(cx, "检查", "Check"), "OK".into()),
            Block::Text(say(cx, "用 **乘法**。", "Use **multiplication**.")),
            Block::Content("x * 2".into(), Rc::new(|_, _| Code::new("code", "x * 2").language("rust").into_any_element())),
            Block::Content("-x\n+x * 2".into(), Rc::new(|_, _| Diff::new("diff", "x", "x * 2").into_any_element())),
            Block::Text(say(cx, "还可以写成 **加", "Or try **add")),
        ],
    };
    let chat = cx.new(|cx| Chat::new(say(cx, "对话", "Chat"), vec![question, answer], true, cx));
    vec![state("stream, tools, code, diff", move |_, _| div().w_full().h(unit(420.0)).child(chat.clone()))]
}
