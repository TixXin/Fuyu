use fuyu_plugin::view::empty;
use fuyu_plugin::{Cx, Env, Node, Plugin, Surface, Texts};
use serde::{Deserialize, Serialize};

pub const PLUGIN_ID: &str = "@fuyu/agent-history";
pub const PAGE: &str = "main";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentHistory {
    pub imported: bool,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Noop,
}

impl Plugin for AgentHistory {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        empty(env.t("page.empty")).into()
    }

    fn act(&mut self, act: Act, _cx: &mut Cx<Act>) {
        match act {
            Act::Noop => {}
        }
    }
}

fuyu_plugin::export!(AgentHistory);
