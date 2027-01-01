use std::path::PathBuf;

use app_kit::{Ground, Lang};

use super::{Done, find};
use crate::sixty;

const USAGE: &str = "fresh --shoot <目录 / folder> [sixty|find] [<page> [enter|down] [zh|en] [dark|soft-dark|soft-light|light] [600x420|1120x760|1600x1000] [left-open|right-open|left-closed|right-closed] [big]]";
const PAGES: [&str; 105] = [
    "secrets",
    "developer", "developer-off", "developer-none", "developer-list",
    "carry", "carry-done", "carry-other",
    "drawer",
    "backup", "layout", "layout-empty", "layout-keys", "layout-menu",
    "wings", "desktop", "tray", "network", "providers", "permissions", "trouble",
    "home-pull", "home-pull-undo",
    "look-clear", "look-matte", "look-frosted", "look-liquid", "look-liquid-light", "look-fade",
    "in-material", "in-colors", "in-fade", "in-back", "ways-open", "act-peek", "act-away", "act-edge", "act-close", "gestures", "notice-sources", "plugin-keys", "window-keys",
    "text", "bar", "panel", "motion", "tuck", "yielding", "closing", "market", "market-peek", "market-peek-low",
    "home-rich",
    "home-island-drag", "home-island-drop", "home-island-esc", "home-island-miss",
    "home-island-pick",
    "home-quiet",
    "home-ab", "home-cab", "home-ab-more", "home-cab-more", "home-bac", "home-front",
    "home-adbx", "home-xba", "home-exit", "home-latest", "home-resize", "home-ranks",
    "home-drop", "home-failed", "home-hide", "home-return",
    "home-open", "home-glance", "home-drag", "home-cancel", "home-move", "home-undo", "home-conflict",
    "home-empty", "home-long", "home-missing", "home-hidden", "home-offline", "home-menu",
    "home", "general", "look", "behavior", "notices", "shortcuts", "plugin-list",
    "plugin-drawer", "plugin-filter", "market-drawer", "market-filter",
    "about", "family", "rust", "node", "search", "changed",
];
const SAMPLES: [&str; 18] = [
    "home zh soft-dark 1120x760 left-open",
    "home en light 600x420 right-open",
    "home zh dark 1600x1000 right-closed",
    "general en dark 1120x760 left-open",
    "look zh soft-light 600x420 right-open",
    "behavior en soft-dark 1600x1000 right-open",
    "notices zh light 1120x760 left-open",
    "shortcuts en soft-light 600x420 left-open",
    "plugin-list zh soft-light 1120x760 left-open",
    "plugin-list zh soft-light 1120x760 right-open",
    "plugin-list zh soft-light 1120x760 left-closed",
    "plugin-list zh soft-light 1120x760 right-closed",
    "plugin-list en soft-dark 1120x760 right-open",
    "about zh dark 600x420 left-open",
    "rust zh dark 1120x760 left-open",
    "node en light 1600x1000 right-open",
    "search zh soft-light 1120x760 left-open",
    "changed en dark 1120x760 right-open",
];

#[derive(Clone, Copy)]
pub struct Shot {
    pub sixty: bool,
    pub find: bool,
    pub key: Option<&'static str>,
    pub page: &'static str,
    pub lang: Lang,
    pub ground: Ground,
    pub size: (u16, u16),
    pub side: &'static str,
    pub is_big: bool,
}

impl Shot {
    fn parse<'a>(sixty: bool, find: bool, mut args: impl Iterator<Item = &'a str>) -> Done<Self> {
        let name = args.next().ok_or(USAGE)?;
        let pages = if find { find::PAGES } else if sixty { sixty::PAGES } else { &PAGES };
        let page = pages.iter().copied().find(|id| *id == name).ok_or_else(|| {
            format!("未知页面 / unknown page {name}\n{}\n{USAGE}", pages.join(", "))
        })?;
        let (mut lang, mut ground, mut size, mut side) = (None, None, None, None);
        let mut key = None;
        let mut is_big = false;
        let sides = ["left-open", "right-open", "left-closed", "right-closed"];
        for word in args {
            let color = Ground::find(word);
            let position = sides.into_iter().find(|id| *id == word);
            match word {
                "enter" if find && key.is_none() => key = Some("enter"),
                "down" if find && key.is_none() => key = Some("down"),
                "big" if !is_big => is_big = true,
                "zh" | "en" if lang.is_none() => {
                    lang = Some(if word == "zh" { Lang::Zh } else { Lang::En });
                }
                "600x420" if size.is_none() => size = Some((600, 420)),
                "1120x760" if size.is_none() => size = Some((1120, 760)),
                "1600x1000" if size.is_none() => size = Some((1600, 1000)),
                _ if side.is_none() && position.is_some() => side = position,
                _ if ground.is_none() && color.is_some() => ground = color,
                _ => return Err(format!("无效或重复的参数 / invalid or repeated option {word}\n{USAGE}").into()),
            }
        }
        Ok(Self {
            sixty,
            find,
            key,
            page,
            lang: lang.unwrap_or_default(),
            ground: ground.unwrap_or_default(),
            size: size.unwrap_or((1120, 760)),
            side: side.unwrap_or("left-open"),
            is_big,
        })
    }

    pub fn filename(self, width: u32, height: u32) -> String {
        let lang = if self.lang == Lang::Zh { "zh" } else { "en" };
        let (w, h) = self.size;
        let requested = if (u32::from(w), u32::from(h)) == (width, height) {
            String::new()
        } else {
            format!("from-{w}x{h}-")
        };
        let prefix = if self.find { "find-" } else if self.sixty { "sixty-" } else { "" };
        let key = self.key.map(|key| format!("-{key}")).unwrap_or_default() + if self.is_big { "-big" } else { "" };
        format!("{prefix}{}{key}-{lang}-{}-{requested}{width}x{height}-{}.png", self.page, self.ground.id(), self.side)
    }
}

pub fn plan(words: &[String]) -> Done<(PathBuf, Vec<Shot>)> {
    let [flag, folder, rest @ ..] = words else { return Err(USAGE.into()) };
    if flag != "--shoot" || folder.trim().is_empty() || folder.starts_with('-') {
        return Err(USAGE.into());
    }
    let sixty = rest.first().is_some_and(|word| word == "sixty");
    let find = rest.first().is_some_and(|word| word == "find");
    let rest = &rest[usize::from(sixty || find)..];
    let shots = if rest.is_empty() && !find {
        let samples = if sixty { sixty::SAMPLES } else { &SAMPLES };
        samples.iter().map(|line| Shot::parse(sixty, false, line.split_whitespace())).collect::<Done<_>>()?
    } else {
        vec![Shot::parse(sixty, find, rest.iter().map(String::as_str))?]
    };
    Ok((PathBuf::from(folder), shots))
}
