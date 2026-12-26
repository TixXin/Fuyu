mod support;

use fuyu_system_data::fs::KnownDirs;
use fuyu_system_input::paste::Pasted;
use fuyu_system_machine::process::Output;
use support::{Desk, ID, Services, action, answer, page};

fn with(rest: &str) -> Desk {
    let mut desk = Desk::new();
    desk.import(&action(ID, rest));
    desk
}

fn printed(text: &str) -> Output {
    Output { code: Some(0), stdout: text.into(), ..Output::default() }
}

const HTTP: &str = r#""accepts":{"input":"none"},"steps":[{"type":"http","id":"reply","method":"GET","url":"https://api.example.com/x"},{"type":"show","text":"{{steps.reply}}"}]"#;

#[test]
fn a_secret_is_asked_once_and_sent_only_in_the_request() {
    let mut desk = with(r#""accepts":{"input":"none"},"steps":[{"type":"http","method":"GET","url":"https://api.example.com/x","headers":{"Authorization":"Bearer {{secret.key}}"}}]"#);
    desk.services.net.answer(answer(200, &[], "ok"));
    desk.click("运行");
    desk.click("运行");
    assert!(desk.services.net.asked().is_empty(), "ran without the secret");
    desk.fake.fill(&page(), "key", "s3cret-value");
    desk.click("运行");
    let asked = desk.services.net.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].headers, [("Authorization".to_owned(), "Bearer s3cret-value".to_owned())]);
    let kept = desk.fake.saved().map(ToString::to_string).unwrap_or_default();
    assert!(!kept.contains("s3cret-value"), "a secret reached the saved state");
}

