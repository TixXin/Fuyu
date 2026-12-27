use app_kernel::Preferences;
use app_kit::{Lang, Theme};
use app_shell_core::bar::items::{Placement, Zone};
use app_shell_settings::FreshSettings;
use gpui::{
    App, AppContext, AsyncApp, InputEvent, KeyUpEvent, Keystroke, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, WindowHandle, point, px,
};

use super::{Done, Shot, draw};

type View = WindowHandle<FreshSettings>;

fn pointer(view: View, event: PlatformInput, cx: &mut App) -> Done<()> {
    cx.update_window(view.into(), |_, window, cx| {
        window.dispatch_event(event, cx);
    })?;
    draw(view, cx)
}

fn down(view: View, position: Point<Pixels>, cx: &mut App) -> Done<()> {
    pointer(view, PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx)?;
    pointer(view, PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left, position, click_count: 1, modifiers: Default::default(), first_mouse: false,
    }), cx)
}

fn up(view: View, position: Point<Pixels>, cx: &mut App) -> Done<()> {
    pointer(view, PlatformInput::MouseUp(MouseUpEvent {
        button: MouseButton::Left, position, click_count: 1, modifiers: Default::default(),
    }), cx)
}

fn key(view: View, key: &'static str, cx: &mut App) -> Done<()> {
    let keystroke = Keystroke::parse(key)?;
    cx.update_window(view.into(), |_, window, cx| {
        window.dispatch_keystroke(keystroke.clone(), cx);
        window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
    })?;
    draw(view, cx)
}

async fn frames(view: View, count: usize, cx: &mut AsyncApp) -> Done<()> {
    let frame = cx.update(|cx| Theme::of(cx).motion.frame);
    for _ in 0..count {
        cx.update(|cx| draw(view, cx))?;
        cx.background_executor().timer(frame).await;
    }
    Ok(())
}

fn spot(view: View, what: &str, cx: &App) -> Done<Point<Pixels>> {
    let found = view.read_with(cx, |view, cx| view.stage_point(what, cx))?;
    Ok(found.ok_or_else(|| format!("岛上找不到 / nothing on the island at {what}"))?)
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
    let closing = shot.page == "close";
    let reserve = 298.0;
    let bottom = 52.0 + if narrow { 12.0 } else { 24.0 }
        + (sheet * 0.62).min(sheet - reserve).clamp(128.0, 392.0);
    let left = if shot.side == "left-open" { 280.0 } else { 34.0 };
    let right = f32::from(area.width) - if shot.side == "right-open" { 280.0 } else { 34.0 };
    if shot.page == "home-open" && narrow {
        view.update(cx, |view, window, cx| view.open_stage(window, cx))?;
        return draw(view, cx);
    }
    if shot.page == "home-open" || closing {
        let dock = point(px((left + right) * 0.5 + if closing { -52.0 } else { 52.0 }), px(bottom - 26.0));
        down(view, dock, cx)?;
        return up(view, dock, cx);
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
        "home-open" | "home-drag" | "home-cancel" | "home-drop" | "home-move" | "home-undo"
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
