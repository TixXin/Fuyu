use std::{cell::RefCell, path::PathBuf, time::Duration};

use gpui::{ClipboardItem, EntityInputHandler, Image as Raw, ImageFormat, TestAppContext, VisualTestContext};

use super::*;
use crate::{hold_while_pasting, testing::{Log, Seen, show}};

fn area(cx: &mut TestAppContext, spec: TextareaSpec) -> (Entity<Textarea>, Log<TextareaSent>, &mut VisualTestContext) {
    let made: Rc<RefCell<Option<Entity<Textarea>>>> = Rc::default();
    let given = Rc::clone(&made);
    let cx = show(cx, move |window, cx| {
        let area = given.borrow_mut().get_or_insert_with(|| cx.new(|cx| Textarea::new(spec.clone(), window, cx))).clone();
        div().child(area)
    });
    let area = made.borrow().clone().expect("it was drawn");
    let log = Log::default();
    let given = log.clone();
    cx.update(|_, cx| cx.subscribe(&area, move |_, sent: &TextareaSent, _| given.add(sent.clone())).detach());
    cx.update(|window, cx| area.update(cx, |area, cx| area.focus(window, cx)));
    cx.run_until_parked();
    (area, log, cx)
}

fn entered(text: &'static str, pictures: &[&'static str]) -> TextareaSent {
    TextareaSent::Entered { text: text.into(), pictures: pictures.iter().map(|key| (*key).into()).collect() }
}

fn chat() -> TextareaSpec {
    TextareaSpec { name: "回复".into(), send: SendWhen::Enter, pictures: 2, history: true, ..TextareaSpec::default() }
}

fn keeper(cx: &mut TestAppContext) -> Log<Pasted> {
    let log = Log::default();
    let given = log.clone();
    cx.update(|cx| {
        keep_pictures(
            Rc::new(move |pasted: Pasted, cx: &mut App| {
                given.add(pasted.clone());
                let timer = cx.background_executor().timer(Duration::from_millis(100));
                cx.background_spawn(async move {
                    timer.await;
                    match pasted {
                        Pasted::Bytes { bytes, .. } if bytes.is_empty() => Err(Trouble::Broken),
                        Pasted::Bytes { bytes, .. } => Ok(format!("kept-{}", bytes[0]).into()),
                        Pasted::File(path) => Ok(path.file_stem().unwrap_or_default().to_string_lossy().into_owned().into()),
                    }
                })
            }),
            cx,
        );
    });
    log
}

fn copy(byte: Option<u8>, cx: &mut VisualTestContext) {
    let image = Raw::from_bytes(ImageFormat::PNG, byte.into_iter().collect());
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_image(&image)));
}

#[gpui::test]
fn enter_sends_or_breaks_the_line(cx: &mut TestAppContext) {
    let (area, log, cx) = area(cx, chat());
    cx.simulate_input("一");
    cx.keys("shift-enter");
    cx.simulate_input("二");
    cx.keys("enter");
    assert_eq!(log.take(), [entered("一\n二", &[])]);
    cx.update(|window, cx| area.update(cx, |area, cx| area.respec(TextareaSpec { send: SendWhen::Pause, ..chat() }, window, cx)));
    cx.keys("enter");
    assert!(log.take().is_empty());
    cx.wait(400);
    assert_eq!(log.take(), [TextareaSent::Text("一\n二\n".into())]);
    cx.keys("secondary-enter");
    assert_eq!(log.take(), [entered("一\n二\n", &[])]);
}

#[gpui::test]
fn enter_can_send_while_every_change_is_told(cx: &mut TestAppContext) {
    let told = |words: &'static str| TextareaSent::Text(words.into());
    let (area, log, cx) = area(cx, TextareaSpec { send: SendWhen::Every, enter_submits: true, ..chat() });
    cx.simulate_input("一");
    cx.keys("shift-enter");
    cx.simulate_input("二");
    assert_eq!(log.take(), [told("一"), told("一\n"), told("一\n二")]);
    cx.keys("enter");
    assert_eq!(log.take(), [entered("一\n二", &[])]);

    let respec = |send, enter_submits, cx: &mut VisualTestContext| cx.update(|window, cx| area.update(cx, |area, cx| area.respec(TextareaSpec { send, enter_submits, ..chat() }, window, cx)));
    respec(SendWhen::Pause, true, cx);
    cx.simulate_input("三");
    cx.keys("enter");
    cx.wait(400);
    assert_eq!(log.take(), [entered("一\n二三", &[])]);
    cx.simulate_input("四");
    cx.wait(400);
    assert_eq!(log.take(), [told("一\n二三四")]);

    respec(SendWhen::Every, false, cx);
    cx.keys("enter");
    assert_eq!(log.take(), [told("一\n二三四\n")]);
}

