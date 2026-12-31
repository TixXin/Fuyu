use app_kernel::{Plugin, Source, Status, Why};
use app_shell_settings::developer::{Clash, Developing, Local};
use fuyu_api::{PluginRuntime, Words};

const HOUR: u64 = 3_600_000;

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}

fn local(id: &str, title: (&str, &str), folder: &str, hours: u64) -> Local {
    Local {
        id: id.into(),
        title: Words::new(title.0.into(), title.1.into()),
        folder: format!("/Users/me/plugins/target/fuyu/{folder}"),
        loaded_at: Some(now() - hours * HOUR),
        is_on: true,
        failure: None,
    }
}

pub fn sample(page: &str) -> Developing {
    let command = ["\"/Applications/Fuyu Next.app/Contents/MacOS/fuyu-cli\" plugin dev ".into(), " --app \"/Applications/Fuyu Next.app\"".into()];
    if page != "developer" && page != "developer-list" {
        return Developing { is_on: page == "developer-none", command, ..Developing::default() };
    }
    let mut broken = local("demo/clipboard-history", ("剪贴板历史", "Clipboard history"), "clipboard-history", 5);
    broken.failure = Some("error[E0425]: cannot find value `kept`\n --> src/lib.rs:42:17".into());
    let mut paused = local("demo/more-3", ("日历", "Calendar"), "calendar", 26);
    paused.is_on = false;
    let was = Plugin {
        runtime: PluginRuntime::Rust, id: "demo/weather".into(), version: "0.3.0".into(), official: true, source: Source::Official,
        since: 1, manifest: None, folder: "weather".into(), status: Status::Off { why: Some(Why::User) }, slowed: false,
    };
    let clash = Clash {
        id: "demo/weather".into(), title: Words::new("天气".into(), "Weather".into()),
        folder: "/Users/me/plugins/target/fuyu/weather".into(), version: "0.4.0".into(), was,
    };
    let local = vec![local("demo/timer", ("倒计时", "Timer"), "timer", 0), broken, paused];
    Developing { is_on: true, local, clashes: vec![clash], command }
}
