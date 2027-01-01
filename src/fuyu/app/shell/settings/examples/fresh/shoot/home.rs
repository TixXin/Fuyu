use std::{path::PathBuf, sync::Arc, time::Instant};

use app_kernel::Preferences;
use app_kit::{Lang, Theme};
use app_shell_core::bar::items::{Placement, Zone};
use app_shell_settings::{FreshSettings, OpenFresh};
use app_shell_ui::Island;
use gpui::{
    App, AppContext, AsyncApp, Entity, InputEvent, KeyUpEvent, Keystroke, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, WindowHandle, point, px,
};

use super::{Done, Shot, draw};
use crate::{demo::Demo, items};

type View = WindowHandle<FreshSettings>;

pub(super) fn pointer(view: View, event: PlatformInput, cx: &mut App) -> Done<()> {
    cx.update_window(view.into(), |_, window, cx| {
        window.dispatch_event(event, cx);
    })?;
    draw(view, cx)
}

pub(super) fn moved(view: View, position: Point<Pixels>, cx: &mut App) -> Done<()> {
    pointer(view, PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx)
}

pub(super) fn down(view: View, position: Point<Pixels>, cx: &mut App) -> Done<()> {
    pointer(view, PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx)?;
    pointer(view, PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left, position, click_count: 1, modifiers: Default::default(), first_mouse: false,
    }), cx)
}

pub(super) fn second(view: View, position: Point<Pixels>, cx: &mut App) -> Done<()> {
    pointer(view, PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx)?;
    pointer(view, PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Right, position, click_count: 1, modifiers: Default::default(), first_mouse: false,
    }), cx)
}

pub(super) fn up(view: View, position: Point<Pixels>, cx: &mut App) -> Done<()> {
    pointer(view, PlatformInput::MouseUp(MouseUpEvent {
        button: MouseButton::Left, position, click_count: 1, modifiers: Default::default(),
    }), cx)
}

pub(super) fn key(view: View, key: &'static str, cx: &mut App) -> Done<()> {
    let keystroke = Keystroke::parse(key)?;
    cx.update_window(view.into(), |_, window, cx| {
        window.dispatch_keystroke(keystroke.clone(), cx);
        window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
    })?;
    draw(view, cx)
}

pub(super) async fn frames(view: View, count: usize, cx: &mut AsyncApp) -> Done<()> {
    let frame = cx.update(|cx| Theme::of(cx).motion.frame);
    for _ in 0..count {
        cx.update(|cx| draw(view, cx))?;
        cx.background_executor().timer(frame).await;
    }
    Ok(())
}

async fn fold(view: View, cx: &mut AsyncApp) -> Done<()> {
    cx.update(|cx| view.update(cx, |view, window, cx| view.set_stage_open(false, window, cx)))?;
    frames(view, 8, cx).await
}

fn spot(view: View, what: &str, cx: &App) -> Done<Point<Pixels>> {
    let found = view.read_with(cx, |view, cx| view.stage_point(what, cx))?;
    Ok(found.ok_or_else(|| format!("岛上找不到 / nothing on the island at {what}"))?)
}