#[gpui::test]
fn nothing_goes_out_while_a_word_is_composed(cx: &mut TestAppContext) {
    let (area, log, cx) = area(cx, TextareaSpec { send: SendWhen::Every, ..chat() });
    let state = cx.update(|_, cx| area.read(cx).state.clone());
    cx.update(|window, cx| state.update(cx, |state, cx| state.replace_and_mark_text_in_range(None, "ni'hao", None, window, cx)));
    cx.run_until_parked();
    cx.update(|_, cx| area.update(cx, |area, cx| area.enter(cx)));
    assert!(log.take().is_empty());
    cx.update(|window, cx| state.update(cx, |state, cx| state.replace_text_in_range(None, "你好", window, cx)));
    cx.run_until_parked();
    assert_eq!(log.take(), [TextareaSent::Text("你好".into())]);
}

#[gpui::test]
fn it_grows_with_its_words_up_to_a_point(cx: &mut TestAppContext) {
    let (area, _, cx) = area(cx, TextareaSpec { fewest: 1, most: 3, ..chat() });
    let mut tall = |lines: usize| {
        cx.update(|window, cx| area.update(cx, |area, cx| area.set_text(vec!["行"; lines].join("\n"), window, cx)));
        cx.redraw();
        cx.need(Role::MultilineTextInput, "回复").bounds().map(|bounds| bounds.height()).expect("it has a size")
    };
    let (one, two, three, nine) = (tall(1), tall(2), tall(3), tall(9));
    assert!(one < two && two < three, "{one} {two} {three}");
    assert!((three - nine).abs() < 1.0);
    assert!(tall(1) < two);
}

#[gpui::test]
fn what_was_sent_comes_back_with_the_arrows(cx: &mut TestAppContext) {
    let (area, _, cx) = area(cx, chat());
    for text in ["第一句", "第二句"] {
        cx.update(|window, cx| area.update(cx, |area, cx| area.set_text(text, window, cx)));
        cx.keys("enter");
        cx.update(|window, cx| area.update(cx, |area, cx| area.clear(window, cx)));
    }
    let now = |cx: &mut VisualTestContext| cx.update(|_, cx| area.read(cx).text(cx));
    cx.keys("up up");
    assert_eq!(now(cx), "第一句");
    cx.keys("down down");
    assert_eq!(now(cx), "");
    cx.simulate_input("草稿");
    cx.keys("up");
    assert_eq!(now(cx), "草稿");
}

#[gpui::test]
fn a_pasted_picture_is_kept_before_it_is_sent(cx: &mut TestAppContext) {
    let kept = keeper(cx);
    let (_, log, cx) = area(cx, chat());
    cx.simulate_input("看图");
    copy(Some(7), cx);
    cx.keys("secondary-v");
    assert_eq!(kept.take(), [Pasted::Bytes { mime: "image/png".into(), bytes: vec![7] }]);
    assert_eq!(cx.need(Role::Image, "图片 1").description(), Some("加载中"));
    cx.keys("enter");
    assert!(log.take().is_empty());
    cx.wait(200);
    assert_eq!(log.take(), [TextareaSent::Pictures(vec!["kept-7".into()]), entered("看图", &["kept-7"])]);
    cx.press(Role::Button, "删除 图片 1");
    assert_eq!(log.take(), [TextareaSent::Pictures(vec![])]);
}

struct Held(Log<&'static str>);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.add("let go");
    }
}

