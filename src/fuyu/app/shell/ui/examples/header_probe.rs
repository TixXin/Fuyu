#[path = "header_probe/a11y.rs"]
mod a11y;
#[path = "header_probe/cases.rs"]
mod cases;
#[path = "header_probe/fake.rs"]
mod fake;
#[path = "header_probe/inspect.rs"]
mod inspect;
#[path = "header_probe/shoot.rs"]
mod shoot;

use app_kit::{Assets, Spec, Theme, install};
use gpui::{App, Application};

pub type Done<T> = Result<T, Box<dyn std::error::Error>>;

const USAGE: &str = "用法 / Usage: cargo run --offline -p app-shell-ui --example header_probe --manifest-path src/fuyu/app/Cargo.toml -- --shoot <dir> [filter ...]";

fn parse_args(args: &[String]) -> Result<(String, Vec<String>), String> {
    let Some(flag) = args.first() else {
        return Err(USAGE.to_owned());
    };
    if flag != "--shoot" {
        return Err(format!("不支持的参数 / Unknown argument: {flag}\n{USAGE}"));
    }
    let Some(folder) = args.get(1) else {
        return Err(format!("缺少输出目录 / Missing output directory\n{USAGE}"));
    };
    if folder.is_empty() || folder.starts_with("--") {
        return Err(format!("无效输出目录 / Invalid output directory: {folder}\n{USAGE}"));
    }
    Ok((folder.clone(), args[2..].to_vec()))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (folder, filters) = match parse_args(&args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };
    let selected = match cases::select(&filters) {
        Ok(selected) => selected,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    for case in &selected {
        a11y::probe_case(*case);
    }
    let platform = gpui_platform::current_platform(false);
    Application::with_platform(platform)
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            install(Theme::new(&Spec::default()), cx);
            cx.spawn(async move |cx| {
                if let Err(error) = shoot::run(folder.as_ref(), &filters, cx).await {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            })
            .detach();
        });
}
