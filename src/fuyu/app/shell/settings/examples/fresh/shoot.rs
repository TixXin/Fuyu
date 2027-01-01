mod find;
mod home;
mod plan;
mod steps;

use std::{
    cell::Cell,
    path::Path,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use app_kernel::Preferences;
use app_kit::{Assets, Lang, Spec, Theme, input::{EditorFocus, editor_focus}, install};
use app_shell_core::settings::{FadePreset, Material};
use app_shell_settings::{FreshSettings, OpenFresh, Source};
use fuyu_api::PluginRuntime;
use gpui::{App, AppContext, Application, AsyncApp, BgraImage, InputEvent, KeyUpEvent, QuitMode, WindowHandle, px, size};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};

use crate::{developing, demo::Demo, items, sixty};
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

const CARRIED: &str = r#"{"fuyu_settings":1,"version":"0.6.0","parts":{"look":{"font_scale":1.1},"language":"en","settings-ground":"soft-light","tray":{"visible":true,"cards":[]}}}"#;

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
        let pictures = capture(shot, kept, bar, cx).await.map_err(|error| format!("{}: {error}", shot.page))?;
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
            pictures.into_iter().try_for_each(|(step, picture)| save(&path, step, picture).map_err(|error| error.to_string()))
        }).await?;
    }
    Ok(())
}

