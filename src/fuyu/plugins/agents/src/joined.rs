use fuyu_contracts_agents::harness::{About, HarnessV1, Hooks, Setup, Wish};
use fuyu_contracts_plugins::commands::Plugin as Installed;
use fuyu_plugin::{
    Cx, Env, Node,
    view::{Button, Size, Tone, badge, button, column, empty, icon, row, text},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Act, Agents, PLUGIN_ID, search::label};

#[derive(Serialize, Deserialize)]
pub enum JoinedAct {
    Show(bool),
    Setup(Setup),
}

pub struct Joined {
    pub plugin: String,
    pub about: About,
}

fn state(hooks: Hooks) -> (&'static str, Tone) {
    match hooks {
        Hooks::Ours | Hooks::Unneeded => ("joined.ours", Tone::Good),
        Hooks::Missing => ("joined.missing", Tone::Dim),
        Hooks::Partial => ("joined.partial", Tone::Warn),
        Hooks::Old => ("joined.old", Tone::Warn),
        Hooks::Broken => ("joined.broken", Tone::Danger),
        Hooks::Refused => ("joined.refused", Tone::Danger),
        _ => ("joined.checking", Tone::Dim),
    }
}

fn buttons(about: &About, env: &Env) -> Vec<Node> {
    let Some(first) = about.agents.first() else { return Vec::new() };
    let wish = |wish: Wish| Act::Joined(JoinedAct::Setup(Setup::new(first.agent.clone(), wish)));
    let does = |key: &str, what: Wish| button(env.t(key)).on(wish(what)).disabled(about.busy);
    let out = || does("joined.uninstall", Wish::Uninstall).ghost().confirm(env.t("joined.uninstallConfirm"));
    let shown: Vec<Button> = match about.hooks {
        _ if about.taken => Vec::new(),
        Hooks::Missing => vec![does("joined.install", Wish::Install).primary()],
        Hooks::Ours => vec![out()],
        Hooks::Partial => vec![does("joined.repair", Wish::Install).primary(), out()],
        Hooks::Old => vec![does("joined.takeOver", Wish::Install).primary().confirm(env.t("joined.takeOverConfirm"))],
        Hooks::Broken | Hooks::Refused => vec![does("joined.again", Wish::Check)],
        _ => Vec::new(),
    };
    shown.into_iter().map(Node::from).collect()
}

fn line(name: &str, about: &About, env: &Env) -> Node {
    let (words, tone) = if about.taken { ("joined.taken", Tone::Warn) } else { state(about.hooks) };
    let mut head: Vec<Node> = vec![
        icon("bot").tone(Tone::Dim).into(),
        text(name).bold().grow().into(),
        badge(env.t(words)).tone(tone).into(),
    ];
    head.extend(buttons(about, env));
    let mut lines: Vec<Node> = vec![row(head).gap(Size::S).wrap().into()];
    if !about.trouble.is_empty() {
        lines.push(text(about.trouble.as_str()).tone(Tone::Warn).size(Size::S).into());
    }
    if !about.note.is_empty() {
        lines.push(text(about.note.as_str()).dim().size(Size::S).into());
    }
    column(lines).gap(Size::Xs).card().into()
}

impl Agents {
    pub(crate) fn agent_name(&self, agent: &str) -> String {
        let its = self.joined.iter().flat_map(|one| &one.about.agents).find(|one| one.agent == agent);
        match its.filter(|one| !one.name.trim().is_empty()) {
            Some(one) => one.name.clone(),
            None => label(agent).to_owned(),
        }
    }

    pub(crate) fn described(&mut self, plugin: String, about: About, cx: &mut Cx<Act>) {
        match self.joined.iter_mut().find(|one| one.plugin == plugin) {
            Some(one) => one.about = about,
            None => {
                let at = self.joined.partition_point(|one| one.plugin < plugin);
                self.joined.insert(at, Joined { plugin, about });
            }
        }
        self.refresh(cx);
    }

    pub(crate) fn installed(&mut self, plugins: &[Installed]) {
        self.parts = plugins.iter().filter(|plugin| plugin.on && plugin.part_of == PLUGIN_ID).cloned().collect();
        self.joined.retain(|one| plugins.iter().any(|plugin| plugin.on && plugin.id == one.plugin));
    }

    pub(crate) fn agent_options<'a>(&'a self, hidden: impl Iterator<Item = &'a str>) -> Vec<Value> {
        let joined = self.joined.iter().flat_map(|one| &one.about.agents).map(|one| one.agent.as_str());
        let known = self.sent.iter().flatten().map(|session| session.agent.as_str());
        let mut agents: Vec<&str> = Vec::new();
        for agent in joined.chain(known).chain(hidden) {
            if !agent.is_empty() && !agents.contains(&agent) {
                agents.push(agent);
            }
        }
        let option = |agent: &str| {
            let name = self.agent_name(agent);
            json!({ "value": agent, "zh": name, "en": name })
        };
        agents.into_iter().map(option).collect()
    }

    pub(crate) fn none_connected(&self) -> bool {
        !self.joined.is_empty() && self.joined.iter().all(|one| !matches!(one.about.hooks, Hooks::Ours | Hooks::Unneeded))
    }

    pub(crate) fn joined_act(&mut self, act: JoinedAct, cx: &mut Cx<Act>) {
        match act {
            JoinedAct::Show(on) => {
                self.screen_joined(on);
                if on {
                    self.check_joined(cx);
                }
            }
            JoinedAct::Setup(setup) => cx.publish(HarnessV1::setup(), &setup),
        }
    }

    pub(crate) fn check_joined(&self, cx: &mut Cx<Act>) {
        cx.publish(HarnessV1::setup(), &Setup::new(String::new(), Wish::Check));
    }

    pub(crate) fn joined_nodes(&self, env: &Env) -> Vec<Node> {
        let title = |one: &Joined| {
            let part = self.parts.iter().find(|part| part.id == one.plugin);
            part.map_or_else(|| self.agent_name(one.about.agents.first().map_or("", |one| &one.agent)), |part| part.title.clone())
        };
        let mut nodes: Vec<Node> = self.joined.iter().map(|one| line(&title(one), &one.about, env)).collect();
        let absent: Vec<&str> = self
            .parts
            .iter()
            .filter(|part| part.absent)
            .map(|part| part.title.as_str())
            .collect();
        if nodes.is_empty() {
            nodes.push(empty(env.t("joined.none")).icon("bot").hint(env.t("joined.noneHint")).into());
        }
        if !absent.is_empty() {
            let absent = absent.join(env.t("joined.comma"));
            nodes.push(text(env.tf("joined.absent", &[("names", &absent)])).dim().size(Size::S).into());
        }
        nodes.push(text(env.t("joined.more")).dim().size(Size::S).into());
        nodes
    }

    pub(crate) fn joined_page(&self, env: &Env) -> Node {
        let back = button(env.t("detail.back")).icon("arrow-left").ghost().on(Act::Joined(JoinedAct::Show(false)));
        let mut nodes: Vec<Node> = vec![row([back]).into()];
        nodes.extend(self.joined_nodes(env));
        column(nodes).gap(Size::S).padded().into()
    }

    pub(crate) fn joined_settings(&self, env: &Env) -> Node {
        column(self.joined_nodes(env)).gap(Size::S).into()
    }
}
