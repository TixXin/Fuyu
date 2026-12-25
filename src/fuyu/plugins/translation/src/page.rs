use fuyu_contracts_ai::direction::{AUTO, LANGUAGES, languages_of, swapped};
use fuyu_plugin::view::{Align, Button, Opt, Select, Size, Tone, button, column, row, select, text, textarea};
use fuyu_plugin::{Env, Node};

use crate::draft::SOURCE;
use crate::{Act, Service, Translation, Trouble, surface};

fn languages(env: &Env, auto: &str, chosen: &str, name: &str, act: &Act) -> Select {
    let all = LANGUAGES.into_iter().map(|code| Opt::new(code, env.t(&format!("language.{code}"))));
    let first = Opt::new(AUTO, env.t(auto));
    select(env.t(name), std::iter::once(first).chain(all)).value(chosen).on(act)
}

fn to_settings(env: &Env) -> Button {
    button(env.t("setup.open")).icon("settings").primary().on(Act::Settings)
}

impl Translation {
    fn bar(&self, env: &Env) -> Node {
        let (source, target) = languages_of(&self.direction).unwrap_or((AUTO, AUTO));
        row([
            Node::from(languages(env, "language.auto", source, "page.source", &Act::Source)),
            Button::icon_only("arrow-left-right", env.t("page.swap")).ghost().disabled(swapped(&self.direction).is_none()).on(Act::Swap).into(),
            languages(env, "language.autoTarget", target, "page.target", &Act::Target).into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .into()
    }

    fn tools(&self, env: &Env) -> Node {
        let draft = &self.draft;
        let count = env.tf("page.count", &[("n", &draft.input.trim().chars().count())]);
        row([
            Node::from(text(count).dim().size(Size::S).grow()),
            Button::icon_only("clipboard-paste", env.t("page.paste")).ghost().on(Act::Paste).into(),
            Button::icon_only("eraser", env.t("page.clear")).ghost().disabled(draft.is_empty() && draft.running.is_none()).on(Act::Clear).into(),
            button(env.t("page.translate")).primary().busy(draft.running.is_some()).on(Act::Translate).into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .into()
    }

    fn how_to_set_up(&self, env: &Env) -> Vec<Node> {
        let title = match &self.service {
            Service::NotSetUp(engine) => {
                let name = if env.locale().starts_with("zh") { &engine.name.zh } else { &engine.name.en };
                env.tf("setup.title", &[("name", if name.is_empty() { &engine.id } else { name })])
            }
            _ => env.t("say.notSetUp").to_owned(),
        };
        let kept = if env.system() == "macos" { "setup.mac" } else { "setup.windows" };
        vec![
            text(title).bold().into(),
            text(env.t("setup.where")).into(),
            text(env.t(kept)).dim().size(Size::S).into(),
        ]
    }

    fn result(&self, env: &Env) -> Node {
        let draft = &self.draft;
        let mut parts: Vec<Node> = Vec::new();
        if draft.running.is_some() {
            parts.push(text(env.t("page.loading")).dim().into());
        } else if !draft.output.is_empty() {
            let mut output = text(draft.output.clone());
            output.selectable = true;
            parts.push(output.into());
            let (icon, label) = if draft.copied { ("check", "page.copied") } else { ("copy", "page.copy") };
            parts.push(row([button(env.t(label)).icon(icon).ghost().on(Act::Copy)]).into());
        }
        match &draft.trouble {
            Some(trouble) => {
                if *trouble == Trouble::NotSetUp {
                    parts.extend(self.how_to_set_up(env));
                } else {
                    parts.push(text(trouble.say(env)).tone(Tone::Danger).into());
                }
                let settings = trouble.needs_the_settings().then(|| to_settings(env));
                let retry = trouble.may_pass().then(|| button(env.t("page.retry")).icon("rotate-cw").on(Act::Retry));
                if trouble.may_pass() {
                    parts.push(row(settings.into_iter().chain(retry)).gap(Size::S).into());
                }
            }
            None if parts.is_empty() && self.not_set_up() => {
                parts.extend(self.how_to_set_up(env));
                parts.push(row([to_settings(env)]).into());
            }
            None if parts.is_empty() => parts.push(text(env.t("page.empty")).dim().into()),
            None => {}
        }
        column(parts).title(env.t("page.result")).gap(Size::S).card().into()
    }

    pub(crate) fn header(&self, env: &Env) -> Node {
        let mut trigger = Button::icon_only("languages", env.t("header.open")).on(Act::HeaderOpen);
        if env.is_visible(&surface()) {
            trigger.tone = Tone::Accent;
        }
        trigger.into()
    }

    pub(crate) fn page(&self, env: &Env) -> Node {
        let source = textarea(SOURCE, env.t("page.input"))
            .value(self.draft.input.clone())
            .placeholder(env.t("page.placeholder"))
            .lines(4, 8)
            .autofocus()
            .enter_submits()
            .on(Act::Typed)
            .submit(Act::Submit);
        let mut parts = vec![self.bar(env)];
        if self.direction == AUTO {
            parts.push(text(env.t("page.autoHint")).dim().size(Size::S).into());
        }
        parts.extend([source.into(), self.tools(env), self.result(env)]);
        column(parts).padded().into()
    }
}