fn target(shot: Shot, source: &Demo) -> Done<String> {
    if shot.page.starts_with("home-") || shot.page == "drawer" {
        return Ok("home".to_owned());
    }
    if shot.sixty {
        return Ok(sixty::target(shot.page).to_owned());
    }
    if shot.page.starts_with("carry") {
        return Ok("backup".to_owned());
    }
    if shot.page.starts_with("layout") {
        return Ok("layout".to_owned());
    }
    if shot.page == "developer-list" {
        return Ok("plugin-list".to_owned());
    }
    if shot.page.starts_with("developer") {
        return Ok("developer".to_owned());
    }
    if shot.page == "family" {
        return Ok("plugin:demo/agents".to_owned());
    }
    if shot.page == "secrets" {
        return Ok("plugin:demo/more-10".to_owned());
    }
    if let Some(part) = shot.page.strip_prefix("in-").filter(|part| *part != "back") {
        return Ok(format!("look-{part}"));
    }
    if shot.page.starts_with("act-") {
        return Ok("behavior".to_owned());
    }
    if shot.page.starts_with("look") || shot.page == "in-back" {
        return Ok("look".to_owned());
    }
    if let Some((page, _)) = opened(shot.page) {
        return Ok(page.to_owned());
    }
    if shot.page.starts_with("market-peek") {
        return Ok("market".to_owned());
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

fn opened(page: &str) -> Option<(&'static str, f32)> {
    let (name, part) = page.split_once('-')?;
    let target = match name {
        "plugin" => "plugin-list",
        "market" => "market",
        _ => return None,
    };
    match part {
        "drawer" => Some((target, 1072.0)),
        "filter" => Some((target, 1036.0)),
        _ => None,
    }
}

async fn capture(shot: Shot, kept: Preferences, bar: Preferences, cx: &mut AsyncApp) -> Done<Vec<(Shot, BgraImage)>> {
    let Shot { lang, size: (width, height), .. } = shot;
    let mut source = if shot.find {
        find::demo(shot.page)?
    } else if shot.sixty {
        sixty::demo(shot.page)
    } else {
        Demo::new(shot.page == "layout-empty", shot.page != "node")
    };
    if shot.page.starts_with("developer") {
        source.developing = developing::sample(shot.page);
    }
    if !shot.sixty && shot.page.starts_with("layout") && shot.page != "layout-empty" {
        source.places = Some(sixty::places(&source.facts().cards));
    }
    let samples = if shot.page.starts_with("home") {
        items::setup(&mut source, shot.page, &bar)
    } else if shot.page.starts_with("look") || shot.page.starts_with("in-") || shot.page.starts_with("act-") || matches!(shot.page, "ways-open" | "closing" | "tuck" | "text" | "bar" | "panel" | "motion" | "behavior") {
        items::setup(&mut source, "rich", &bar)
    } else {
        Vec::new()
    };
    if let Some(id) = shot.page.strip_prefix("look-") {
        let mut look = source.look().0;
        let on_light = id.strip_suffix("-light");
        if on_light.is_some() {
            look.shade = app_shell_core::settings::Shade::Light;
        }
        match Material::ALL.into_iter().find(|one| one.id() == on_light.unwrap_or(id)) {
            Some(material) => look.put_on(material),
            None => look.fade_like(FadePreset::Airy),
        }
        source.set_look(&look)?;
    }
    if shot.page == "in-fade" {
        let mut look = source.look().0;
        look.fade_like(FadePreset::Airy);
        source.set_look(&look)?;
    }
    let source = Arc::new(source);
    let target = (!shot.find).then(|| target(shot, &source)).transpose()?;
    let prefs = kept.clone();
    let opening = cx.update(|cx| {
        let initial = match (shot.find, shot.page, lang) {
            (true, "blocks", Lang::En) => Lang::Zh,
            (true, "blocks", Lang::Zh) => Lang::En,
            _ => lang,
        };
        let font_scale = if shot.is_big || shot.page == "home-long" { 1.25 } else { 1.0 };
        Theme::new(&Spec { lang: initial, font_scale, ..Spec::default() }).install(cx);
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
        if shot.page == "backup" || shot.page.starts_with("carry") {
            view.capture_backups(items::backups(), cx);
        }
        if shot.page.starts_with("carry") {
            let folder = std::env::temp_dir().join("fuyu-carry");
            std::fs::create_dir_all(&folder)?;
            let path = folder.join(format!("{}.json", shot.page));
            std::fs::write(&path, if shot.page == "carry-other" { "{}" } else { CARRIED })?;
            view.capture_carry(&path, shot.page == "carry-done", cx);
        }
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
        cx.update(|cx| Theme::new(&Spec { lang, ..Spec::default() }).install(cx));
    }
    let frames = if loading { 0 } else { 5 };
    for _ in 0..frames {
        cx.update(|cx| draw(shown, cx))?;
        cx.background_executor().timer(frame).await;
    }
    if let Some((_, x)) = opened(shot.page) {
        let position = gpui::point(px(x), px(86.0));
        for event in [
            gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent { position, ..Default::default() }),
            gpui::PlatformInput::MouseDown(gpui::MouseDownEvent { button: gpui::MouseButton::Left, position, click_count: 1, ..Default::default() }),
            gpui::PlatformInput::MouseUp(gpui::MouseUpEvent { button: gpui::MouseButton::Left, position, click_count: 1, ..Default::default() }),
        ] {
            cx.update(|cx| home::pointer(shown, event, cx))?;
            cx.background_executor().timer(frame).await;
        }
        for _ in 0..5 {
            cx.update(|cx| draw(shown, cx))?;
            cx.background_executor().timer(frame).await;
        }
    }
    if let Some((x, y)) = rested(shot) {
        let position = gpui::point(px(x), px(y));
        let event = gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent { position, ..Default::default() });
        cx.update(|cx| home::pointer(shown, event, cx))?;
        let rest = cx.update(|cx| Theme::of(cx).motion.rest);
        cx.background_executor().timer(rest).await;
        for _ in 0..5 {
            cx.update(|cx| draw(shown, cx))?;
            cx.background_executor().timer(frame).await;
        }
    }
    if shot.page.starts_with("home-") {
        home::prepare(shown, shot, prefs, cx).await?;
    }
    if shot.page == "drawer" {
        cx.update(|cx| shown.update(cx, |view, _, cx| view.open_drawer(cx)))?;
        for _ in 0..4 {
            cx.update(|cx| draw(shown, cx))?;
            cx.background_executor().timer(frame).await;
        }
    }
    if let Some(keys) = layout_keys(shot.page) {
        cx.update(|cx| shown.update(cx, |view, window, cx| view.focus_places(window, cx)))?;
        for &key in keys {
            cx.update(|cx| {
                draw(shown, cx)?;
                let keystroke = gpui::Keystroke::parse(key)?;
                cx.update_window(shown.into(), |_, window, cx| {
                    window.dispatch_keystroke(keystroke.clone(), cx);
                    window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
                })?;
                Done::Ok(())
            })?;
            cx.background_executor().timer(frame).await;
        }
        for _ in 0..3 {
            cx.update(|cx| draw(shown, cx))?;
            cx.background_executor().timer(frame).await;
        }
    }
    if let Some(name) = shot.page.strip_prefix("act-") {
        cx.update(|cx| cx.set_reduce_motion(false));
        cx.update(|cx| shown.update(cx, |view, window, cx| view.capture_act(name, window, cx)))?;
        let long = match name { "peek" => 2000, "close" => 2700, "edge" => 2300, _ => 1900 };
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(long) {
            cx.update(|cx| draw(shown, cx))?;
            cx.background_executor().timer(frame).await;
        }
    }
    if shot.page == "in-back" {
        for round in 0..4 {
            cx.update(|cx| {
                draw(shown, cx)?;
                cx.update_window(shown.into(), |_, window, cx| {
                    if round < 2 {
                        let event = gpui::ScrollEvent { position: gpui::point(px(600.0), px(620.0)), delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-60.0))), ..Default::default() };
                        window.dispatch_event(event.to_platform_input(), cx);
                    }
                    if round == 3 {
                        window.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx);
                    }
                })?;
                if round == 2 {
                    shown.update(cx, |view, window, cx| view.go("look-fade".into(), window, cx))?;
                }
                Done::Ok(())
            })?;
            cx.background_executor().timer(frame).await;
        }
    }
    if let Some(key) = shot.key {
        cx.update(|cx| find::press(shown, key, cx))?;
        for _ in 0..3 {
            cx.update(|cx| draw(shown, cx))?;
            cx.background_executor().timer(frame).await;
        }
    }
    steps::walk(shown, cx).await?;
    let mut pictures = Vec::new();
    if shot.sixty && let Some((start, keys)) = sixty::keys(shot.page) {
        let mut walk = Walk { shown, shot, frame, keys: Vec::new(), pictures: &mut pictures };
        if start != sixty::Start::Window {
            walk.focus_row(start, cx).await?;
        }
        for (step, &key) in keys.iter().enumerate() {
            walk.press(key, cx).await?;
            if shot.page == "reopen" && step < 2 {
                walk.record(if step == 0 { "key-node" } else { "return" }, cx)?;
            }
            if shot.page == "filtered-out" && step == 0 {
                let tabs = if shot.side == "right-open" { 4 } else { 2 };
                for _ in 0..tabs {
                    walk.press("shift-tab", cx).await?;
                }
                walk.press("space", cx).await?;
            }
            if shot.page == "filtered-out" && step == 1 {
                let start = Instant::now();
                while walk.focus(cx)? != EditorFocus::Empty && start.elapsed() < Duration::from_secs(2) {
                    cx.background_executor().timer(frame).await;
                    cx.update(|cx| draw(shown, cx))?;
                }
            }
        }
        walk.report(shot.page);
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
        pictures.push((shot, picture));
        Done::Ok(pictures)
    })
}

