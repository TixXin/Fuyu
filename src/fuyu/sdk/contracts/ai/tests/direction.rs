use std::cell::{Cell, RefCell};
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use fuyu_api::Failure;
use fuyu_contracts_ai::direction::{
    AUTO, Blocks, EN_ZH, LANGUAGES, Plan, Run, ZH_EN, between, languages_of, normalize, of_line, plan, swapped, translate,
    translate_blocks, translate_keeping_auto, with_source, with_target,
};

fn now<T>(work: impl Future<Output = T>) -> T {
    let mut work = pin!(work);
    let mut context = Context::from_waker(Waker::noop());
    for _ in 0..1_000 {
        if let Poll::Ready(done) = work.as_mut().poll(&mut context) {
            return done;
        }
    }
    panic!("it never finished");
}

fn tagged(text: &str, direction: &str) -> String {
    text.split('\n').map(|line| format!("[{direction}]{line}")).collect::<Vec<_>>().join("\n")
}

fn owned(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|&text| text.to_owned()).collect()
}

async fn a_moment() {
    let mut waited = false;
    poll_fn(|_| if std::mem::replace(&mut waited, true) { Poll::Ready(()) } else { Poll::Pending }).await;
}

#[test]
fn foreign_text_with_stray_chinese_goes_into_chinese_and_mostly_chinese_text_into_english() {
    for text in [
        "Hello world",
        "Error: failed to connect to server 一",
        "Error: timeout 一二三四",
        "确定 取消 Save changes",
        "文件 编辑 Open file now",
        "12345",
        "こんにちは",
    ] {
        assert_eq!(of_line(text), EN_ZH, "{text}");
    }
    for text in ["你好", "打开 Settings 页面", "用 React 和 TypeScript 开发插件"] {
        assert_eq!(of_line(text), ZH_EN, "{text}");
    }
}

#[test]
fn a_text_is_split_only_when_both_ways_have_a_real_share() {
    for text in [
        "hello",
        "12345",
        "文件\nThe quick brown fox jumps over the lazy dog.",
        "Error: failed to connect to server 一",
        "设置\nEnable automatic updates",
        "确定 取消 Save changes",
        "Error: timeout 一二三四",
        "系统设置 保存 取消\r\nEnable automatic updates\r\nCheck for updates",
    ] {
        assert_eq!(plan(text), Plan::Whole(EN_ZH), "{text}");
    }
    for text in ["你好", "你好\n世界", "用 React 和 TypeScript 开发插件", "打开 Settings 页面"] {
        assert_eq!(plan(text), Plan::Whole(ZH_EN), "{text}");
    }
    let mixed = plan("请阅读以下中文说明后再继续\r\nEnable automatic updates\r\nCheck for updates");
    let runs = vec![
        Run { text: "请阅读以下中文说明后再继续".into(), after: "\r\n", direction: ZH_EN },
        Run { text: "Enable automatic updates\r\nCheck for updates".into(), after: "", direction: EN_ZH },
    ];
    assert_eq!(mixed, Plan::Split(runs));
    assert!(matches!(plan("系统设置 保存 取消\nEnable automatic updates"), Plan::Split(_)));
}

#[test]
fn a_mixed_text_goes_out_once_per_way_and_keeps_its_line_ends() {
    let asked = RefCell::new(Vec::new());
    let run = |text: String, direction: String| {
        let answer = tagged(&text, &direction);
        asked.borrow_mut().push((text, direction));
        async move { Ok(answer) }
    };
    let text = "系统设置 保存 取消\nEnable automatic updates\n关闭 确定\nCheck for updates";
    let answer = now(translate(text, AUTO, run));
    let wanted = "[zh-en]系统设置 保存 取消\n[en-zh]Enable automatic updates\n[zh-en]关闭 确定\n[en-zh]Check for updates";
    assert_eq!(answer.as_deref(), Ok(wanted));
    let sent = [("系统设置 保存 取消\n关闭 确定", ZH_EN), ("Enable automatic updates\nCheck for updates", EN_ZH)];
    assert_eq!(asked.take(), sent.map(|(text, direction)| (text.to_owned(), direction.to_owned())));
}

