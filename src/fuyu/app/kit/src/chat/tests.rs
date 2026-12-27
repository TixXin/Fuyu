use gpui::{AppContext, TestAppContext};

use super::*;
use crate::testing::{Seen, show};

#[gpui::test]
fn adjacent_tools_share_one_toggle_and_a_separate_call_keeps_its_name(cx: &mut TestAppContext) {
    let blocks = vec![
        Block::Tool("读".into(), "a.rs".into()), Block::Tool("写".into(), "b.rs".into()),
        Block::Text("结果".into()), Block::Tool("检查".into(), "正常".into()),
    ];
    let turn = Turn { id: "1".into(), author: "助手".into(), mine: false, blocks };
    let chat = cx.update(|cx| cx.new(|cx| Chat::new("对话", vec![turn], true, cx)));
    let cx = show(cx, move |_, _| div().w_full().h(unit(350.0)).child(chat.clone()));
    cx.need(Role::List, "对话");
    cx.need(Role::ListItem, "助手 · 正在输入");
    cx.need(Role::Button, "检查");
    let title = "工具调用 · 2";
    assert_eq!(cx.need(Role::Button, title).is_expanded(), Some(false));
    cx.press(Role::Button, title);
    assert_eq!(cx.need(Role::Button, title).is_expanded(), Some(true));
}

#[gpui::test]
fn streaming_respects_reading_history_until_end_is_pressed(cx: &mut TestAppContext) {
    let turn = |n: usize, text: &str| Turn {
        id: n.to_string().into(), author: format!("作者 {n}").into(), mine: false, blocks: vec![Block::Text(text.to_owned().into())],
    };
    let turns = (0..24).map(|n| turn(n, "正文")).collect();
    let chat = cx.new(|cx| Chat::new("问答", turns, true, cx));
    let shown = chat.clone();
    let cx = show(cx, move |_, _| div().w_full().h(unit(220.0)).child(shown.clone()));
    cx.need(Role::ListItem, "作者 23 · 正在输入");
    assert!(cx.node(Role::Button, "回到底部").is_none());
    cx.keys("tab home");
    cx.need(Role::Button, "回到底部");
    chat.update(cx, |chat, cx| chat.replace_tail(turn(23, "正文又多了一行"), false, cx));
    cx.need(Role::ListItem, "作者 0");
    assert!(cx.node(Role::ListItem, "作者 23").is_none());
    cx.keys("end");
    cx.need(Role::ListItem, "作者 23");
    assert!(cx.node(Role::Button, "回到底部").is_none());
}
