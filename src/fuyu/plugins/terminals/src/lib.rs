pub mod editor;
pub mod host;
pub mod matching;
pub mod memory;
pub mod missing;
pub mod orca;
pub mod panes;
pub mod serve;
pub mod tabs;
pub mod tmux;
mod typing;
pub mod workspace;

use std::sync::Arc;

use fuyu_contracts_agents::jump::TerminalsV1;
use fuyu_plugin::view::Node;
use fuyu_plugin::{Cx, Env, Plugin, Surface, Texts};
use fuyu_system_data::fs::FsV1;
use fuyu_system_desktop::windows::WindowsV1;
use fuyu_system_integration::shell::ShellIntegrationV1;
use fuyu_system_machine::process::ProcessV1;
use fuyu_system_net::net::NetV1;
use serde::{Deserialize, Serialize};

use crate::missing::ReachV1;
use crate::serve::Jumper;
use crate::tmux::Recent;

#[derive(Default, Serialize, Deserialize)]
pub struct Jumps {}

#[derive(Serialize, Deserialize)]
pub enum Act {}

impl Plugin for Jumps {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        fuyu_plugin::view::text(env.t("about")).into()
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        let jumper = Jumper {
            windows: cx.service::<WindowsV1>(),
            process: cx.service::<ProcessV1>(),
            fs: cx.service::<FsV1>(),
            shell: cx.service::<ShellIntegrationV1>(),
            net: cx.service::<NetV1>(),
            reach: cx.service::<ReachV1>(),
            system: cx.system().to_string(),
            recent: Recent::default(),
        };
        cx.provide::<TerminalsV1>(Arc::new(jumper));
    }

    fn act(&mut self, act: Act, _cx: &mut Cx<Act>) {
        match act {}
    }
}

fuyu_plugin::export!(Jumps);