fn rested(shot: Shot) -> Option<(f32, f32)> {
    let narrow = shot.size.0 < 800;
    match shot.page {
        "market-peek" => Some(if narrow { (300.0, 300.0) } else { (683.0, 322.0) }),
        "market-peek-low" => Some(if narrow { (300.0, 390.0) } else { (410.0, 645.0) }),
        _ => None,
    }
}

fn layout_keys(page: &str) -> Option<&'static [&'static str]> {
    match page {
        "layout-keys" => Some(&["right", "right", "down", "down"]),
        "layout-menu" => Some(&["down", "end", "enter"]),
        _ => None,
    }
}

struct Walk<'a> {
    shown: WindowHandle<FreshSettings>,
    shot: Shot,
    frame: Duration,
    keys: Vec<&'static str>,
    pictures: &'a mut Vec<(Shot, BgraImage)>,
}

impl Walk<'_> {
    async fn press(&mut self, key: &'static str, cx: &mut AsyncApp) -> Done<EditorFocus> {
        let keystroke = gpui::Keystroke::parse(key)?;
        cx.update(|cx| cx.update_window(self.shown.into(), |_, window, cx| {
            window.dispatch_keystroke(keystroke.clone(), cx);
            window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
        }))?;
        self.keys.push(key);
        cx.update(|cx| draw(self.shown, cx))?;
        cx.background_executor().timer(self.frame).await;
        self.focus(cx)
    }

    fn focus(&self, cx: &mut AsyncApp) -> Done<EditorFocus> {
        Ok(cx.update(|cx| cx.update_window(self.shown.into(), |_, window, cx| editor_focus(window, cx)))?)
    }

    async fn focus_row(&mut self, start: sixty::Start, cx: &mut AsyncApp) -> Done<()> {
        for step in 1..=20 {
            let focus = self.press("tab", cx).await?;
            if step == 1 && self.shot.page == "reopen" {
                self.record("first-tab", cx)?;
            }
            if focus == EditorFocus::Empty {
                break;
            }
            if step == 20 {
                return Err("按 Tab 没到插件搜索框 / Tab did not reach plugin search".into());
            }
        }
        if self.shot.page == "query-return" {
            for key in ["a", "e", "r", "o", "tab"] {
                self.press(key, cx).await?;
            }
        }
        let select = self.press("tab", cx).await? == EditorFocus::Arrows;
        if self.shot.page != "focus" {
            if select {
                self.press("down", cx).await?;
            }
            let key = match (self.shot.page, select) {
                ("filtered-out", true) => "down",
                ("filtered-out", false) => "right",
                _ => "end",
            };
            self.press(key, cx).await?;
            if select {
                self.press("enter", cx).await?;
            }
        }
        self.press("tab", cx).await?;
        if start == sixty::Start::Node {
            for _ in 0..3 {
                self.press("tab", cx).await?;
            }
        }
        Ok(())
    }

    fn report(&mut self, page: &str) {
        println!("{page} · 按下并松开 / key down + up · {}", self.keys.join(" → "));
        self.keys.clear();
    }

    fn record(&mut self, page: &'static str, cx: &mut AsyncApp) -> Done<()> {
        let picture = cx.update(|cx| {
            draw(self.shown, cx)?;
            Done::Ok(self.shown.update(cx, |_, window, _| window.render_to_image())??)
        })?;
        self.pictures.push((Shot { page, ..self.shot }, picture));
        self.report(page);
        Ok(())
    }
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
    let result = if shot.sixty && sixty::keys(shot.page).is_some() {
        let output = std::fs::File::create(&file)?;
        image.write_with_encoder(PngEncoder::new_with_quality(output, CompressionType::Best, FilterType::NoFilter))
    } else {
        image.save(&file)
    };
    result.map_err(|why| format!("{}: {why}", file.display()))?;
    println!("{}", file.display());
    Ok(())
}
