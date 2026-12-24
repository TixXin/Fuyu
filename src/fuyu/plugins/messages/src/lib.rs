use fuyu_plugin::view::text;
use fuyu_plugin::{Cx, Env, Node, Plugin, Surface, Texts};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MessagesPlugin {}

#[derive(Serialize, Deserialize)]
pub enum Act {}

impl Plugin for MessagesPlugin {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        text(env.t("page.empty")).into()
    }

    fn act(&mut self, act: Act, _cx: &mut Cx<Act>) {
        match act {}
    }
}

fuyu_plugin::export!(MessagesPlugin);
