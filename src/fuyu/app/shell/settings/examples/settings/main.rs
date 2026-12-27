mod demo;

use std::{path::PathBuf, sync::Arc, time::Duration};

use app_kit::{Assets, Lang, Look, Skin, Spec, Theme, install};
use app_shell_settings::{SettingsWindow, Target, pages};
use gpui::{
    App, AppContext, Application, AsyncApp, Bounds, Keystroke, QuitMode, WindowBounds,
    WindowHandle, WindowOptions, point, px, size,
};
use image::{RgbaImage, imageops::replace};

type Done<T> = Result<T, Box<dyn std::error::Error>>;

const GAP: u32 = 16;
const FRAMES: u32 = 25;

struct Sample {
    look: Look,
    skin: Skin,
    lang: Lang,
    width: f32,
    height: f32,
}

fn samples() -> [Sample; 4] {
    let of = |look, skin, lang, width, height| Sample {
        look,
        skin,
        lang,
        width,
        height,
    };
    [
        of(Look::Dark, Skin::Default, Lang::Zh, 1120.0, 760.0),
        of(Look::Light, Skin::Default, Lang::En, 760.0, 600.0),
        of(Look::Dark, Skin::Default, Lang::Zh, 680.0, 420.0),
        of(Look::Dark, Skin::Onyx, Lang::En, 480.0, 400.0),
    ]
}

fn settle(shown: &WindowHandle<SettingsWindow>, cx: &mut App) -> Done<()> {
    cx.update_window((*shown).into(), |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    })?;
    Ok(())
}

async fn shoot(
    sample: &Sample,
    target: Target,
    empty: bool,
    words: &'static str,
    cx: &mut AsyncApp,
) -> Done<RgbaImage> {
    let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(sample.width), px(sample.height)));
    let opening = cx.update(|cx| {
        Theme::new(&Spec {
            look: sample.look,
            skin: sample.skin,
            lang: sample.lang,
            ..Spec::default()
        })
        .install(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            show: false,
            focus: false,
            ..WindowOptions::default()
        };
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| SettingsWindow::new(Arc::new(demo::Demo::new(empty, false)), target, window, cx))
        })
    });
    let shown = opening.await?;
    for _ in 0..5 {
        cx.update(|cx| settle(&shown, cx))?;
        cx.background_executor()
            .timer(Duration::from_secs(1) / FRAMES)
            .await;
    }
    for key in words.split_whitespace() {
        let stroke = Keystroke::parse(key)
            .map_err(|error| error.to_string())?
            .with_simulated_ime();
        cx.update(|cx| {
            cx.update_window(shown.into(), |_, window, cx| {
                window.dispatch_keystroke(stroke, cx)
            })
        })?;
        for _ in 0..3 {
            cx.update(|cx| settle(&shown, cx))?;
            cx.background_executor()
                .timer(Duration::from_secs(1) / FRAMES)
                .await;
        }
    }
    if !words.is_empty() {
        cx.background_executor()
            .timer(Duration::from_secs(1) / 2)
            .await;
        cx.update(|cx| settle(&shown, cx))?;
    }
    let picture = cx.update(|cx| shown.update(cx, |_, window, _| window.render_to_image()))??;
    cx.update(|cx| shown.update(cx, |_, window, _| window.remove_window()))?;
    let (wide, tall) = (picture.size().width.0, picture.size().height.0);
    let mut bytes = picture.into_bytes();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    RgbaImage::from_raw(u32::try_from(wide)?, u32::try_from(tall)?, bytes)
        .ok_or_else(|| "the picture has the wrong length".into())
}

async fn page(
    name: &str,
    target: &Target,
    empty: bool,
    words: &'static str,
    folder: &std::path::Path,
    cx: &mut AsyncApp,
) -> Done<()> {
    let mut all = Vec::new();
    for sample in samples() {
        all.push(shoot(&sample, target.clone(), empty, words, cx).await?);
    }
    let wide = all.iter().map(|one| one.width() + GAP).sum::<u32>() - GAP;
    let tall = all.iter().map(RgbaImage::height).max().unwrap_or(1);
    let mut sheet = RgbaImage::new(wide, tall);
    let mut at = 0;
    for one in &all {
        replace(&mut sheet, one, at, 0);
        at += i64::from(one.width() + GAP);
    }
    sheet.save(folder.join(format!("settings-{name}.png")))?;
    println!("{name}");
    Ok(())
}

async fn all(folder: PathBuf, wanted: Vec<String>, cx: &mut AsyncApp) -> Done<()> {
    std::fs::create_dir_all(&folder)?;
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        cx.set_quit_mode(QuitMode::Explicit);
    });
    let is_wanted = |name: &str| wanted.is_empty() || wanted.iter().any(|word| word == name);
    for id in pages() {
        if is_wanted(id) {
            page(id, &Target::Page(id), false, "", &folder, cx).await?;
        }
    }
    if is_wanted("search") {
        let words = "secondary-f t u c k";
        page("search", &Target::Overview, false, words, &folder, cx).await?;
    }
    if is_wanted("plugin") {
        let target = Target::Plugin("demo/more-9".into());
        page("plugin", &target, false, "", &folder, cx).await?;
    }
    if is_wanted("details") {
        let words = "secondary-f r e m e m b e r s enter";
        page("details", &Target::Overview, false, words, &folder, cx).await?;
    }
    if is_wanted("relocated") {
        let target = Target::Field {
            page: "panel",
            plugin: None,
            key: "island/corner_radius".into(),
        };
        page("relocated", &target, false, "", &folder, cx).await?;
    }
    if is_wanted("runtime") {
        page("runtime", &Target::Overview, false, "secondary-k n o d e", &folder, cx).await?;
    }
    if is_wanted("empty") {
        page("empty", &Target::Page("plugins"), true, "", &folder, cx).await?;
    }
    cx.update(|cx| cx.quit());
    Ok(())
}

fn main() {
    let mut words = std::env::args().skip(1);
    let folder = PathBuf::from(words.next().unwrap_or_else(|| "shots".into()));
    let wanted: Vec<String> = words.collect();
    Application::with_platform(gpui_platform::current_platform(false))
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            install(Theme::new(&Spec::default()), cx);
            cx.spawn(async move |cx| {
                if let Err(error) = all(folder, wanted, cx).await {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            })
            .detach();
        });
}