#[test]
fn blank_lines_between_chinese_and_english_paragraphs_stay_where_they_were() {
    let text = "明天上午开会讨论\n\nPlease bring the report\r\n\r\n谢谢大家";
    assert_eq!(now(translate(text, AUTO, |text, _| async move { Ok(text.trim().to_owned()) })).as_deref(), Ok(text));
    let asked = RefCell::new(Vec::new());
    let answer = now(translate(text, AUTO, |text, direction| {
        let answer = tagged(&text, &direction);
        asked.borrow_mut().push(text);
        async move { Ok(answer) }
    }));
    assert_eq!(answer.as_deref(), Ok("[zh-en]明天上午开会讨论\n\n[en-zh]Please bring the report\r\n\r\n[zh-en]谢谢大家"));
    assert_eq!(asked.take(), ["明天上午开会讨论\n谢谢大家", "Please bring the report"]);
}

#[test]
fn lines_that_come_back_in_another_number_are_asked_for_one_by_one() {
    let asked = RefCell::new(Vec::new());
    let answer = now(translate("系统设置 保存 取消\nEnable updates\n关闭 确定", AUTO, |text, _| {
        asked.borrow_mut().push(text.clone());
        async move { Ok(text.replace('\n', " ")) }
    }));
    assert_eq!(answer.as_deref(), Ok("系统设置 保存 取消\nEnable updates\n关闭 确定"));
    assert_eq!(asked.take(), ["系统设置 保存 取消\n关闭 确定", "系统设置 保存 取消", "关闭 确定", "Enable updates"]);
}

#[test]
fn an_engine_that_tells_the_language_itself_keeps_auto_and_only_chinese_lines_are_named() {
    let asked = RefCell::new(Vec::new());
    for (text, direction) in [
        ("こんにちは", AUTO),
        ("你好世界", AUTO),
        ("系统设置 保存 取消\nEnable automatic updates", AUTO),
        ("你好", "ja-zh"),
    ] {
        let answer = now(translate_keeping_auto(text, direction, |text, direction| {
            asked.borrow_mut().push(format!("{direction}:{text}"));
            async move { Ok(text) }
        }));
        assert_eq!(answer.as_deref(), Ok(text));
    }
    let sent = ["auto:こんにちは", "auto:你好世界", "zh-en:系统设置 保存 取消", "auto:Enable automatic updates", "ja-zh:你好"];
    assert_eq!(asked.take(), sent);
}

#[test]
fn blocks_of_one_way_share_a_request() {
    let asked = RefCell::new(Vec::new());
    let texts = owned(&["系统设置 保存 取消", "Enable automatic updates", "确定 取消 Save changes"]);
    let made = now(translate_blocks(&texts, AUTO, |text, direction| {
        let answer = tagged(&text, &direction);
        asked.borrow_mut().push(format!("{direction}:{text}"));
        async move { Ok(answer) }
    }));
    let wanted = ["[zh-en]系统设置 保存 取消", "[en-zh]Enable automatic updates", "[en-zh]确定 取消 Save changes"];
    let wanted = wanted.map(|text| Some(text.to_owned())).to_vec();
    assert_eq!(made, Ok(Blocks { texts: wanted, failure: None }));
    assert_eq!(asked.take(), ["zh-en:系统设置 保存 取消", "en-zh:Enable automatic updates\n确定 取消 Save changes"]);
}

#[test]
fn a_long_page_goes_out_in_several_requests_and_one_that_fails_leaves_only_its_own_blocks_out() {
    let blocks: Vec<String> = ["a", "b", "c", "d"].map(|letter| format!("{letter} ").repeat(1200).trim().to_owned()).to_vec();
    let sent = RefCell::new(Vec::new());
    let shout = |text: String, _: String| {
        sent.borrow_mut().push(text.chars().count());
        async move { if text.starts_with('c') { Err(Failure::new("busy", "busy")) } else { Ok(text.to_uppercase()) } }
    };
    let made = now(translate_blocks(&blocks, EN_ZH, shout)).unwrap();
    assert_eq!(sent.take(), [4799, 4799]);
    assert_eq!(made.texts, [Some(blocks[0].to_uppercase()), Some(blocks[1].to_uppercase()), None, None]);
    assert!(made.failure.unwrap().is("busy"));
    assert!(now(translate_blocks(&blocks[2..3], EN_ZH, shout)).unwrap_err().is("busy"));
}

