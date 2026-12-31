#[path = "demo.rs"]
mod demo;
mod developing;
mod island;
mod items;
mod shoot;
mod sixty;

use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::{Assets, Lang, Look, Spec, Theme, install};
use futures::StreamExt;
use app_shell_settings::{Source, CloseWindow, MinimizeWindow, OpenFresh, open_fresh};
use gpui::{App, Application, KeyBinding};

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words.iter().any(|word| !matches!(word.as_str(), "zh" | "en" | "dark" | "light" | "empty" | "sixty")) {
        return shoot::run(&words);
    }
    Application::with_platform(gpui_platform::current_platform(false))
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            let has = |wanted: &str| words.iter().any(|word| word == wanted);
            let spec = Spec {
                lang: if has("en") { Lang::En } else { Lang::Zh },
                look: if has("light") { Look::Light } else { Look::Dark },
                ..Spec::default()
            };
            install(Theme::new(&spec), cx);
            cx.bind_keys([
                KeyBinding::new("cmd-w", CloseWindow, None),
                KeyBinding::new("cmd-m", MinimizeWindow, None),
            ]);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            let kept = std::env::temp_dir().join("fuyu-fresh-settings.json");
            let mut source = if has("sixty") && !has("empty") {
                sixty::demo("")
            } else {
                demo::Demo::new(has("empty"), true)
            };
            let kept = Preferences::open(kept).0;
            if !has("empty") && matches!(kept.get::<serde_json::Value>("island"), Ok(None)) {
                let _ = items::seed("rich", &kept);
            }
            let samples = items::setup(&mut source, if has("empty") { "empty" } else { "rich" }, &kept);
            let island = Some(items::make(&source, &samples, &kept, spec.lang, cx));
            let mut changes = source.look_changes();
            let source = Arc::new(source);
            let (desk, lang) = (Arc::clone(&source), spec.lang);
            cx.spawn(async move |cx| {
                while changes.next().await.is_some() {
                    let look = desk.look().0;
                    cx.update(|cx| {
                        let made = Spec {
                            lang, look: if look.is_dark(true) { Look::Dark } else { Look::Light },
                            base: look.base, ink: look.ink, accent: look.accent, font_scale: look.font_scale as f32, ..Spec::default()
                        };
                        Theme::new(&made).install(cx);
                    });
                }
            }).detach();
            let opening = open_fresh(OpenFresh { source, kept, island }, cx);
            cx.spawn(async move |cx| match opening.await {
                Ok(_) => cx.update(|cx| cx.activate(true)),
                Err(error) => {
                    eprintln!("{error:#}");
                    std::process::exit(1);
                }
            })
            .detach();
        });
}
