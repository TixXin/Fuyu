use fuyu_plugin::{Cx, Env, Node, Plugin, Point, Surface, Texts, view::{button, column, text}};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Counter {
    total: u32,
}

impl Plugin for Counter {
    type Act = ();

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn command(&mut self, command: &str, cx: &mut Cx<()>) {
        if command == "add" {
            self.act((), cx);
        }
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        let total = text(env.tf("total", &[("count", &self.total)]));
        if surface.point != Point::Window || !env.supports_node("stack") || !env.supports_node("button") {
            return total.into();
        }
        column([Node::from(total), button(env.t("add")).primary().on(()).into()]).into()
    }

    fn act(&mut self, (): (), _: &mut Cx<()>) {
        self.total = self.total.saturating_add(1);
    }
}

fuyu_plugin::export!(Counter);
