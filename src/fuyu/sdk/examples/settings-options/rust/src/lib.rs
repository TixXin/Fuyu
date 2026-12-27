use std::collections::BTreeSet;

use fuyu_plugin::api::{BoxFuture, Caller, SettingsOptions, SettingsQuery};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, SettingsContext, Surface, Texts, view::text};
use fuyu_system_capture::screen::{Display, Displays, ScreenV1};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const PRIMARY: &str = "primary";

#[derive(Default, Serialize, Deserialize)]
pub struct Demo {
    #[serde(skip)]
    displays: Vec<Display>,
    #[serde(skip)]
    points: bool,
}

fn pick<'a>(displays: &'a [Display], id: &str) -> Option<&'a Display> {
    if id != PRIMARY && let Some(selected) = displays.iter().find(|d| d.id == id) {
        return Some(selected);
    }
    displays.iter().find(|d| d.primary).or_else(|| displays.first())
}

fn layouts(display: &Display) -> &'static [&'static str] {
    let area = display.work_area;
    if area.width >= area.height {
        &["1 × 1", "2 × 1", "3 × 1"]
    } else {
        &["1 × 1", "1 × 2", "1 × 3"]
    }
}

fn label(display: &Display, points: bool) -> String {
    let unit = if points { "pt" } else { "px" };
    format!("{} · {}×{} {unit}", display.id, display.bounds.width, display.bounds.height)
}

fn choices(query: SettingsQuery, displays: &[Display], points: bool) -> Result<SettingsOptions, Failure> {
    let items = match (query.key.as_str(), query.options_from.as_str()) {
        ("screen", "screens") => {
            let mut items = vec![json!({ "value": PRIMARY, "zh": "跟随主屏", "en": "Follow primary" })];
            let mut seen = BTreeSet::from([PRIMARY]);
            for display in displays {
                if !seen.insert(display.id.as_str()) { continue; }
                let title = label(display, points);
                items.push(json!({ "value": display.id, "zh": title, "en": title }));
            }
            items
        }
        ("layout", "layouts") => {
            let id = query.values.get("screen").and_then(Value::as_str)
                .ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "screen"))?;
            pick(displays, id).into_iter().flat_map(layouts).map(|item| json!(item)).collect()
        }
        _ => return Err(Failure::new(Failure::UNSUPPORTED, "settings.options")),
    };
    Ok(SettingsOptions { key: query.key, items })
}

impl Plugin for Demo {
    type Act = Displays;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Displays>) {
        self.points = cx.system() == "macos";
        cx.watch(ScreenV1::displays(), (), |screens| screens);
    }

    fn act(&mut self, screens: Displays, _: &mut Cx<Displays>) {
        self.displays = screens.displays;
    }

    fn settings_options(
        &self, query: SettingsQuery, cx: SettingsContext<'_, Displays>,
    ) -> BoxFuture<'static, Result<SettingsOptions, Failure>> {
        let screen = cx.service::<ScreenV1>();
        let points = self.points;
        Box::pin(async move {
            let current = screen.displays(Caller::default(), ()).await?;
            choices(query, &current.displays, points)
        })
    }

    fn view(&self, _: &Surface, env: &Env) -> Node {
        let setting = |key| env.settings().get(key).and_then(Value::as_str);
        let id = setting("screen").unwrap_or(PRIMARY);
        let Some(display) = pick(&self.displays, id) else {
            return text(env.t("none")).into();
        };
        let saved = setting("layout").unwrap_or("1 × 1");
        let works = layouts(display).contains(&saved);
        let current = if works { saved } else { "1 × 1" };
        let mut lines = vec![label(display, self.points), format!("{} · {current}", env.t("current"))];
        if id != PRIMARY && id != display.id { lines.push(env.t("disconnected").into()); }
        if !works { lines.push(env.t("fallback").into()); }
        text(lines.join("\n")).into()
    }
}

fuyu_plugin::export!(Demo);
