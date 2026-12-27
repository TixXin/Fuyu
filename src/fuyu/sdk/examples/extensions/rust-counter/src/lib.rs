use fuyu_plugin::{Cx, Env, Node, Plugin, Surface, Texts, view::text};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Counter {
    count: u32,
}

impl Plugin for Counter {
    type Act = ();

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _: &Surface, env: &Env) -> Node {
        text(env.tf("count", &[("n", &self.count)])).into()
    }

    fn command(&mut self, id: &str, _: &mut Cx<()>) {
        if id == "add" {
            self.count = self.count.saturating_add(1);
        }
    }

    fn act(&mut self, (): (), _: &mut Cx<()>) {}
}

fuyu_plugin::export!(Counter);
