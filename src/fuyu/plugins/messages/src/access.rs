use fuyu_plugin::view::{Size, Tone, button, column, icon, row, text};
use fuyu_plugin::{Env, Node};
use fuyu_system_integration::notify::Access;

use crate::{Act, MessagesPlugin};

impl MessagesPlugin {
    pub(crate) fn lacks_access(&self) -> Option<Access> {
        let wants = !self.rules.is_empty() || !self.icons.is_empty();
        self.access
            .filter(|access| wants && *access != Access::Allowed)
    }
}

pub fn notice(plugin: &MessagesPlugin, env: &Env) -> Option<Node> {
    let access = plugin.lacks_access()?;
    let system = if env.system() == "windows" {
        "windows"
    } else {
        "mac"
    };
    let line = |key: &str| env.t(&format!("access.{system}-{key}")).to_owned();
    let settings = button(env.t("access.open-settings")).on(Act::SystemSettings);
    let ask = button(env.t("access.ask"))
        .primary()
        .busy(plugin.asking)
        .on(Act::Ask);
    let (why, buttons) = match access {
        Access::Undecided => ("undecided", vec![ask, settings]),
        Access::Unsupported => ("unsupported", Vec::new()),
        _ => ("denied", vec![settings]),
    };
    let head = row([
        Node::from(icon("shield-alert").tone(Tone::Warn)),
        text(line("title")).bold().grow().into(),
    ])
    .gap(Size::S);
    let mut lines: Vec<Node> = vec![head.into(), text(line(why)).dim().into()];
    if !buttons.is_empty() {
        lines.push(row(buttons).wrap().gap(Size::S).into());
    }
    Some(column(lines).card().gap(Size::S).into())
}
