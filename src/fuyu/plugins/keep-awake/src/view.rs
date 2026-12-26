use fuyu_contracts_agents::keep_awake::Status;
use fuyu_plugin::view::{Button, Opt, Tone, choice, column, popover, text};
use fuyu_plugin::{Env, Node, Point, Surface};

use crate::model::{Preset, left, picked};
use crate::{Act, KeepAwake};

const PANEL_WIDTH: u32 = 320;

pub fn state(status: Status, env: &Env) -> String {
    let rest = status.until_ms.filter(|_| status.manual).map(|until| left(env, until));
    let key = match (status.agent, status.manual, status.phone) {
        (true, true, _) => "both",
        (true, false, _) => "agent",
        (false, true, true) if rest.is_some() => "phone",
        (false, true, _) => "manual",
        (false, false, true) => "phone",
        (false, false, false) => return env.t("state.off").to_owned(),
    };
    match rest {
        Some(left) => env.tf(&format!("state.{key}_left"), &[("left", &left)]),
        None => env.t(&format!("state.{key}")).to_owned(),
    }
}

pub fn surface(plugin: &KeepAwake, surface: &Surface, env: &Env) -> Node {
    let status = plugin.status(env);
    let line = if plugin.asking() { env.t("state.asking").to_owned() } else { state(status, env) };
    if surface.point != Point::Header {
        let panel = panel(plugin, status, &line, env);
        return panel.push(text(env.t("hint.defaults")).tone(Tone::Dim)).into();
    }
    let mut trigger = Button::icon_only("coffee", env.tf("label.button", &[("state", &line)]));
    if status.active {
        trigger.tone = Tone::Accent;
    }
    popover(env.t("label.name"), trigger, panel(plugin, status, &line, env)).width(PANEL_WIDTH).into()
}

fn panel(plugin: &KeepAwake, status: Status, line: &str, env: &Env) -> fuyu_plugin::view::Stack {
    let tone = if status.active { Tone::Accent } else { Tone::Dim };
    let mut lines: Vec<Node> = vec![text(line).tone(tone).into()];
    if status.display {
        lines.push(text(env.t("state.display")).tone(Tone::Dim).into());
    }
    if let Some(why) = plugin.problem() {
        lines.push(text(env.tf("state.refused", &[("why", &why)])).tone(Tone::Warn).into());
    }
    let presets = Preset::ALL.map(|preset| Opt::new(preset.id(), env.t(&format!("preset.{}", preset.id()))));
    let now = picked(plugin.manual(), env.now_ms());
    lines.push(choice(env.t("label.manual"), presets).pick(now.id()).on(Act::Pick).into());
    lines.push(text(env.t("hint.restore")).tone(Tone::Dim).into());
    column(lines)
}
