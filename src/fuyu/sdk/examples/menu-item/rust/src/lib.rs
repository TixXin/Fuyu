use fuyu_plugin::{Cx, Env, Node, Plugin, Surface, Texts, view::text};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Counter {
    total: u32,
}

impl Plugin for Counter {
    type Act = ();

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn command(&mut self, command: &str, _: &mut Cx<()>) {
        if command == "open" {
            self.total = self.total.saturating_add(1);
        }
    }

    fn view(&self, _: &Surface, env: &Env) -> Node {
        text(env.tf("total", &[("count", &self.total)])).into()
    }

    fn act(&mut self, (): (), _: &mut Cx<()>) {}
}

fuyu_plugin::export!(Counter);
