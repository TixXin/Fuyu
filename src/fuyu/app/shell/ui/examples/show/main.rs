mod covers;
mod crowd;
mod fake;
mod film;
mod home;
mod live;
mod popup;
#[path = "../board/fake.rs"]
mod samples;
mod scenes;
mod shoot;

use app_kit::{Assets, Lang, Look, Spec, Theme, install};
use gpui::{App, Application};

type Done<T> = Result<T, Box<dyn std::error::Error>>;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let first = words.first().cloned().unwrap_or_default();
    if first == "--pace-headless" {
        film::pace_without_a_window(Lang::Zh);
        return;
    }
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
                let done = match (first.as_str(), folder) {
                    ("--shoot", Some(folder))
                        if !folder.starts_with("--") && !folder.is_empty() =>
                    {
                        shoot::all(folder.as_ref(), &words[2..], cx).await
                    }
                    ("--film", Some(folder)) => film::all(folder.as_ref(), spec.lang, cx).await,
                    ("--shoot", _) => {
                        Err("请指定出图目录 / Usage: --shoot <folder> [scene ...]".into())
                    }
                    ("--pace-on-screen", _) => film::pace_on_screen(spec.lang, cx).await,
                    ("--pace", _) => film::pace(spec.lang, cx).await,
                    ("--film", None) => Err("say where the pictures go".into()),
                    ("--covers", _) => covers::open(cx).await,
                    ("--popup", _) => popup::open(spec.lang, cx).await,
                    ("--materials", _) => live::materials(spec.lang, cx).await,
                    ("--tour", _) => live::open(spec.lang, true, cx).await,
                    (other, _) if other.starts_with("--") => Err(format!("no {other}").into()),
                    _ => live::open(spec.lang, false, cx).await,
                };
                if let Err(error) = done {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            })
            .detach();
        });
}
