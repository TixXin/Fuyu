mod support;

use fuyu_system_machine::process::Output;
use support::{Desk, ID, Services, action, answer, page};

const QUIET: &str = r#""accepts":{"input":"none"},"steps":[{"type":"show","text":"ran"}]"#;
const HTTP: &str = r#""accepts":{"input":"none"},"steps":[{"type":"http","method":"GET","url":"https://api.example.com/x"},{"type":"show","text":"{{prev}}"}]"#;
const BASE: &str = "C:/old/plugins-v3/data/actions";

fn with(rest: &str) -> Desk {
    let mut desk = Desk::new();
    desk.import(&action(ID, rest));
    desk
}

fn saved(desk: &Desk) -> String {
    desk.fake
        .saved()
        .map(ToString::to_string)
        .unwrap_or_default()
}

fn schedules(desk: &Desk) -> usize {
    desk.fake
        .saved()
        .and_then(|state| state.pointer("/library/schedules"))
        .and_then(serde_json::Value::as_array)
        .map_or(0, Vec::len)
}

fn schedule(desk: &mut Desk, kind: &str, value: &str) {
    desk.choose("定时方式", kind);
    desk.fake
        .submit(&page(), &format!("schedule-{ID}-{kind}"), value);
}

#[test]
fn a_hundred_schedules_and_no_more() {
    let mut desk = with(QUIET);
    for _ in 0..101 {
        schedule(&mut desk, "once", "2027-01-16 09:00");
    }
    assert_eq!(schedules(&desk), 100);
    assert!(desk.texts().contains("定时最多 100 个"), "{}", desk.texts());
}

#[test]
fn a_time_written_wrong_adds_nothing() {
    let mut desk = with(QUIET);
    for (kind, value) in [
        ("once", "soon"),
        ("interval", "0"),
        ("interval", "10081"),
        ("interval", "ten"),
        ("daily", "25:00"),
        ("daily", "09:00 8"),
        ("cron", "* * *"),
    ] {
        schedule(&mut desk, kind, value);
        assert!(
            desk.texts().contains("时间写得不对"),
            "{kind} {value}: {}",
            desk.texts()
        );
    }
    assert_eq!(schedules(&desk), 0);
    schedule(&mut desk, "interval", "1");
    schedule(&mut desk, "interval", "10080");
    schedule(&mut desk, "daily", "09:00 1,7");
    schedule(&mut desk, "cron", "0 9 * * 1");
    assert_eq!(schedules(&desk), 4);
}

#[test]
fn the_actions_stop_before_the_state_is_too_large_to_save() {
    let quotes = "\\\"".repeat(30_000);
    let mut desk = Desk::new();
    let mut kept = 0;
    for number in 0..20 {
        let id = format!("local/big{number:05}");
        desk.import(&action(
            &id,
            &format!(
                r#""accepts":{{"input":"none"}},"steps":[{{"type":"copy","text":"{quotes}"}}]"#
            ),
        ));
        if desk.texts().contains("动作太多") {
            break;
        }
        kept += 1;
    }
    assert!((3..20).contains(&kept), "{kept}");
    let size = saved(&desk).len();
    assert!(size < 1 << 20, "the state is {size} bytes");
}

fn tree_size(desk: &mut Desk) -> usize {
    serde_json::to_string(&desk.fake.render(&page()))
        .unwrap()
        .len()
}

#[test]
fn a_paste_far_too_big_for_an_action_is_refused_at_once() {
    let mut desk = Desk::new();
    desk.click("导入");
    desk.fake
        .type_into(&page(), "import", &"x".repeat(2_000_000));
    assert!(desk.texts().contains("动作超过 64 KB"), "{}", desk.texts());
    assert!(saved(&desk).len() < 10_000 && tree_size(&mut desk) < 10_000);
}

#[test]
fn a_very_long_text_to_work_on_is_neither_drawn_nor_kept_and_the_result_is_cut() {
    let mut desk = with(
        r#""accepts":{"input":"text"},"steps":[{"type":"show","text":"{{input}}","actions":["copy"]}]"#,
    );
    let long = "汉".repeat(200_000);
    desk.click("运行");
    let tree = serde_json::to_string(&desk.fake.render(&page())).unwrap();
    let at = tree.find("\"input-").expect("an input box") + 1;
    let key: String = tree[at..].chars().take_while(|one| *one != '"').collect();
    desk.fake.type_into(&page(), &key, &long);
    assert!(tree_size(&mut desk) < 256 * 1024 && saved(&desk).len() < 100_000);
    assert!(
        desk.texts().contains("要处理的文字有 200000 个字"),
        "{}",
        desk.texts().chars().take(400).collect::<String>()
    );
    desk.click("运行");
    assert!(desk.texts().contains("太长了，这里只显示开头"));
    assert!(tree_size(&mut desk) < 256 * 1024);
    desk.click("复制");
    assert_eq!(
        desk.clipboard().map(|text| text.chars().count()),
        Some(200_000)
    );
}

