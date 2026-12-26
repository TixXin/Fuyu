use std::collections::BTreeSet;

use fuyu_plugin::api::{Json, WidgetContext};
use fuyu_plugin::view::{Size, button, column, row, text};
use fuyu_plugin::{Cx, Env, Node, Plugin, Point, Surface, Texts};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Meters {
    #[serde(skip)]
    liters: BTreeSet<String>,
}

#[derive(Serialize, Deserialize)]
enum Act {
    Unit,
    Refresh,
    Add { instance: String, revision: u64 },
}

fn current(env: &Env) -> Option<Box<WidgetContext>> {
    env.frame().widget.filter(|widget| env.widget_instance() == Some(widget.instance.as_str()))
}

fn milliliters(widget: &WidgetContext) -> f64 {
    widget.config.get("ml").and_then(|value| value.as_f64()).unwrap_or_default()
}

impl Plugin for Meters {
    type Act = Act;
    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, _: &Surface, env: &Env) -> Node {
        let Some(widget) = current(env) else { return text(env.t("legacy")).into() };
        let ml = milliliters(&widget);
        let amount = if self.liters.contains(&widget.instance) {
            format!("{:.3} {}", ml / 1000.0, env.t("liters"))
        } else {
            format!("{ml:.0} {}", env.t("milliliters"))
        };
        let reading = text(format!("{amount} · {}", widget.instance)).bold().lines(1);
        if !env.supports_node("button") || !env.supports_node("stack") {
            return reading.into();
        }
        let add = Act::Add { instance: widget.instance, revision: widget.revision };
        let controls = row([
            button(env.t("add")).with_size(Size::S).on(add),
            button(env.t("unit")).with_size(Size::S).on(Act::Unit),
            button(env.t("refresh")).with_size(Size::S).on(Act::Refresh),
        ]).gap(Size::Xs).wrap();
        column([Node::from(reading), controls.into()]).gap(Size::S).into()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let meter = Surface::new(Point::Widget, "meter");
        let Some(widget) = current(cx) else { return cx.redraw(&meter) };
        match act {
            Act::Unit => {
                if !self.liters.remove(&widget.instance) {
                    self.liters.insert(widget.instance);
                }
            }
            Act::Add { instance, revision } if instance == widget.instance && revision == widget.revision => {
                let patch = [("ml".to_owned(), Json::from(milliliters(&widget) + 100.0))].into();
                return cx.only_update_widget(&instance, revision, patch);
            }
            Act::Refresh | Act::Add { .. } => {}
        }
        cx.redraw(&meter);
    }
}

fuyu_plugin::export!(Meters);