#[test]
fn three_requests_run_at_a_time_and_none_goes_out_once_nobody_wants_the_answer() {
    let blocks: Vec<String> = (0..6).map(|index| format!("block {index}")).collect();
    let (running, most, sent) = (Cell::new(0), Cell::new(0), Cell::new(0));
    let slow = |text: String, _: String| {
        let (running, most, sent) = (&running, &most, &sent);
        async move {
            sent.set(sent.get() + 1);
            running.set(running.get() + 1);
            most.set(most.get().max(running.get()));
            a_moment().await;
            running.set(running.get() - 1);
            Ok(text.replace('\n', " "))
        }
    };
    let made = now(translate_blocks(&blocks, EN_ZH, slow)).unwrap();
    assert_eq!(made.texts, blocks.iter().cloned().map(Some).collect::<Vec<_>>());
    assert_eq!((most.get(), sent.get()), (3, 7));
    sent.set(0);
    {
        let mut work = pin!(translate_blocks(&blocks, EN_ZH, slow));
        assert!(work.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
    }
    assert_eq!(sent.get(), 1);
}

#[test]
fn one_block_over_the_limit_is_split_where_a_word_ends_and_joined_back() {
    let sent = RefCell::new(Vec::new());
    let long = "word ".repeat(1500).trim().to_owned();
    let echo = |text: String, _: String| {
        sent.borrow_mut().push(text.chars().count());
        async move { Ok(text) }
    };
    let made = now(translate_blocks(std::slice::from_ref(&long), ZH_EN, echo)).unwrap();
    assert_eq!(made.texts, [Some(long.clone())]);
    let lengths = sent.take();
    assert!(lengths.len() == 2 && lengths.iter().all(|length| *length <= 5000), "{lengths:?}");
    let joined = now(translate_blocks(std::slice::from_ref(&long), "en-ja", |_, _| async { Ok("は\n い".to_owned()) })).unwrap();
    assert_eq!(joined.texts, [Some("は いは い".to_owned())]);
}

#[test]
fn directions_are_auto_or_known_pairs() {
    assert_eq!(LANGUAGES.len(), 14);
    for valid in ["auto", "ja-zh", "auto-fr", "zh-ja", "en-de", "ko-zh", "auto-es", "zh-zht"] {
        assert_eq!(normalize(valid), valid);
    }
    for invalid in ["", "bad", "auto-auto", "zh-xx", "xx-en", "zh-en-ja", "en-zh-fr"] {
        assert_eq!(languages_of(invalid), None, "{invalid}");
        assert_eq!(normalize(invalid), AUTO, "{invalid}");
    }
    assert_eq!(languages_of("auto"), Some(("auto", "auto")));
    assert_eq!(languages_of("zh-en"), Some(("zh", "en")));
}

#[test]
fn picking_a_language_or_turning_around_always_makes_a_direction_that_goes_somewhere() {
    assert_eq!(with_target("auto", "fr"), "auto-fr");
    assert_eq!(with_target("auto-fr", "auto"), "auto");
    assert_eq!(with_target("ja-zh", "ja"), "zh-ja");
    assert_eq!(with_source("auto", "ja"), "ja-zh");
    assert_eq!(with_source("auto", "zh"), "zh-en");
    assert_eq!(with_source("auto-fr", "ja"), "ja-fr");
    assert_eq!(with_source("en-ja", "ja"), "ja-en");
    assert_eq!(with_source("ja-zh", "auto"), "auto-zh");
    assert_eq!(between("ja", "auto"), "ja-zh");
    for (direction, other) in [("auto", None), ("auto-fr", None), ("zh-en", Some("en-zh")), ("ja-zh", Some("zh-ja"))] {
        assert_eq!(swapped(direction).as_deref(), other, "{direction}");
    }
}