#[test]
fn a_long_list_of_actions_and_a_long_list_of_schedules_still_draw() {
    let mut desk = Desk::new();
    for number in 0..150 {
        let id = format!("local/n{number:07}");
        desk.import(&action(&id, QUIET).replace("试验", &format!("第{number:03}个")));
    }
    desk.home();
    assert!(tree_size(&mut desk) < 10_000);
    let rows = desk.fake.rows(&page(), "actions", 140, 150);
    assert_eq!(rows.len(), 10);
    assert_eq!(rows[9].id, "local/n0000149");
}

#[test]
fn a_hundred_schedules_are_shown_a_page_at_a_time() {
    let mut desk = with(QUIET);
    for _ in 0..25 {
        schedule(&mut desk, "once", "2027-01-16 09:00");
    }
    assert!(
        desk.texts().contains("第 21–25 个，共 25 个"),
        "{}",
        desk.texts()
    );
    desk.click("上一页");
    assert!(
        desk.texts().contains("第 1–20 个，共 25 个"),
        "{}",
        desk.texts()
    );
    desk.click("下一页");
    assert!(desk.texts().contains("第 21–25 个"));
}

#[test]
fn a_very_long_value_is_asked_again_instead_of_remembered() {
    let mut desk = with(
        r#""accepts":{"input":"none"},"params":[{"id":"note","label":"备注","type":"text","remember":true}],"steps":[{"type":"show","text":"ran"}]"#,
    );
    desk.click("运行");
    desk.fake.fill(&page(), "note", "x".repeat(20_000));
    desk.click("运行");
    assert!(saved(&desk).len() < 10_000, "{}", saved(&desk).len());
    desk.click("运行");
    assert!(
        desk.texts().contains("取消"),
        "it did not ask again: {}",
        desk.texts()
    );
}

#[test]
fn a_file_that_cannot_be_read_says_why_in_words() {
    let mut desk = Desk::new();
    desk.services
        .files
        .put("C:/in/big.fuyuaction", "汉".repeat(30_000));
    desk.services
        .files
        .put("C:/in/raw.fuyuaction", vec![0xff, 0xfe, 0x00]);
    desk.click("导入");
    desk.drop_files(&["C:/in/big.fuyuaction"]);
    assert!(desk.texts().contains("动作超过 64 KB"), "{}", desk.texts());
    desk.drop_files(&["C:/in/raw.fuyuaction"]);
    assert!(desk.texts().contains("读不了这个文件"), "{}", desk.texts());
}

#[test]
fn saving_a_secret_before_typing_it_says_so() {
    let mut desk = with(
        r#""accepts":{"input":"none"},"steps":[{"type":"http","method":"GET","url":"https://api.example.com/x","headers":{"Authorization":"{{secret.key}}"}}]"#,
    );
    desk.click("保存密钥「key」");
    assert!(desk.texts().contains("先填密钥「key」"), "{}", desk.texts());
}

#[test]
fn nothing_runs_while_the_secrets_cannot_be_read() {
    let mut desk = with(
        r#""accepts":{"input":"none"},"steps":[{"type":"http","method":"GET","url":"https://api.example.com/x","headers":{"Authorization":"{{secret.key}}"}}]"#,
    );
    desk.services.secrets.set_unreadable(true);
    desk.click("运行");
    assert!(desk.texts().contains("读不到密钥"), "{}", desk.texts());
    assert!(desk.services.net.asked().is_empty());
}

#[test]
fn only_the_side_of_a_branch_that_fits_runs() {
    let steps = r#""accepts":{"input":"text"},"steps":[{"type":"branch","when":{"from":"input","contains":"yes"},"then":[{"type":"show","text":"took then"}],"else":[{"type":"show","text":"took else"}]}]"#;
    for (typed, shown, not) in [
        ("yes please", "took then", "took else"),
        ("no", "took else", "took then"),
    ] {
        let mut desk = with(steps);
        desk.confirmed(ID, Some(typed));
        let texts = desk.texts();
        assert!(texts.contains(shown) && !texts.contains(not), "{texts}");
    }
}