#[gpui::test]
fn the_clipboard_is_held_from_before_a_paste_until_it_was_read(cx: &mut TestAppContext) {
    let log = Log::default();
    let (held, read) = (log.clone(), log.clone());
    cx.update(|cx| {
        keep_pictures(
            Rc::new(move |_, _| {
                read.add("read");
                Task::ready(Err(Trouble::Broken))
            }),
            cx,
        );
    });
    let (_, _, cx) = area(cx, chat());
    copy(Some(7), cx);
    cx.update(|_, cx| {
        let take = move || {
            held.add("held");
            Some(Held(held.clone()))
        };
        hold_while_pasting(take, cx);
    });
    cx.keys("secondary-v");
    assert_eq!(log.take(), ["held", "read", "let go"]);
    cx.keys("v");
    cx.keys("secondary-a");
    assert!(log.take().is_empty());
}

#[gpui::test]
fn a_long_text_pasted_twice_goes_in_twice_and_whole(cx: &mut TestAppContext) {
    let long: String = (0..4_000).map(|n| format!("第 {n} 行 and some words\n")).collect();
    let (area, _, cx) = area(cx, chat());
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(long.clone())));
    cx.keys("secondary-v");
    cx.keys("secondary-v");
    assert!(cx.update(|_, cx| area.read(cx).text(cx)) == format!("{long}{long}"));

    cx.keys("secondary-a");
    cx.keys("backspace");
    let log = Log::default();
    let (held, busy) = (log.clone(), Rc::new(std::cell::Cell::new(true)));
    cx.update(|_, cx| {
        let take = move || {
            let hold = (!busy.replace(false)).then(|| Held(held.clone()));
            held.add(if hold.is_some() { "held" } else { "busy" });
            hold
        };
        hold_while_pasting(take, cx);
    });
    cx.keys("secondary-v");
    cx.keys("secondary-v");
    assert!(cx.update(|_, cx| area.read(cx).text(cx)) == format!("{long}{long}"));
    assert_eq!(log.take(), ["busy", "held", "let go"]);
}

#[gpui::test]
fn a_paste_from_the_menu_waits_for_the_clipboard_in_the_same_way(cx: &mut TestAppContext) {
    let log = Log::default();
    let (held, read) = (log.clone(), log.clone());
    cx.update(|cx| {
        keep_pictures(
            Rc::new(move |_, _| {
                read.add("read");
                Task::ready(Err(Trouble::Broken))
            }),
            cx,
        );
    });
    let (_, _, cx) = area(cx, chat());
    copy(Some(7), cx);
    cx.update(|_, cx| {
        let take = move || {
            held.add("held");
            Some(Held(held.clone()))
        };
        hold_while_pasting(take, cx);
    });
    cx.dispatch_action(Paste);
    assert_eq!(log.take(), ["held", "read", "let go"]);
}

#[gpui::test]
fn pictures_can_be_given_away_in_the_order_they_were_pasted(cx: &mut TestAppContext) {
    let giving: KeepPicture = Rc::new(|pasted: Pasted, cx: &mut App| {
        let Pasted::File(path) = pasted else { return Task::ready(Err(Trouble::Broken)) };
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let timer = cx.background_executor().timer(Duration::from_millis(if name == "slow" { 300 } else { 100 }));
        cx.background_executor().spawn(async move {
            timer.await;
            if name == "bad" { Err(Trouble::TooBig) } else { Ok(name.into()) }
        })
    });
    let (area, log, cx) = area(cx, TextareaSpec { pictures: 9, giving: Some(giving), ..chat() });
    let paste = |cx: &mut VisualTestContext, names: &[&str]| {
        let files = names.iter().map(|name| Pasted::File(format!("{name}.png").into())).collect();
        cx.update(|_, cx| area.update(cx, |area, cx| area.add(files, cx)));
    };
    cx.simulate_input("看图");
    paste(cx, &["first", "slow", "last"]);
    cx.keys("enter");
    cx.wait(200);
    assert_eq!(log.take(), [TextareaSent::Given(vec!["first".into()])]);
    assert_eq!(cx.need(Role::Image, "图片 2").description(), Some("加载中"));
    cx.wait(200);
    assert_eq!(log.take(), [TextareaSent::Given(vec!["slow".into(), "last".into()]), entered("看图", &[])]);
    assert!(cx.node(Role::Image, "图片 1").is_none());

    paste(cx, &["bad", "good"]);
    cx.wait(200);
    assert_eq!(log.take(), [TextareaSent::Given(vec!["good".into()])]);
    cx.need(Role::Alert, "没存上 · 图片太大");
    cx.press(Role::Button, "删除 图片 1");
    assert!(log.take().is_empty() && cx.node(Role::Image, "图片 1").is_none());

    paste(cx, &["slow", "last"]);
    cx.wait(200);
    assert!(log.take().is_empty());
    cx.press(Role::Button, "删除 图片 1");
    assert_eq!(log.take(), [TextareaSent::Given(vec!["last".into()])]);
}

