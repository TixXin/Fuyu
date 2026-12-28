use std::time::Duration;

use app_shell_settings::{FreshSettings, Target};
use gpui::{AppContext, AsyncApp, InputEvent, Pixels, Point, ScrollDelta, ScrollEvent, WindowHandle, point, px};


use super::{Done, home};

const STEPS: &str = "FUYU_STEPS";

fn place(words: &str) -> Done<Point<Pixels>> {
    let (x, y) = words.split_once(',').ok_or_else(|| format!("{STEPS}: {words}"))?;
    Ok(point(px(x.parse()?), px(y.parse()?)))
}

pub(super) async fn walk(view: WindowHandle<FreshSettings>, cx: &mut AsyncApp) -> Done<()> {
    let steps = std::env::var(STEPS).unwrap_or_default();
    for step in steps.split_whitespace() {
        let (what, words) = step.split_once(':').ok_or_else(|| format!("{STEPS}: {step}"))?;
        match what {
            "click" => {
                let at = place(words)?;
                cx.update(|cx| home::down(view, at, cx))?;
                cx.update(|cx| home::up(view, at, cx))?;
            }
            "right" => cx.update(|cx| home::second(view, place(words)?, cx))?,
            "down" => cx.update(|cx| home::down(view, place(words)?, cx))?,
            "up" => cx.update(|cx| home::up(view, place(words)?, cx))?,
            "move" => cx.update(|cx| home::moved(view, place(words)?, cx))?,
            "scroll" => {
                let delta = ScrollDelta::Pixels(place(words)?);
                let position = cx.update(|cx| cx.update_window(view.into(), |_, window, _| window.viewport_size().center()))?;
                cx.update(|cx| home::pointer(view, ScrollEvent { position, delta, ..Default::default() }.to_platform_input(), cx))?;
            }
            "key" => cx.update(|cx| home::key(view, words.to_owned().leak(), cx))?,
            "visit" => {
                let mut parts = words.split('|').map(str::to_owned);
                let target = match (parts.next().unwrap_or_default(), parts.next(), parts.next()) {
                    (plugin, None, None) => Target::Plugin(plugin),
                    (page, plugin, key) => Target::Field { page: page.leak(), plugin: plugin.filter(|plugin| !plugin.is_empty()), key: key.unwrap_or_default() },
                };
                cx.update(|cx| view.update(cx, |settings, window, cx| settings.visit(target, window, cx)))?;
            }
            "wait" => {
                let until = std::time::Instant::now() + Duration::from_millis(words.parse()?);
                while std::time::Instant::now() < until {
                    home::frames(view, 1, cx).await?;
                }
            }
            _ => return Err(format!("{STEPS}: {step}").into()),
        }
        home::frames(view, 2, cx).await?;
    }
    Ok(())
}
