use fuyu_plugin::view::empty;
use fuyu_plugin::{Cx, Env, Node, Plugin, Surface, Texts};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Countdown {}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Noop,
}

impl Plugin for Countdown {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        empty(env.t("page.empty")).into()
    }

    fn act(&mut self, _act: Act, _cx: &mut Cx<Act>) {}
}

fuyu_plugin::export!(Countdown);
