mod find;
mod home;
mod plan;

use std::{
    cell::Cell,
    path::Path,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use app_kernel::Preferences;
use app_kit::{Assets, Lang, Spec, Theme, install};
use app_shell_settings::{FreshSettings, OpenFresh, Source};
use fuyu_api::PluginRuntime;
use gpui::{App, AppContext, Application, AsyncApp, BgraImage, InputEvent, KeyUpEvent, QuitMode, WindowHandle, px, size};

use crate::{demo::Demo, items, sixty};
use plan::Shot;

type Done<T> = Result<T, Box<dyn std::error::Error>>;

pub fn run(words: &[String]) {
    if let Err(error) = start(words) {
        eprintln!("fresh --shoot: {error}");
        std::process::exit(1);
    }
}

fn start(words: &[String]) -> Done<()> {
    let (folder, shots) = plan::plan(words)?;
    std::fs::create_dir_all(&folder).map_err(|why| format!("{}: {why}", folder.display()))?;
    let temp = tempfile::tempdir_in(&folder)?;
    let mut jobs = Vec::with_capacity(shots.len());
    for (index, shot) in shots.into_iter().enumerate() {
        let path = temp.path().join(format!("{index}.json"));
        let (kept, trouble) = Preferences::open(path.clone());
        if let Some(why) = trouble {
            return Err(why.into());
        }
        kept.set("settings-ground", &shot.ground.id())?;
        items::seed(shot.page, &kept)?;
        kept.set("settings-sidebar", &serde_json::json!({
            "open": shot.side.ends_with("-open"),
            "on_right": shot.side.starts_with("right-"),
        }))?;
        jobs.push((shot, kept, path));
    }
    let result = Rc::new(Cell::new(None));
    let finished = Rc::clone(&result);
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(180));
        eprintln!("fresh --shoot: 拍图超时 / timed out after 180s");
        std::process::exit(1);
    });
    Application::with_platform(gpui_platform::current_platform(false))
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            cx.set_quit_mode(QuitMode::Explicit);
            cx.set_reduce_motion(true);
            install(Theme::new(&Spec::default()), cx);
            cx.spawn(async move |cx| {
                finished.set(Some(all(&folder, jobs, cx).await));
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    result.take().ok_or("出图前窗口已退出 / application exited before capturing the window")?
}

fn draw(shown: WindowHandle<FreshSettings>, cx: &mut App) -> Done<()> {
    cx.update_window(shown.into(), |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    })?;
    Ok(())
}

async fn all(folder: &Path, jobs: Vec<(Shot, Preferences, std::path::PathBuf)>, cx: &mut AsyncApp) -> Done<()> {
    for (shot, kept, file) in jobs {
        let bar = if shot.page == "home-failed" {
            let blocked = file.join("bar.json");
            cx.background_spawn(async move { Preferences::open(blocked).0 }).await
        } else {
            kept.clone()
        };
        let picture = capture(shot, kept, bar, cx).await.map_err(|error| format!("{}: {error}", shot.page))?;
        let path = folder.to_owned();
        cx.background_spawn(async move {
            if shot.page.starts_with("home-") && shot.page != "home-failed" {
                let (reopened, error) = Preferences::open(file);
                if let Some(error) = error {
                    return Err(error);
                }
                let island = reopened.get::<serde_json::Value>("island")?;
                println!("{} · reopened island = {island:?}", shot.page);
            }
            save(&path, shot, picture).map_err(|error| error.to_string())
        }).await?;
    }
    Ok(())
}

fn target(shot: Shot, source: &Demo) -> Done<String> {
    if shot.page.starts_with("home-") {
        return Ok("home".to_owned());
    }
    if shot.sixty {
        return Ok(sixty::target(shot.page).to_owned());
    }
    let runtime = match shot.page {
        "node" => PluginRuntime::Node,
        "rust" | "changed" | "search" => PluginRuntime::Rust,
        page => return Ok(page.to_owned()),
    };
    let facts = source.facts();
    let card = facts.cards.iter()
        .find(|card| card.runtime == runtime && card.settings && facts.entries.iter().any(|entry| entry.plugin == card.plugin))
        .ok_or_else(|| format!("缺少示例卡片 / missing demo card for {}", shot.page))?;
    Ok(format!("plugin:{}", card.plugin))
}