#[gpui::test]
fn trouble_and_too_many_are_said(cx: &mut TestAppContext) {
    keeper(cx);
    let (area, log, cx) = area(cx, chat());
    copy(None, cx);
    cx.keys("secondary-v enter");
    cx.wait(200);
    assert!(log.take().is_empty());
    cx.need(Role::Alert, "没存上 · 图片打不开");
    cx.press(Role::Button, "删除 图片 1");
    let files = ExternalPaths(["a.png", "b.txt", "c.JPG", "d.gif"].map(PathBuf::from).into_iter().collect());
    cx.update(|_, cx| area.update(cx, |area, cx| area.add(pasted::files(&files), cx)));
    cx.need(Role::Alert, "图片够多了");
    cx.wait(200);
    assert_eq!(cx.update(|_, cx| area.read(cx).pictures()), ["a", "c"]);
}

#[gpui::test]
fn failed_pictures_do_not_consume_quota_on_the_next_paste(cx: &mut TestAppContext) {
    keeper(cx);
    let (area, log, cx) = area(cx, TextareaSpec { pictures: 1, ..chat() });
    copy(None, cx);
    cx.keys("secondary-v");
    cx.wait(200);
    cx.need(Role::Alert, "没存上 · 图片打不开");
    assert!(log.take().is_empty());

    copy(Some(7), cx);
    cx.keys("secondary-v");
    cx.wait(200);
    assert_eq!(log.take(), [TextareaSent::Pictures(vec!["kept-7".into()])]);
    assert!(cx.node(Role::Alert, "图片够多了").is_none());
    assert_eq!(cx.update(|_, cx| area.read(cx).pictures()), ["kept-7"]);
}

#[gpui::test]
fn words_win_over_a_picture_of_them(cx: &mut TestAppContext) {
    let kept = keeper(cx);
    let (area, _, cx) = area(cx, chat());
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("表格".into())));
    cx.keys("secondary-v");
    assert!(kept.take().is_empty());
    assert_eq!(cx.update(|_, cx| area.read(cx).text(cx)), "表格");
}

#[gpui::test]
fn there_can_be_a_limit(cx: &mut TestAppContext) {
    let (area, _, cx) = area(cx, TextareaSpec { max_chars: 3, ..chat() });
    cx.simulate_input("一二");
    cx.keys("left");
    cx.simulate_input("三");
    cx.simulate_input("四");
    assert_eq!(cx.update(|_, cx| area.read(cx).text(cx)), "一三二");
}

#[gpui::test]
fn a_blocked_one_says_so(cx: &mut TestAppContext) {
    let (_, _, cx) = area(cx, TextareaSpec { name: "内容".into(), value: "茶".into(), disabled: true, ..TextareaSpec::default() });
    let node = cx.need(Role::MultilineTextInput, "内容");
    assert!(node.is_disabled());
    assert_eq!(node.value(), Some("茶"));
}

#[gpui::test]
fn letters_before_a_word_that_was_given_up_are_still_told(cx: &mut TestAppContext) {
    let (area, log, cx) = area(cx, TextareaSpec { send: SendWhen::Pause, ..chat() });
    cx.simulate_input("abc");
    let state = cx.update(|_, cx| area.read(cx).state.clone());
    cx.update(|window, cx| state.update(cx, |state, cx| state.replace_and_mark_text_in_range(None, "ni", None, window, cx)));
    cx.wait(2_000);
    assert!(log.take().is_empty());
    cx.update(|window, cx| {
        state.update(cx, |state, cx| {
            state.replace_and_mark_text_in_range(None, "", None, window, cx);
            state.unmark_text(window, cx);
        });
    });
    cx.wait(1_000);
    assert_eq!(log.take(), [TextareaSent::Text("abc".into())]);
}

