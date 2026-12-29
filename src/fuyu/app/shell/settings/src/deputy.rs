use app_kit::{
    Lang, Opt, Tone,
    form::{Control, Field, Section},
};
use fuyu_api::Words;
use gpui::SharedString;

use crate::{Phone, Word, phones, row::say};

pub const KEY: &str = "deputy";
pub const OFF: &str = "deputy-off";
pub const HOOKS: &str = "hooks:";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deputy {
    pub chosen: Option<String>,
    pub lapsed: Option<Words>,
    pub able: Vec<(String, Words)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hook {
    pub agent: String,
    pub taker: Option<String>,
    pub able: Vec<(String, Words)>,
}

fn shown(title: &Words, lang: Lang) -> &str {
    match lang {
        Lang::Zh => &title.zh,
        Lang::En => &title.en,
    }
}

fn choices(able: &[(String, Words)], lang: Lang) -> impl Iterator<Item = Opt> {
    let named = able.iter();
    named.map(move |(id, title)| Opt::new(id.clone(), shown(title, lang).to_owned()))
}

fn answering(deputy: &Deputy, lang: Lang) -> Vec<Field> {
    if deputy.able.is_empty() && deputy.chosen.is_none() && deputy.lapsed.is_none() {
        return Vec::new();
    }
    let nobody = Opt::new("", Word::Nobody.shared(lang));
    let options = Control::Select {
        options: std::iter::once(nobody)
            .chain(choices(&deputy.able, lang))
            .collect(),
        value: deputy.chosen.clone().unwrap_or_default().into(),
        search: false,
    };
    let mut fields = vec![
        Field::new(KEY, Word::DeputyAsk.shared(lang), options).help(Word::DeputyHelp.shared(lang)),
    ];
    if deputy.chosen.is_some() {
        let off = Control::Button {
            label: Word::DeputyOff.shared(lang),
            tone: Tone::Warn,
            confirm: None,
        };
        fields.push(Field::new(OFF, Word::DeputyStop.shared(lang), off));
    } else if let Some(title) = &deputy.lapsed {
        let seen = Control::Button {
            label: Word::DeputySeen.shared(lang),
            tone: Tone::Dim,
            confirm: None,
        };
        let said = Word::DeputyLapsed.text(lang).replace("{}", shown(title, lang));
        fields.push(Field::new(OFF, said, seen).help(Word::DeputyLapsedHelp.shared(lang)));
    }
    fields
}

fn agent_name(agent: &str) -> String {
    match agent {
        "claudeCode" | "claude-code" | "claude" => "Claude Code".to_owned(),
        "codex" => "Codex".to_owned(),
        "cursor" => "Cursor".to_owned(),
        "gemini" | "geminiCli" | "gemini-cli" => "Gemini CLI".to_owned(),
        "opencode" | "openCode" => "OpenCode".to_owned(),
        "windsurf" => "Windsurf".to_owned(),
        "copilot" | "githubCopilot" => "GitHub Copilot".to_owned(),
        "aider" => "Aider".to_owned(),
        "cline" => "Cline".to_owned(),
        "roo" | "rooCode" => "Roo Code".to_owned(),
        other => other.to_owned(),
    }
}

fn taking(hook: &Hook, lang: Lang) -> Field {
    let known = hook.taker.as_deref().is_some_and(|taker| hook.able.iter().any(|(id, _)| id == taker));
    let options: Vec<Opt> = if known {
        choices(&hook.able, lang).collect()
    } else {
        std::iter::once(Opt::new("", say(("暂无人接管", "None"), lang)))
            .chain(choices(&hook.able, lang))
            .collect()
    };
    let value = if known { hook.taker.clone().unwrap_or_default() } else { String::new() };
    let name = agent_name(&hook.agent);
    let title = match lang {
        Lang::Zh => format!("{name} 的审批由谁接"),
        Lang::En => format!("Who handles {name} approvals"),
    };
    Field::new(
        format!("{HOOKS}{}", hook.agent),
        title,
        Control::Select {
            options,
            value: value.into(),
            search: false,
        },
    )
}

pub fn section(deputy: &Deputy, paired: &[Phone], hooks: &[Hook], lang: Lang) -> Option<Section> {
    let shared = hooks.iter().filter(|hook| hook.able.len() > 1);
    let mut fields = answering(deputy, lang);
    fields.extend(phones::fields(paired, lang));
    fields.extend(shared.map(|hook| taking(hook, lang)));
    if fields.is_empty() {
        return None;
    }
    Some(Section {
        title: Word::Approvals.shared(lang),
        hint: if paired.is_empty() {
            SharedString::default()
        } else {
            Word::PhonesHint.shared(lang)
        },
        fields,
    })
}
