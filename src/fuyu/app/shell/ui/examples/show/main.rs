mod fake;
mod live;
mod shoot;

use app_kit::{Assets, Lang, Look, Spec, Theme, install};
use gpui::{App, Application};

type Done<T> = Result<T, Box<dyn std::error::Error>>;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let shoot = words.first().is_some_and(|word| word == "--shoot");
    let platform = gpui_platform::current_platform(false);
    Application::with_platform(platform)
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            let has = |wanted: &str| words.iter().any(|word| word == wanted);
            let spec = Spec {
                lang: if has("en") { Lang::En } else { Lang::Zh },
                look: if has("light") {
                    Look::Light
                } else {
                    Look::Dark
                },
                ..Spec::default()
            };
            install(Theme::new(&spec), cx);
            let folder = words.get(1).cloned();
            cx.spawn(async move |cx| {
                let done = match (shoot, folder) {
                    (true, Some(folder)) => shoot::all(folder.as_ref(), cx).await,
                    (true, None) => Err("say where the pictures go".into()),
                    (false, _) => live::open(spec.lang, cx).await,
                };
                if let Err(error) = done {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            })
            .detach();
        });
}