async fn pull(view: View, undone: bool, cx: &mut AsyncApp) -> Done<()> {
    let visit = |page: &'static str, cx: &mut AsyncApp| cx.update(|cx| view.update(cx, |view, window, cx| view.go(page.into(), window, cx)));
    visit("panel", cx)?;
    frames(view, 6, cx).await?;
    cx.update(|cx| {
        let edge = spot(view, "edge", cx)?;
        down(view, edge, cx)?;
        hold(view, edge + point(px(20.0), px(0.0)), cx)?;
        hold(view, edge + point(px(40.0), px(0.0)), cx)?;
        up(view, edge + point(px(40.0), px(0.0)), cx)
    })?;
    frames(view, 8, cx).await?;
    if undone {
        visit("look", cx)?;
        frames(view, 6, cx).await?;
        cx.update(|cx| key(view, if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" }, cx))?;
        frames(view, 8, cx).await?;
    }
    Ok(())
}

fn hold(view: View, position: Point<Pixels>, cx: &mut App) -> Done<()> {
    pointer(view, PlatformInput::MouseMove(MouseMoveEvent {
        position, pressed_button: Some(MouseButton::Left), ..Default::default()
    }), cx)
}

fn island(view: View, scene: &str, cx: &mut App) -> Done<()> {
    let first = spot(view, "pill:demo/timer#left", cx)?;
    match scene {
        "drag" | "drop" | "esc" | "miss" => {
            let center = spot(view, "center", cx)?;
            let target = center + point(px(0.0), px(if scene == "miss" { 110.0 } else { 28.0 }));
            down(view, first, cx)?;
            hold(view, first + point(px(9.0), px(0.0)), cx)?;
            hold(view, spot(view, "left", cx)?, cx)?;
            hold(view, target, cx)?;
            match scene {
                "drop" | "miss" => up(view, target, cx)?,
                "esc" => key(view, "escape", cx)?,
                _ => {}
            }
            println!("home-island-{scene} · dragging = {}", cx.has_active_drag());
            Ok(())
        }
        "pick" => {
            let at = spot(view, "demo/more-4#now", cx)?;
            down(view, at, cx)?;
            up(view, at, cx)
        }
        _ => Err(format!("未知场景 / unknown scene {scene}").into()),
    }
}

fn interact(view: View, shot: Shot, cx: &mut App) -> Done<()> {
    let area = cx.update_window(view.into(), |_, window, _| window.viewport_size())?;
    let sheet = f32::from(area.height) - 52.0;
    let narrow = shot.size.0 == 600;
    let bottom = 52.0 + if narrow { 12.0 } else { 24.0 }
        + (sheet * 0.42).clamp(128.0, 360.0) + 48.0;
    let left = if shot.side == "left-open" { 280.0 } else { 34.0 };
    let right = f32::from(area.width) - if shot.side == "right-open" { 280.0 } else { 34.0 };
    if matches!(shot.page, "home-open" | "close") {
        view.update(cx, |view, window, cx| view.set_stage_open(shot.page == "home-open", window, cx))?;
        return draw(view, cx);
    }
    if shot.page == "home-glance" {
        view.update(cx, |view, window, cx| view.set_stage_glance(window, cx))?;
        return draw(view, cx);
    }
    let wrap = narrow && shot.side.ends_with("-open") && shot.lang == Lang::En;
    if let Some(scene) = shot.page.strip_prefix("home-island-") {
        return island(view, scene, cx);
    }
    let first = point(px(left + 66.0), px(bottom + if wrap { 122.0 } else { 105.0 }));
    down(view, first, cx)?;
    if matches!(shot.page, "home-drag" | "home-cancel" | "home-drop" | "home-return") {
        let end = point(px(right - 110.0), first.y);
        for position in [first + point(px(9.0), px(0.0)), end] {
            pointer(view, PlatformInput::MouseMove(MouseMoveEvent {
                position, pressed_button: Some(MouseButton::Left), ..Default::default()
            }), cx)?;
        }
        if shot.page == "home-cancel" {
            key(view, "escape", cx)?;
        }
        if shot.page == "home-return" {
            println!("home-return · dragging = {}", cx.has_active_drag());
            view.update(cx, |view, window, cx| {
                view.go("general".into(), window, cx);
                view.reload(cx);
            })?;
            println!("home-return · after leaving = {}", cx.has_active_drag());
        }
        if shot.page != "home-drag" {
            up(view, end, cx)?;
        }
    } else {
        up(view, first, cx)?;
        if matches!(shot.page, "home-menu" | "home-hide") {
            key(view, "shift-f10", cx)?;
            if shot.page == "home-hide" {
                for pressed in ["end", "up", "up", "enter"] {
                    key(view, pressed, cx)?;
                }
            }
        } else {
            key(view, "alt-down", cx)?;
        }
    }
    Ok(())
}

pub(super) async fn prepare(view: View, shot: Shot, kept: Preferences, cx: &mut AsyncApp) -> Done<()> {
    if items::sequence(shot.page).is_some() {
        return sequence(shot, kept, cx).await;
    }
    if shot.page.starts_with("home-pull") {
        return pull(view, shot.page == "home-pull-undo", cx).await;
    }
    if shot.page.starts_with("home-") && !matches!(shot.page, "home-open" | "home-glance") {
        fold(view, cx).await?;
    }
    match shot.page {
        "home-return" => {
            cx.update(|cx| interact(view, Shot { page: "home-move", ..shot }, cx))?;
            frames(view, 8, cx).await?;
            cx.update(|cx| interact(view, shot, cx))?;
            frames(view, 5, cx).await?;
            cx.update(|cx| view.update(cx, |view, window, cx| view.go("home".into(), window, cx)))?;
            frames(view, 5, cx).await?;
            for page in ["home-open", "close"] {
                cx.update(|cx| interact(view, Shot { page, ..shot }, cx))?;
                frames(view, 8, cx).await?;
            }
            return Ok(());
        }
        "home-long" => {
            let x = if shot.side == "left-open" { 310.0 } else { 70.0 };
            let position = point(px(x), px(130.0));
            cx.update(|cx| pointer(view, PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx))?;
            let event = ScrollEvent {
                position, delta: ScrollDelta::Pixels(point(px(0.0), px(-1000.0))), ..Default::default()
            };
            cx.update(|cx| pointer(view, event.to_platform_input(), cx))?;
            return frames(view, 3, cx).await;
        }
        "home-conflict" => {
            let changed = kept.clone();
            cx.background_spawn(async move {
                let timer = Placement::new("demo/timer#left", Zone::Right);
                changed.set("island", &serde_json::json!({"bar_items":[timer]}))
            }).await?;
        }
        "home-open" | "home-glance" | "home-drag" | "home-cancel" | "home-drop" | "home-move" | "home-undo"
        | "home-menu" | "home-hide" | "home-failed" => {}
        page if page.starts_with("home-island-") => {}
        _ => return Ok(()),
    }
    cx.update(|cx| interact(view, shot, cx))?;
    frames(view, 8, cx).await?;
    if shot.page == "home-undo" {
        let before = cx.background_spawn(async move { kept.get::<serde_json::Value>("island") }).await?;
        println!("{} · before undo = {before:?}", shot.page);
        cx.update(|cx| key(view, if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" }, cx))?;
        frames(view, 8, cx).await?;
    }
    Ok(())
}

struct Session {
    view: View,
    island: Entity<Island>,
    kept: Preferences,
}

impl Session {
    async fn open(path: PathBuf, shot: Shot, cx: &mut AsyncApp) -> Done<Self> {
        let (kept, error) = cx.background_spawn(async move { Preferences::open(path) }).await;
        if let Some(error) = error {
            return Err(error.into());
        }
        let mut source = Demo::new(false, true);
        let samples = items::setup(&mut source, shot.page, &kept);
        let island = cx.update(|cx| items::make(&source, &samples, &kept, shot.lang, cx));
        let opened = OpenFresh { source: Arc::new(source), kept: kept.clone(), island: Some(island.clone()) };
        let dimensions = gpui::size(px(shot.size.0.into()), px(shot.size.1.into()));
        let view = cx.update(|cx| FreshSettings::open_hidden(opened, dimensions, cx)).await?;
        let start = Instant::now();
        while !cx.update(|cx| view.update(cx, |this, _, _| this.loaded()))? {
            if start.elapsed().as_secs() > 15 {
                return Err("等待设置数据超时 / settings did not load".into());
            }
            frames(view, 1, cx).await?;
        }
        fold(view, cx).await?;
        Ok(Self { view, island, kept })
    }

    fn close(self, cx: &mut AsyncApp) -> Done<()> {
        cx.update(|cx| self.view.update(cx, |_, window, _| window.remove_window()))?;
        Ok(())
    }

    async fn report(&self, step: &str, cx: &mut AsyncApp) -> Done<()> {
        frames(self.view, 8, cx).await?;
        let saved = self.kept.get::<serde_json::Value>("island")?;
        let compact = |id: &str| id.split_once('#').unwrap().1.to_owned();
        cx.update(|cx| {
            let island = self.island.read(cx);
            let layout = island.bar_layout();
            let candidates = |items: &[app_shell_core::bar::items::Offered]| items.iter()
                .map(|o| format!("{}:{:?}{}", compact(&o.id), o.zone, o.rank)).collect::<Vec<_>>().join(" ");
            let order: String = layout.items.iter().map(|i| compact(&i.id)).collect();
            println!("{step} · {saved:?} · {} / {} / {} → {order}", candidates(&island.bar_originals()),
                candidates(&island.bar_offers_for(&[])), candidates(&layout.offered));
        });
        Ok(())
    }

    async fn record(&self, shot: Shot, step: &str, cx: &mut AsyncApp) -> Done<()> {
        self.report(step, cx).await?;
        let picture = cx.update(|cx| self.view.update(cx, |_, window, _| window.render_to_image()))??;
        let path = PathBuf::from(std::env::args_os().nth(2).ok_or("缺少拍图目录 / missing folder")?).join(step);
        cx.background_spawn(async move {
            std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            super::save(&path, shot, picture).map_err(|e| e.to_string())
        }).await?;
        Ok(())
    }

    fn keys(&self, keys: &[&'static str], cx: &mut AsyncApp) -> Done<()> {
        cx.update(|cx| keys.iter().try_for_each(|pressed| key(self.view, pressed, cx)))
    }

    async fn undo(&self, step: &str, cx: &mut AsyncApp) -> Done<()> {
        self.keys(&[if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" }], cx)?;
        self.report(step, cx).await
    }

    fn focus(&self, shot: Shot, cx: &mut AsyncApp) -> Done<()> {
        cx.update(|cx| {
            let first = first_row(self.view, shot, false, cx)?;
            down(self.view, first, cx)?;
            up(self.view, first, cx)
        })
    }

    fn select_b(&self, shot: Shot, cx: &mut AsyncApp) -> Done<()> {
        self.focus(shot, cx)?;
        self.keys(&["home"], cx)?;
        let order = cx.update(|cx| self.island.read(cx).bar_layout().items);
        for _ in order.iter().take_while(|i| i.id != "demo/more-4#B") {
            self.keys(&["down"], cx)?;
        }
        Ok(())
    }
}

fn first_row(view: View, shot: Shot, right: bool, cx: &mut App) -> Done<Point<Pixels>> {
    let area = cx.update_window(view.into(), |_, window, _| window.viewport_size())?;
    let left = if shot.side == "left-open" { 280.0 } else { 34.0 };
    let end = f32::from(area.width) - if shot.side == "right-open" { 280.0 } else { 34.0 };
    let sheet = f32::from(area.height) - 52.0;
    let tall = (sheet * 0.62).min(sheet - 298.0).clamp(128.0, 392.0);
    let y = if sheet < 450.0 { 64.0 } else { 76.0 } + tall + 117.0;
    Ok(point(px(if right { end - 110.0 } else { left + 66.0 }), px(y)))
}

async fn sequence(shot: Shot, seed: Preferences, cx: &mut AsyncApp) -> Done<()> {
    let folder = PathBuf::from(std::env::args_os().nth(2).ok_or("缺少拍图目录 / missing folder")?);
    let temp = cx.background_spawn(async move {
        let temp = tempfile::tempdir_in(folder).map_err(|e| e.to_string())?;
        let kept = Preferences::open(temp.path().join("order.json")).0;
        for key in ["island", "fresh-sequence", "settings-ground", "settings-sidebar"] {
            kept.set(key, &seed.get::<serde_json::Value>(key)?)?;
        }
        Ok::<_, String>(temp)
    }).await?;
    let path = temp.path().join("order.json");
    let session = Session::open(path.clone(), shot, cx).await?;
    session.report("起手", cx).await?;
    match shot.page {
        "home-quiet" => {
            session.focus(shot, cx)?;
            session.keys(&["shift-tab", "tab", "shift-tab", "shift-f10"], cx)?;
            cx.update(|cx| {
                let first = first_row(session.view, shot, false, cx)?;
                let last = first_row(session.view, shot, true, cx)?;
                let middle = (first.x + last.x) / 2.0 + px(22.0);
                for x in [middle - px(18.0), middle + px(22.0)] {
                    let position = point(x, px(94.0));
                    pointer(session.view, PlatformInput::MouseDown(MouseDownEvent {
                        button: MouseButton::Right, position, click_count: 1,
                        modifiers: Default::default(), first_mouse: false,
                    }), cx)?;
                    pointer(session.view, PlatformInput::MouseUp(MouseUpEvent {
                        button: MouseButton::Right, position, click_count: 1, modifiers: Default::default(),
                    }), cx)?;
                }
                Done::Ok(())
            })?;
            session.record(shot, "quiet", cx).await?;
            println!("真岛展开 / real island open = {}", cx.update(|cx| session.island.read(cx).is_open()));
            session.close(cx)?;
        }
        "home-ab" | "home-cab" | "home-ab-more" | "home-cab-more" => {
            let hide = |cx: &mut AsyncApp| {
                session.select_b(shot, cx)?;
                session.keys(&["shift-f10", "end", "up"], cx)?;
                if shot.page.ends_with("more") {
                    session.keys(&["up"], cx)?;
                }
                session.keys(&["enter"], cx)
            };
            let show = |session: &Session, cx: &mut AsyncApp| {
                session.keys(&["shift-f10", "end", "up", "up", "up", "enter"], cx)
            };
            hide(cx)?;
            session.record(shot, "away", cx).await?;
            let hidden = temp.path().join("hidden.json");
            let (from, to) = (path.clone(), hidden.clone());
            cx.background_spawn(async move { std::fs::copy(from, to) }).await?;
            session.undo("撤销收起", cx).await?;
            hide(cx)?;
            session.report("再次收起", cx).await?;
            show(&session, cx)?;
            session.report("同窗显示", cx).await?;
            session.close(cx)?;
            let restored = Session::open(path.clone(), shot, cx).await?;
            restored.report("显示后重开", cx).await?;
            restored.close(cx)?;
            let reopened = Session::open(hidden.clone(), shot, cx).await?;
            reopened.report("收起时重开", cx).await?;
            reopened.select_b(shot, cx)?;
            show(&reopened, cx)?;
            reopened.report("重开后显示", cx).await?;
            let end = Session::open(hidden, shot, cx).await?;
            end.record(shot, "reopen", cx).await?;
            end.close(cx)?;
            reopened.undo("撤销显示", cx).await?;
            reopened.close(cx)?;
        }
        _ => {
            move_item(&session, shot, cx).await?;
            session.report("确认后", cx).await?;
            let reopened = Session::open(path, shot, cx).await?;
            reopened.record(shot, "reopen", cx).await?;
            reopened.close(cx)?;
            if !matches!(shot.page, "home-exit" | "home-latest") {
                session.undo("撤销", cx).await?;
            }
            session.close(cx)?;
        }
    }
    cx.background_spawn(async move { temp.close() }).await?;
    Ok(())
}

async fn move_item(session: &Session, shot: Shot, cx: &mut AsyncApp) -> Done<()> {
    let view = session.view;
    match shot.page {
        "home-bac" | "home-ranks" => {
            session.focus(shot, cx)?;
            session.keys(&["home", "down", "alt-up"], cx)
        }
        "home-xba" => {
            session.select_b(shot, cx)?;
            session.keys(&["shift-f10", "end", "up", "up", "up", "up", "up", "enter"], cx)
        }
        _ => {
            let first = cx.update(|cx| first_row(view, shot, shot.page != "home-front", cx))?;
            let cross = shot.page == "home-adbx";
            let start = if cross { first } else { first + point(px(0.0), px(80.0)) };
            let end = if cross {
                cx.update(|cx| first_row(view, shot, false, cx))? + point(px(0.0), px(15.0))
            } else {
                first - point(px(0.0), px(10.0))
            };
            cx.update(|cx| {
                down(view, start, cx)?;
                for position in [start + point(px(10.0), px(0.0)), first + point(px(0.0), px(28.0)), end] {
                    pointer(view, PlatformInput::MouseMove(MouseMoveEvent {
                        position, pressed_button: Some(MouseButton::Left), ..Default::default()
                    }), cx)?;
                }
                Done::Ok(())
            })?;
            match shot.page {
                "home-exit" => {
                    let mut trail = items::trail(shot.page, shot.lang);
                    trail.remove(1);
                    cx.update(|cx| session.island.update(cx, |island, cx| island.set_trail(trail, cx)));
                    session.record(shot, "exit", cx).await?;
                }
                "home-latest" | "home-resize" => {
                    let kept = session.kept.clone();
                    cx.background_spawn(async move {
                        kept.edit(|parts| {
                            if shot.page == "home-resize" {
                                parts["island"]["bar_fixed_width"] = 630.into();
                            } else {
                                parts["island"]["bar_items"] = serde_json::json!([
                                    Placement::new("demo/more-4#B", Zone::Left)
                                ]);
                            }
                            Ok(())
                        })
                    }).await?;
                    frames(view, 8, cx).await?;
                    if shot.page == "home-latest" {
                        session.keys(&["escape"], cx)?;
                    }
                }
                _ => {}
            }
            cx.update(|cx| up(view, end, cx))
        }
    }
}
