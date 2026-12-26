#[path = "tray/fake.rs"]
mod fake;
#[path = "tray/shoot.rs"]
mod shoot;

use app_kit::{Assets, Spec, Theme, install};
use gpui::{App, Application};

type Done<T> = Result<T, Box<dyn std::error::Error>>;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [flag, folder] = words.as_slice() else {
        eprintln!("tray --shoot <folder>");
        std::process::exit(2);
    };
    if flag != "--shoot" {
        eprintln!("no {flag}");
        std::process::exit(2);
    }
    let folder = folder.clone();
    let platform = gpui_platform::current_platform(false);
    Application::with_platform(platform)
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            install(Theme::new(&Spec::default()), cx);
            cx.spawn(async move |cx| {
                if let Err(error) = shoot::all(folder.as_ref(), cx).await {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            })
            .detach();
        });
}
