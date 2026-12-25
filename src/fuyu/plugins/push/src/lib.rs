use fuyu_plugin::view::empty;
use fuyu_plugin::{Cx, Env, Node, Plugin, Surface, Texts};
use serde::{Deserialize, Serialize};

pub const SETTINGS_PAGE: &str = "push";
pub const ONBOARDING_STEP: &str = "setup";
pub const TEST_BANNER: &str = "test";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Push {}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Noop,
}

impl Plugin for Push {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        empty(env.t("page.offTitle")).hint(env.t("page.offHint")).into()
    }

    fn act(&mut self, _act: Act, _cx: &mut Cx<Act>) {}
}

fuyu_plugin::export!(Push);