#[test]
fn an_answer_or_an_output_over_a_megabyte_stops_the_action() {
    let large = "x".repeat((1 << 20) + 1);
    let mut desk = with(HTTP);
    desk.services.net.answer(answer(200, &[], &large));
    desk.confirmed(ID, None);
    assert!(
        desk.texts().contains("第 1 步（访问网络）：内容太大"),
        "{}",
        desk.texts()
    );

    let mut desk = with(
        r#""accepts":{"input":"none"},"steps":[{"type":"run","program":"C:/tools/say.exe","args":[]}]"#,
    );
    desk.services.process.set_output(
        "cmd",
        Output {
            code: Some(0),
            ..Output::default()
        },
    );
    desk.services.process.set_output(
        "C:/tools/say.exe",
        Output {
            code: Some(0),
            truncated: true,
            ..Output::default()
        },
    );
    desk.confirmed(ID, None);
    assert!(desk.texts().contains("内容太大"), "{}", desk.texts());
}

#[test]
fn a_time_limit_longer_than_allowed_is_refused() {
    for (step, ok) in [
        (
            r#"{"type":"http","method":"GET","url":"https://api.example.com/x","timeoutMs":30000}"#,
            true,
        ),
        (
            r#"{"type":"http","method":"GET","url":"https://api.example.com/x","timeoutMs":30001}"#,
            false,
        ),
        (
            r#"{"type":"run","program":"git","args":[],"timeoutMs":60000}"#,
            true,
        ),
        (
            r#"{"type":"run","program":"git","args":[],"timeoutMs":60001}"#,
            false,
        ),
    ] {
        let found = actions::check_action(
            &serde_json::from_str(&action(
                ID,
                &format!(r#""accepts":{{"input":"none"}},"steps":[{step}]"#),
            ))
            .unwrap(),
        );
        assert_eq!(found.is_empty(), ok, "{step}: {found:?}");
    }
}

fn held(rest: &str) -> Desk {
    let services = Services {
        hold_commands: true,
        ..Services::default()
    };
    let mut desk = Desk::with(services, None);
    desk.import(&action(ID, rest));
    desk.confirmed(ID, None);
    desk
}

const SECOND_WAITS: &str = r#""accepts":{"input":"none"},"steps":[{"type":"show","text":"one"},{"type":"command","plugin":"todos","command":"open"}]"#;

fn wait_of(desk: &Desk, whole: bool) -> u64 {
    let waits = desk
        .fake
        .calls()
        .iter()
        .filter(|call| call.service == "timer/v1" && call.method == "wait");
    waits
        .filter(|call| (call.body["millis"] == 60_000) == whole)
        .map(|call| call.id)
        .next()
        .expect("a limit")
}

#[test]
fn the_whole_action_stops_after_a_minute() {
    let mut desk = held(SECOND_WAITS);
    let whole = wait_of(&desk, true);
    desk.fake.reply(whole, &());
    assert!(desk.texts().contains("超时了"), "{}", desk.texts());
    assert!(!desk.texts().contains("正在运行"));
}

#[test]
fn the_running_line_and_the_error_name_the_step() {
    let mut desk = held(SECOND_WAITS);
    assert!(desk.texts().contains("（第 2 步）"), "{}", desk.texts());
    let step = wait_of(&desk, false);
    desk.fake.reply(step, &());
    assert!(
        desk.texts().contains("第 2 步（插件命令）"),
        "{}",
        desk.texts()
    );
}

#[test]
fn an_action_for_another_system_does_not_run() {
    let mut desk = with(
        r#""platforms":["macos"],"accepts":{"input":"none"},"steps":[{"type":"copy","text":"ran"}]"#,
    );
    desk.click("运行");
    assert!(
        desk.texts().contains("这个动作不支持当前系统"),
        "{}",
        desk.texts()
    );
    assert!(desk.clipboard().is_none());
}

#[test]
fn a_time_missed_only_because_the_clock_ran_ahead_is_on_again() {
    let mut desk = with(QUIET);
    schedule(&mut desk, "once", "2027-01-16 09:00");
    let start = desk.fake.now();
    desk.fake.pass(40 * 86_400_000);
    desk.ring();
    assert!(
        desk.texts().contains("已错过，没有运行"),
        "{}",
        desk.texts()
    );
    let state = desk.fake.saved().cloned();
    let mut again = Desk::built(Services::default(), state, "zh-CN", Some(start));
    again.open(ID);
    let texts = again.texts();
    assert!(
        !texts.contains("已错过") && texts.contains("下次 2027-01-16 09:00"),
        "{texts}"
    );
}

#[test]
fn format_two_takes_more_kinds_of_input_and_keeps_picked_values_whole() {
    let doc = |format: u8| {
        format!(
            r#"{{"format":{format},"id":"{ID}","title":"试验","accepts":{{"input":"json"}},"steps":[{{"type":"show","text":"{{{{input}}}}"}}]}}"#
        )
    };
    let check = |format| actions::check_action(&serde_json::from_str(&doc(format)).unwrap());
    assert!(!check(1).is_empty());
    assert!(check(2).is_empty(), "{:?}", check(2));
    for (format, took) in [(1, "as text"), (2, "as json")] {
        let mut desk = Desk::new();
        desk.services
            .net
            .answer(answer(200, &[], r#"{"user":{"name":"a"}}"#));
        desk.import(&format!(r#"{{"format":{format},"id":"{ID}","title":"试验","accepts":{{"input":"none"}},"steps":[{{"type":"http","id":"reply","method":"GET","url":"https://api.example.com/x","pick":"user"}},{{"type":"branch","when":{{"from":"steps.reply","kind":"json"}},"then":[{{"type":"show","text":"as json"}}],"else":[{{"type":"show","text":"as text"}}]}}]}}"#));
        desk.confirmed(ID, None);
        assert!(
            desk.texts().contains(took),
            "format {format}: {}",
            desk.texts()
        );
    }
}

#[test]
fn damaged_old_files_leave_everything_off_and_say_so() {
    let services = Services::default();
    services.legacy.set_home("C:/old");
    services.files.put(
        &format!("{BASE}/actions/local_aaaaaaaa.fuyu-action.json"),
        action(ID, QUIET),
    );
    services
        .files
        .put(&format!("{BASE}/state.json"), "{ cut off");
    services.files.put(&format!("{BASE}/schedules.json"), "[]");
    let mut desk = Desk::with(services, None);
    let texts = desk.texts();
    assert!(texts.contains("已停用"), "{texts}");
    assert!(
        texts.contains("搬来的动作都先关着") && texts.contains("定时没有搬过来"),
        "{texts}"
    );
}

#[test]
fn the_widget_holds_twelve_actions_and_no_more() {
    let mut desk = Desk::new();
    for number in 0..13 {
        desk.import(&action(&format!("local/pin{number:05}"), QUIET));
        desk.click("放到面板组件");
    }
    let pinned = desk
        .fake
        .saved()
        .and_then(|state| state.pointer("/library/pinned"))
        .and_then(serde_json::Value::as_array)
        .map(Vec::len);
    assert_eq!(pinned, Some(12));
    assert!(
        desk.texts().contains("面板组件最多放 12 个"),
        "{}",
        desk.texts()
    );
}

fn problems(rest: &str) -> usize {
    actions::check_action(&serde_json::from_str(&action(ID, rest)).unwrap()).len()
}

#[test]
fn at_most_four_parameters_and_twenty_steps() {
    let params = |count: usize| {
        let list: Vec<String> = (0..count)
            .map(|n| format!(r#"{{"id":"p{n}","label":"P","type":"text"}}"#))
            .collect();
        problems(&format!(
            r#""accepts":{{"input":"none"}},"params":[{}],"steps":[{{"type":"show","text":"ran"}}]"#,
            list.join(",")
        ))
    };
    assert_eq!((params(4), params(5)), (0, 1));
    let shows = |count: usize| vec![r#"{"type":"show","text":"ran"}"#; count].join(",");
    let steps = |count: usize| {
        problems(&format!(
            r#""accepts":{{"input":"none"}},"steps":[{}]"#,
            shows(count)
        ))
    };
    assert_eq!((steps(20), steps(21)), (0, 1));
    let nested = |inside: usize| {
        problems(&format!(
            r#""accepts":{{"input":"text"}},"steps":[{{"type":"branch","when":{{"from":"input","contains":"y"}},"then":[{}]}}]"#,
            shows(inside)
        ))
    };
    assert_eq!((nested(19), nested(20)), (0, 1));
}

#[test]
fn a_step_without_a_time_limit_gets_ten_or_fifteen_seconds() {
    let mut desk = with(HTTP);
    desk.services.net.answer(answer(200, &[], "ok"));
    desk.confirmed(ID, None);
    assert_eq!(desk.services.net.asked()[0].total_timeout_ms, 10_000);

    let mut desk = with(
        r#""accepts":{"input":"none"},"steps":[{"type":"run","program":"C:/tools/say.exe","args":[]}]"#,
    );
    desk.services.process.set_output("cmd", Output { code: Some(0), ..Output::default() });
    desk.services.process.set_output("C:/tools/say.exe", Output { code: Some(0), ..Output::default() });
    desk.confirmed(ID, None);
    let runs = desk.services.process.runs();
    let ran = runs
        .iter()
        .find(|run| run.program == "C:/tools/say.exe")
        .expect("it ran");
    assert_eq!(ran.timeout_ms, Some(15_000));
}
