mod browse;
mod pace;
mod pages;
mod shoot;

use app_kit::{Assets, Spec, Theme, install};
use gpui::{App, Application};

type Done<T> = Result<T, Box<dyn std::error::Error>>;

fn main() {
    let (switches, words): (Vec<String>, Vec<String>) = std::env::args().skip(1).partition(|word| word == "--contrast");
    let contrast = !switches.is_empty();
    let shoot = words.first().is_some_and(|word| word == "--shoot");
    let scroll = words.first().is_some_and(|word| word == "--scroll");
    if words.iter().any(|word| word == "--list") {
        for page in pages::ALL {
            println!("{}", page.name);
        }
        return;
    }
    Application::with_platform(gpui_platform::current_platform(false)).with_assets(Assets).run(move |cx: &mut App| {
        install(Theme::new(&Spec::default()), cx);
        cx.spawn(async move |cx| {
            let done = if scroll { pace::measure(cx).await } else if shoot { shoot::all(&words[1..], contrast, cx).await } else { browse::open(words.first().map(String::as_str), contrast, cx).await };
            if let Err(error) = done {
                eprintln!("{error}");
                std::process::exit(1);
            }
        })
        .detach();
    });
}
