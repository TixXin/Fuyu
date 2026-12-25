use fuyu_plugin::view::{Node, empty};
use fuyu_plugin::{Cx, Env, Plugin, Surface, Texts};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldClock {
    pub imported: bool,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Noop,
}

impl Plugin for WorldClock {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        empty(env.t("page.empty")).icon("globe").into()
    }

    fn act(&mut self, act: Act, _cx: &mut Cx<Act>) {
        match act {
            Act::Noop => {}
        }
    }
}

fuyu_plugin::export!(WorldClock);
