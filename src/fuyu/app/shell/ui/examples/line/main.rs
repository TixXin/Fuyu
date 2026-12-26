mod fake;
mod shoot;

use app_kit::{Assets, Spec, Theme, install};
use gpui::{App, Application};

type Done<T> = Result<T, Box<dyn std::error::Error>>;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let platform = gpui_platform::current_platform(false);
    Application::with_platform(platform)
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            install(Theme::new(&Spec::default()), cx);
            cx.spawn(async move |cx| {
                let done = match words.as_slice() {
                    [first, folder] if first == "--shoot" => shoot::all(folder.as_ref(), cx).await,
                    _ => Err("use --shoot <folder>".into()),
                };
                if let Err(error) = done {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            })
            .detach();
        });
}