#[gpui::test]
fn a_text_longer_than_allowed_can_be_made_shorter(cx: &mut TestAppContext) {
    let (area, _, cx) = area(cx, TextareaSpec { value: "12345".into(), max_chars: 3, ..chat() });
    cx.keys("end backspace");
    assert_eq!(cx.update(|_, cx| area.read(cx).text(cx)), "1234");
    cx.simulate_input("6");
    assert_eq!(cx.update(|_, cx| area.read(cx).text(cx)), "1234");
}

#[gpui::test]
fn blur_before_the_ime_finishes_does_not_send_a_draft(cx: &mut TestAppContext) {
    let (editor, log, cx) = area(cx, TextareaSpec { send: SendWhen::Every, ..TextareaSpec::default() });
    let state = cx.update(|_, cx| editor.read(cx).state.clone());
    cx.update(|window, cx| state.update(cx, |state, cx| state.replace_and_mark_text_in_range(None, "ni", None, window, cx)));
    cx.update(|window, cx| editor.update(cx, |editor, cx| editor.hear(&InputEvent::Blur, window, cx)));
    assert!(log.take().is_empty());
    cx.update(|window, cx| state.update(cx, |state, cx| state.replace_text_in_range(None, "你", window, cx)));
    cx.run_until_parked();
    assert_eq!(log.take(), [TextareaSent::Text("你".into())]);
}

#[gpui::test]
fn an_old_pause_cannot_send_after_the_rules_change(cx: &mut TestAppContext) {
    for disabled in [false, true] {
        let (editor, log, cx) = area(cx, TextareaSpec::default());
        cx.simulate_input("a");
        let send = if disabled { SendWhen::Pause } else { SendWhen::Enter };
        cx.update(|window, cx| editor.update(cx, |editor, cx| editor.respec(TextareaSpec { send, disabled, ..TextareaSpec::default() }, window, cx)));
        cx.wait(500);
        assert!(log.take().is_empty());
        if !disabled {
            cx.keys("enter");
            assert_eq!(log.take(), [entered("a", &[])]);
        }
    }
}

#[gpui::test]
fn removing_the_last_pending_picture_resumes_send_once(cx: &mut TestAppContext) {
    keeper(cx);
    let (_, log, cx) = area(cx, chat());
    cx.simulate_input("文字");
    copy(Some(8), cx);
    cx.keys("secondary-v enter");
    assert!(log.take().is_empty());
    cx.press(Role::Button, "删除 图片 1");
    assert_eq!(log.take(), [entered("文字", &[])]);
    cx.wait(200);
    assert!(log.take().is_empty());
}

#[gpui::test]
fn an_appended_line_goes_to_the_end_and_leaves_the_cursor_where_it_was(cx: &mut TestAppContext) {
    let (area, _, cx) = area(cx, chat());
    cx.simulate_input("abcd");
    cx.keys("left left");
    cx.update(|window, cx| area.update(cx, |area, cx| area.append("\nxy", window, cx)));
    cx.simulate_input("_");
    assert_eq!(cx.update(|_, cx| area.read(cx).text(cx)), "ab_cd\nxy");
}

#[gpui::test]
fn a_line_appended_while_a_word_is_composed_waits_for_the_word(cx: &mut TestAppContext) {
    let (area, _, cx) = area(cx, chat());
    let state = cx.update(|_, cx| area.read(cx).state.clone());
    cx.update(|window, cx| state.update(cx, |state, cx| state.replace_and_mark_text_in_range(None, "ni", None, window, cx)));
    cx.update(|window, cx| area.update(cx, |area, cx| area.append("\nxy", window, cx)));
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| area.read(cx).text(cx)), "ni");
    cx.update(|window, cx| state.update(cx, |state, cx| state.replace_text_in_range(None, "你", window, cx)));
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| area.read(cx).text(cx)), "你\nxy");
}
