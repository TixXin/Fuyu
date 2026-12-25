use fuyu_plugin::view::{EmptyKind, empty, text};
use fuyu_plugin::{Cx, Env, Node, Plugin, Surface, Texts};
use serde::{Deserialize, Serialize};

pub const PLUGIN_ID: &str = "@fuyu/daily-widgets";
pub const WIDGET_TODAY: &str = "today";
pub const WIDGET_WATER: &str = "water";
pub const WIDGET_HABITS: &str = "habits";
pub const WIDGET_STREAK: &str = "streak";
pub const WIDGET_NOTE: &str = "note";
pub const WIDGET_SUN: &str = "sun";
pub const WIDGET_YEAR: &str = "year-progress";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DailyWidgets {
    pub imported: bool,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Noop,
}

impl Plugin for DailyWidgets {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        match surface.id.as_str() {
            WIDGET_TODAY => text(env.t("widget.today")).into(),
            WIDGET_WATER => text(env.t("widget.water")).into(),
            WIDGET_HABITS => text(env.t("widget.habits")).into(),
            WIDGET_STREAK => text(env.t("widget.streak")).into(),
            WIDGET_NOTE => text(env.t("widget.note")).into(),
            WIDGET_SUN => text(env.t("widget.sun")).into(),
            WIDGET_YEAR => text(env.t("widget.year")).into(),
            _ => empty(env.t("widget.unknown")).kind(EmptyKind::Failed).into(),
        }
    }

    fn act(&mut self, act: Act, _cx: &mut Cx<Act>) {
        match act {
            Act::Noop => {}
        }
    }
}

fuyu_plugin::export!(DailyWidgets);
