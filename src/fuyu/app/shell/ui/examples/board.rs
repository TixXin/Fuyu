#[path = "board/fake.rs"]
mod fake;
#[path = "board/shoot.rs"]
mod shoot;

use app_kit::{Assets, Spec, Theme, install};
use gpui::{App, Application};

type Done<T> = Result<T, Box<dyn std::error::Error>>;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [first, folder] = words.as_slice() else {
        eprintln!("--shoot <folder>");
        std::process::exit(2);
    };
    if first != "--shoot" {
        eprintln!("--shoot <folder>");
        std::process::exit(2);
    }
    let folder = folder.clone();
    Application::with_platform(gpui_platform::current_platform(false))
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