async fn capture(shot: Shot, kept: Preferences, bar: Preferences, cx: &mut AsyncApp) -> Done<BgraImage> {
    let Shot { lang, ground, size: (width, height), .. } = shot;
    let mut source = if shot.find {
        find::demo(shot.page)?
    } else if shot.sixty {
        sixty::demo(shot.page)
    } else {
        Demo::new(false, shot.page != "node")
    };
    let samples = if shot.page.starts_with("home") {
        items::setup(&mut source, shot.page, &bar)
    } else {
        Vec::new()
    };
    let source = Arc::new(source);
    let target = (!shot.find).then(|| target(shot, &source)).transpose()?;
    let prefs = kept.clone();
    let opening = cx.update(|cx| {
        let initial = match (shot.find, shot.page, lang) {
            (true, "blocks", Lang::En) => Lang::Zh,
            (true, "blocks", Lang::Zh) => Lang::En,
            _ => lang,
        };
        let font_scale = if shot.page == "home-long" { 1.25 } else { 1.0 };
        Theme::new(&Spec { lang: initial, look: ground.look(), font_scale, ..Spec::default() }).install(cx);
        let island = match shot.page {
            "home-offline" => None,
            "home-conflict" => Some(crate::island::made(lang, &samples, source.island().0, cx)),
            _ => Some(items::make(&source, &samples, &bar, lang, cx)),
        };
        let opened = OpenFresh { source, kept, island };
        FreshSettings::open_hidden(opened, size(px(width.into()), px(height.into())), cx)
    });
    let shown = opening.await?;
    let frame = cx.update(|cx| Theme::of(cx).motion.frame);
    let start = Instant::now();
    let loading = shot.sixty && shot.page == "loading";
    while !loading && !cx.update(|cx| shown.update(cx, |view, _, _| view.loaded()))? {
        if start.elapsed() > Duration::from_secs(15) {
            return Err("等待设置数据超时 / timed out waiting for settings data".into());
        }
        cx.background_executor().timer(frame).await;
    }
    cx.update(|cx| shown.update(cx, |view, window, cx| -> Done<()> {
        let Some(target) = target else {
            return find::search(shot, view, window, cx);
        };
        view.go(target.into(), window, cx);
        if shot.sixty && let Some((filter, query)) = sixty::filter(shot.page) {
            let mut place = serde_json::to_value(view.bookmark(window, cx))?;
            place["filter"] = filter.into();
            place["plugins"] = query.into();
            view.resume(serde_json::from_value(place)?, window, cx);
        }
        match shot.page {
            "search" => {
                let query = if lang == Lang::Zh { "剪贴板" } else { "clipboard" };
                view.capture_results(Some(query.into()), window, cx);
            }
            "changed" => view.capture_results(None, window, cx),
            _ => {}
        }
        Ok(())
    }))??;
    if shot.find && shot.page == "blocks" {
        cx.update(|cx| Theme::new(&Spec { lang, look: ground.look(), ..Spec::default() }).install(cx));
    }
    let frames = if loading { 0 } else { 5 };
    for _ in 0..frames {
        cx.update(|cx| draw(shown, cx))?;
        cx.background_executor().timer(frame).await;
    }
    if shot.page.starts_with("home-") {
        home::prepare(shown, shot, prefs, cx).await?;
    }
    if let Some(key) = shot.key {
        cx.update(|cx| find::press(shown, key, cx))?;
        for _ in 0..3 {
            cx.update(|cx| draw(shown, cx))?;
            cx.background_executor().timer(frame).await;
        }
    }
    if shot.sixty && let Some((tabs, keys)) = sixty::keys(shot.page) {
        cx.update(|cx| cx.update_window(shown.into(), |_, window, cx| window.focus_next(cx)))?;
        cx.update(|cx| draw(shown, cx))?;
        for key in std::iter::repeat_n("tab", tabs).chain(keys.iter().copied()) {
            let keystroke = gpui::Keystroke::parse(key)?;
            cx.update(|cx| cx.update_window(shown.into(), |_, window, cx| {
                window.dispatch_keystroke(keystroke.clone(), cx);
                window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
            }))?;
            cx.update(|cx| draw(shown, cx))?;
            cx.background_executor().timer(frame).await;
        }
    }
    cx.update(|cx| {
        draw(shown, cx)?;
        let picture = shown.update(cx, |view, window, _| -> Done<_> {
            if loading && view.loaded() {
                return Err("已错过加载画面 / data arrived before capture".into());
            }
            let scale = window.scale_factor();
            let viewport = window.viewport_size();
            let (w, h) = (f32::from(viewport.width), f32::from(viewport.height));
            println!("{}: {width}x{height}, viewport {w}x{h}, scale {scale}", shot.page);
            Ok(window.render_to_image()?)
        })??;
        shown.update(cx, |_, window, _| window.remove_window())?;
        Done::Ok(picture)
    })
}

fn save(folder: &Path, shot: Shot, picture: BgraImage) -> Done<()> {
    let size = picture.size();
    let (width, height) = (u32::try_from(size.width.0)?, u32::try_from(size.height.0)?);
    if width == 0 || height == 0 {
        return Err("图像为空 / empty image".into());
    }
    let mut bytes = picture.into_bytes();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let image = image::RgbaImage::from_raw(width, height, bytes).ok_or("图片尺寸不对 / invalid image dimensions")?;
    let file = folder.join(shot.filename(width, height));
    image.save(&file).map_err(|why| format!("{}: {why}", file.display()))?;
    println!("{}", file.display());
    Ok(())
}
