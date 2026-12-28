#[path = "issues/keep.rs"]
mod keep;
#[path = "issues/source.rs"]
mod source;
#[path = "issues/walk.rs"]
mod walk;

use std::{cell::Cell, path::PathBuf, rc::Rc, sync::Arc};

use app_kernel::Preferences;
use app_kit::{Assets, Lang, Look, Spec, Theme, install};
use app_shell_core::settings::Language;
use app_shell_settings::{FreshSettings, OpenFresh, SettingsWindow, Source, Target};
use gpui::{
    App, AppContext, Application, AsyncApp, Bounds, QuitMode, Render, WindowBounds, WindowHandle,
    WindowOptions, point, px, size,
};
use source::Sample;
use walk::Walk;

type Done<T> = Result<T, Box<dyn std::error::Error>>;

fn main() -> Done<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [flag, path] = args.as_slice() else { return Err("issues --shoot <目录>".into()) };
    if flag != "--shoot" {
        return Err("issues --shoot <目录>".into());
    }
    let folder = PathBuf::from(path);
    std::fs::create_dir_all(&folder)?;
    let temp = tempfile::tempdir_in(&folder)?;
    let reviews = keep::cases(&folder, temp.path())?;
    let mut jobs = Vec::new();
    for index in 0..5 {
        let path = temp.path().join(format!("case-{index}.json"));
        let kept = Preferences::open(path).0;
        kept.set("language", &Language::Chinese)?;
        kept.set("settings-ground", &if index == 1 { "light" } else { "dark" })?;
        kept.set("settings-sidebar", &serde_json::json!({"open": true, "on_right": index == 1}))?;
        let source = Arc::new(Sample::new(kept.clone()));
        jobs.push(Case { folder: folder.clone(), kept, source });
    }
    let result = Rc::new(Cell::new(None));
    let finished = Rc::clone(&result);
    Application::with_platform(gpui_platform::current_platform(false))
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            cx.set_quit_mode(QuitMode::Explicit);
            cx.set_reduce_motion(true);
            install(Theme::new(&Spec::default()), cx);
            cx.spawn(async move |cx| {
                finished.set(Some(run(jobs, reviews, cx).await));
                cx.update(|cx| cx.quit());
            }).detach();
        });
    result.take().ok_or("离屏窗口已退出")?
}

struct Case {
    folder: PathBuf,
    kept: Preferences,
    source: Arc<Sample>,
}

fn options(w: f32, h: f32) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(w), px(h))))),
        show: false,
        focus: false,
        app_owns_titlebar_drag: true,
        ..WindowOptions::default()
    }
}

impl Case {
    async fn fresh<'a>(&'a self, cx: &mut AsyncApp) -> Done<Walk<'a, FreshSettings>> {
        self.with_source(600., 420., self.source.clone(), cx).await
    }

    async fn with_source<'a>(
        &'a self,
        width: f32,
        height: f32,
        source: Arc<dyn Source>,
        cx: &mut AsyncApp,
    ) -> Done<Walk<'a, FreshSettings>> {
        let opened = OpenFresh { source, kept: self.kept.clone(), island: None };
        let view = cx.update(|cx| cx.open_window(options(width, height), |window, cx| {
            cx.new(|cx| FreshSettings::new_offscreen(opened, window, cx))
        })).await?;
        let walk = Walk { view, case: self };
        walk.frames(6, cx).await?;
        walk.page("general", cx).await?;
        Ok(walk)
    }

    async fn old<'a>(&'a self, cx: &mut AsyncApp) -> Done<Walk<'a, SettingsWindow>> {
        let source = self.source.clone();
        let view = cx.update(|cx| cx.open_window(options(1050., 690.), |window, cx| {
            cx.new(|cx| SettingsWindow::new(source, Target::Page("general"), window, cx))
        })).await?;
        let walk = Walk { view, case: self };
        walk.frames(10, cx).await?;
        Ok(walk)
    }
}

fn dress(zh: bool, large: bool, cx: &mut AsyncApp) {
    let lang = if zh { Lang::Zh } else { Lang::En };
    let look = if zh { Look::Light } else { Look::Dark };
    let font_scale = if large { 1.25 } else { 1.0 };
    cx.update(|cx| Theme::new(&Spec { lang, look, font_scale, ..Spec::default() }).install(cx));
}