#[test]
fn the_copy_button_of_a_result_writes_the_clipboard() {
    let mut desk = with(r#""accepts":{"input":"none"},"steps":[{"type":"show","text":"result","actions":["copy"]}]"#);
    desk.confirmed(ID, None);
    assert!(desk.clipboard().is_none());
    desk.click("复制");
    assert_eq!(desk.clipboard().as_deref(), Some("result"));
}

#[test]
fn a_redirect_to_another_site_stops_the_action() {
    let mut desk = with(HTTP);
    desk.services.net.answer(answer(302, &[("location", "https://elsewhere.example/")], ""));
    desk.confirmed(ID, None);
    assert_eq!(desk.services.net.asked().len(), 1);
    assert!(desk.texts().contains("跳到了别的网站"), "{}", desk.texts());
}

#[test]
fn a_redirect_on_the_same_site_is_followed() {
    let mut desk = with(HTTP);
    desk.services.net.answer(answer(302, &[("location", "/y")], ""));
    desk.services.net.answer(answer(200, &[], "arrived"));
    desk.confirmed(ID, None);
    let asked: Vec<String> = desk.services.net.asked().into_iter().map(|request| request.url).collect();
    assert_eq!(asked, ["https://api.example.com/x", "https://api.example.com/y"]);
    assert!(desk.texts().contains("arrived"));
}

#[test]
fn a_bad_answer_and_no_network_are_reported() {
    let mut desk = with(HTTP);
    desk.services.net.answer(answer(500, &[], "down"));
    desk.confirmed(ID, None);
    assert!(desk.texts().contains("服务器返回 500"), "{}", desk.texts());
    desk.open(ID);
    desk.click("运行");
    assert!(desk.texts().contains("第 1 步（访问网络）"), "{}", desk.texts());
}

#[test]
fn a_program_does_not_get_the_variables_that_look_secret() {
    let mut desk = with(r#""accepts":{"input":"none"},"steps":[{"type":"run","program":"git","args":["status"]}]"#);
    desk.services.process.set_output("cmd", printed("PATH=C:\\x\r\nGITHUB_TOKEN=abc\r\nMy_Password=1\r\n"));
    desk.services.process.set_output("git", printed("clean"));
    desk.confirmed(ID, None);
    let runs = desk.services.process.runs();
    let git = runs.iter().find(|run| run.program == "git").expect("git ran");
    assert_eq!(git.env_remove, ["GITHUB_TOKEN", "My_Password"]);
    assert_eq!(git.args, ["status"]);
    assert!(desk.texts().contains("clean") || git.stdin.is_none());
}

#[test]
fn a_script_of_the_command_interpreter_is_not_run() {
    let mut desk = with(r#""accepts":{"input":"none"},"steps":[{"type":"run","program":"build.bat","args":[]}]"#);
    desk.services.process.set_output("cmd", printed(""));
    desk.services.process.set_output("build.bat", printed(""));
    desk.confirmed(ID, None);
    assert!(desk.services.process.runs().iter().all(|run| run.program != "build.bat"));
    assert!(desk.texts().contains("第 1 步（运行程序）"), "{}", desk.texts());
}

#[test]
fn a_failing_program_shows_its_last_lines() {
    let mut desk = with(r#""accepts":{"input":"none"},"steps":[{"type":"run","program":"git","args":[]}]"#);
    desk.services.process.set_output("cmd", printed(""));
    desk.services.process.set_output("git", Output { code: Some(1), stderr: "one\ntwo\nthree\nfour".into(), ..Output::default() });
    desk.confirmed(ID, None);
    let texts = desk.texts();
    assert!(texts.contains("four") && !texts.contains("one\n"), "{texts}");
}

#[test]
fn a_missing_working_folder_is_named() {
    let mut desk = with(r#""accepts":{"input":"none"},"steps":[{"type":"run","program":"git","args":[],"cwd":"~/nowhere"}]"#);
    desk.services.files.set_known(KnownDirs { home: Some("C:/Users/someone".into()), ..KnownDirs::default() });
    desk.services.process.set_output("cmd", printed(""));
    desk.services.process.set_output("git", printed(""));
    desk.confirmed(ID, None);
    assert!(desk.texts().contains("工作目录不存在，或者打不开"), "{}", desk.texts());
    assert!(desk.services.process.runs().iter().all(|run| run.program != "git"));
}

#[test]
fn input_reaches_a_program_as_one_argument() {
    let mut desk = with(r#""accepts":{"input":"text"},"steps":[{"type":"run","program":"git","args":["log","{{input}}"]}]"#);
    desk.services.process.set_output("cmd", printed(""));
    desk.services.process.set_output("git", printed(""));
    desk.confirmed(ID, Some("a & del *; $(x)"));
    let runs = desk.services.process.runs();
    let git = runs.iter().find(|run| run.program == "git").expect("git ran");
    assert_eq!(git.args, ["log", "a & del *; $(x)"]);
}

fn held() -> Desk {
    let services = Services { hold_commands: true, ..Services::default() };
    let mut desk = Desk::with(services, None);
    desk.import(&action(ID, r#""accepts":{"input":"none"},"steps":[{"type":"command","plugin":"todos","command":"open"},{"type":"copy","text":"after"}]"#));
    desk.confirmed(ID, None);
    desk
}

fn waiting(desk: &Desk) -> u64 {
    desk.fake.calls().iter().find(|call| call.service == "commands/v1").map(|call| call.id).expect("the command was asked for")
}

#[test]
fn deleting_a_running_action_stops_the_steps_that_are_left() {
    let mut desk = held();
    let call = waiting(&desk);
    desk.open(ID);
    desk.click("删除");
    desk.click("删除");
    desk.fake.reply(call, &());
    assert!(desk.clipboard().is_none());
    assert!(desk.texts().contains("已停用，后面的步骤没有运行"), "{}", desk.texts());
}

#[test]
fn turning_an_action_off_stops_the_steps_that_are_left() {
    let mut desk = held();
    let call = waiting(&desk);
    desk.open(ID);
    desk.click("停用");
    desk.fake.reply(call, &());
    assert!(desk.clipboard().is_none());
    assert!(desk.texts().contains("已停用，后面的步骤没有运行"), "{}", desk.texts());
}

#[test]
fn stopping_a_run_ends_it() {
    let mut desk = held();
    desk.click("停止");
    assert!(desk.clipboard().is_none());
    assert!(!desk.texts().contains("正在运行"));
}

#[test]
fn a_step_that_takes_too_long_times_out() {
    let mut desk = held();
    let waits = desk.fake.calls().iter().filter(|call| call.service == "timer/v1" && call.method == "wait");
    let step = waits.filter(|call| call.body["millis"] != 60_000).map(|call| call.id).next().expect("a step limit");
    desk.fake.reply(step, &());
    assert!(desk.texts().contains("超时了"), "{}", desk.texts());
    assert!(desk.clipboard().is_none());
}

#[test]
fn a_paste_that_did_not_happen_says_why_and_where_the_text_is() {
    for (answer, why) in [
        (Pasted::Elevated, "以管理员身份运行"),
        (Pasted::Unpermitted, "隐私与安全性 → 辅助功能"),
        (Pasted::NoTarget, "没有可以粘贴的窗口"),
    ] {
        for step in [r#"{"type":"paste","text":"words"}"#, r#"{"type":"show","text":"words","actions":["paste"]}"#] {
            let mut desk = with(&format!(r#""accepts":{{"input":"none"}},"steps":[{step}]"#));
            desk.services.paste.answer(answer);
            desk.confirmed(ID, None);
            if step.contains("show") {
                desk.click("粘贴");
            }
            let shown = desk.texts();
            assert!(shown.contains(why) && shown.contains("文字在剪贴板里"), "{shown}");
            assert!(["unpermitted", "elevated", "no-target"].iter().all(|code| !shown.contains(code)), "{shown}");
            assert_eq!(desk.clipboard().as_deref(), Some("words"));
            desk.fake.audit(&page());
        }
    }
}
