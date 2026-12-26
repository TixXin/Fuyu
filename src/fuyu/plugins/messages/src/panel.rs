use fuyu_plugin::view::{Badge, BadgeKind, Size, Tone, button, column, row, text, toggle};
use fuyu_plugin::{Env, Node};

use crate::source::{MOST_PICKED, SOURCES, Sees, Spec, can_pick};
use crate::{Act, MessagesPlugin, access, reader};

const MOST_SHOWN: usize = 100;

pub fn panel(plugin: &MessagesPlugin, env: &Env) -> Node {
    let back = button(env.t("action.back"))
        .icon("chevron-left")
        .ghost()
        .on(Act::Panel(false));
    let settings = button(env.t("action.settings")).on(Act::Settings);
    let head = row([
        Node::from(back),
        text(env.t("panel.title")).bold().grow().into(),
        settings.into(),
    ])
    .gap(Size::S);
    let mut blocks: Vec<Node> = vec![head.into()];
    blocks.extend(access::notice(plugin, env));
    let mac = env.system() == "macos";
    let on: Vec<&Spec> = SOURCES.iter().filter(|spec| env.setting(spec.id)).collect();
    if on.is_empty() {
        blocks.push(text(env.t("page.no-sources-hint")).dim().into());
    }
    blocks.extend(on.into_iter().map(|spec| about(plugin, spec, mac, env)));
    blocks.push(programs(plugin, mac, env));
    column(blocks).gap(Size::M).into()
}

fn about(plugin: &MessagesPlugin, spec: &Spec, mac: bool, env: &Env) -> Node {
    let sees = match spec.sees {
        _ if mac => "sees.count",
        Sees::Words => "sees.words",
        Sees::Mentions => "sees.mentions",
        Sees::Hint => "sees.hint",
    };
    let waits = plugin.lacks_access().is_some() && (mac || !spec.rules.is_empty());
    let mut head: Vec<Node> = vec![text(plugin.name(spec.id, env)).bold().grow().into()];
    let state = if waits { "panel.no-access" } else { sees };
    let badge = Badge::of(BadgeKind::Text(env.t(state).to_owned()));
    head.push(
        badge
            .tone(if waits { Tone::Warn } else { Tone::Plain })
            .into(),
    );
    let mut lines = vec![
        Node::from(row(head).wrap().gap(Size::S)),
        text(reader::why(spec.id, env)).dim().into(),
    ];
    if spec.id == "qq" {
        lines.extend(plugin.repair_button(env));
    }
    column(lines).gap(Size::Xs).into()
}

fn programs(plugin: &MessagesPlugin, mac: bool, env: &Env) -> Node {
    let line = |key: &str| Node::from(text(env.t(key)).dim());
    let mut blocks: Vec<Node> = Vec::new();
    if mac {
        blocks.push(line("panel.apps-mac"));
        return column(blocks)
            .title(env.t("panel.apps"))
            .gap(Size::S)
            .into();
    }
    blocks.push(line("panel.apps-hint"));
    let full = plugin.picked.len() >= MOST_PICKED;
    if full {
        blocks.push(
            text(env.tf("panel.full", &[("n", &MOST_PICKED)]))
                .tone(Tone::Warn)
                .into(),
        );
    }
    let picked = plugin.picked.iter().map(|picked| {
        let lately = plugin.senders.iter().any(|sender| picked.is(&sender.id));
        let made = toggle(picked.label(), true).on(Act::Pick(picked.id.clone()));
        Node::from(if lately {
            made
        } else {
            made.hint(env.t("panel.not-lately"))
        })
    });
    blocks.extend(picked);
    let mut others: Vec<_> = plugin
        .senders
        .iter()
        .filter(|sender| can_pick(sender))
        .collect();
    others.retain(|sender| !plugin.picked.iter().any(|picked| picked.is(&sender.id)));
    if others.is_empty() && plugin.picked.is_empty() {
        blocks.push(line("panel.none-yet"));
    }
    let shown = others.into_iter().filter(|_| !full).take(MOST_SHOWN);
    blocks.extend(shown.map(|sender| {
        let name = if sender.name.is_empty() {
            &sender.id
        } else {
            &sender.name
        };
        Node::from(toggle(name.as_str(), false).on(Act::Pick(sender.id.clone())))
    }));
    column(blocks)
        .title(env.t("panel.apps"))
        .gap(Size::S)
        .into()
}