async fn run(jobs: Vec<Case>, reviews: Vec<keep::Review>, cx: &mut AsyncApp) -> Done<()> {
    keep::run(reviews, cx).await?;
    let case = &jobs[0];
    dress(false, false, cx);
    let view = case.fresh(cx).await?;
    view.click(452., 283., 1, cx).await?;
    view.shot("select", cx).await?;
    view.keys(&["up", "enter"], cx).await?;
    view.close(cx).await?;
    case.source.record("关窗");
    let view = case.fresh(cx).await?;
    view.shot("pending", cx).await?;
    view.click(452., 283., 1, cx).await?;
    view.click(65., 26., 1, cx).await?;
    view.keys(&["l", "a", "n"], cx).await?;
    case.source.answer.send(false)?;
    view.frames(10, cx).await?;
    view.shot("arrived", cx).await?;
    view.keys(&["escape", "escape"], cx).await?;
    view.click(95., 70., 1, cx).await?;
    view.shot("panel", cx).await?;
    view.keys(&["escape"], cx).await?;
    view.shot("escape", cx).await?;
    view.click(95., 70., 1, cx).await?;
    let old = case.old(cx).await?;
    case.source.answer.send(true)?;
    old.click(925., 190., 1, cx).await?;
    old.shot("old", cx).await?;
    view.keys(&["tab", "tab", "tab", "enter", "enter"], cx).await?;
    view.shot("conflict", cx).await?;
    old.close(cx).await?;
    view.close(cx).await?;
    let case = &jobs[1];
    dress(true, false, cx);
    let view = case.fresh(cx).await?;
    view.click(452., 258., 1, cx).await?;
    view.keys(&["up", "enter"], cx).await?;
    view.click(532., 158., 1, cx).await?;
    view.close(cx).await?;
    case.source.answer.send(false)?;
    case.source.answer.send(false)?;
    let pause = cx.update(|cx| Theme::of(cx).motion.press_gap);
    cx.background_executor().timer(pause).await;
    case.source.record("重开前");
    let view = case.fresh(cx).await?;
    view.page("other-plugins", cx).await?;
    view.shot("cross-page", cx).await?;
    dress(true, true, cx);
    view.frames(6, cx).await?;
    view.click(95., 70., 1, cx).await?;
    view.shot("two-zh", cx).await?;
    dress(false, true, cx);
    view.shot("two-en", cx).await?;
    view.keys(&["tab", "tab", "tab", "tab", "enter", "enter"], cx).await?;
    view.shot("one", cx).await?;
    case.source.answer.send(true)?;
    view.click(80., 251., 2, cx).await?;
    view.shot("processed", cx).await?;
    view.page("general", cx).await?;
    case.source.record("返回通用");
    case.source.answer.send(false)?;
    view.keys(&["ctrl-z"], cx).await?;
    view.frames(6, cx).await?;
    view.click(94., 70., 1, cx).await?;
    view.shot("undo", cx).await?;
    case.source.answer.send(true)?;
    view.keys(&["tab", "tab", "tab", "enter"], cx).await?;
    view.shot("undone", cx).await?;
    view.close(cx).await?;

    dress(false, false, cx);
    let case = &jobs[2];
    let view = case.fresh(cx).await?;
    case.source.answer.send(false)?;
    view.click(452., 283., 1, cx).await?;
    view.keys(&["up", "enter"], cx).await?;
    view.frames(6, cx).await?;
    view.click(95., 70., 1, cx).await?;
    let old = case.old(cx).await?;
    case.source.answer.send(true)?;
    old.click(765., 190., 1, cx).await?;
    view.keys(&["tab", "tab", "tab", "enter", "enter"], cx).await?;
    view.shot("already", cx).await?;
    old.close(cx).await?;
    view.close(cx).await?;

    let case = &jobs[3];
    let view = case.fresh(cx).await?;
    view.click(532., 110., 1, cx).await?;
    view.close(cx).await?;
    let view = case.fresh(cx).await?;
    view.click(95., 70., 1, cx).await?;
    view.shot("login", cx).await?;
    view.close(cx).await?;

    let case = &jobs[4];
    let view = case.fresh(cx).await?;
    view.click(452., 283., 1, cx).await?;
    view.keys(&["up", "enter"], cx).await?;
    view.close(cx).await?;
    case.source.answer.send(false)?;
    cx.background_executor().timer(pause).await;
    case.source.record("重开前");
    let view = case.fresh(cx).await?;
    view.click(95., 70., 1, cx).await?;
    view.keys(&["tab", "tab", "enter"], cx).await?;
    case.source.record("关闭明细");
    cx.background_executor().timer(pause).await;
    view.keys(&["enter"], cx).await?;
    case.source.answer.send(true)?;
    view.keys(&["tab", "tab", "tab", "enter", "enter"], cx).await?;
    view.shot("saved", cx).await?;
    view.keys(&["tab"], cx).await?;
    view.close(cx).await?;
    Ok(())
}
