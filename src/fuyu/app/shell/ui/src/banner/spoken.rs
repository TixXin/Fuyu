use app_kit::Lang;
use gpui::SharedString;

use super::{Answer, Reason, layout::Choice};
use crate::words::named;

pub(super) struct Spoken {
    pub name: SharedString,
    pub description: Option<SharedString>,
    pub group: Option<SharedString>,
}

fn stem(text: &str) -> &str {
    text.trim().trim_end_matches(['?', '？']).trim_end()
}

fn asks_for(prompt: &str, name: &str) -> bool {
    let without_prefix = prompt.strip_prefix("确认").or_else(|| prompt.strip_prefix("Confirm "));
    let phrase = without_prefix.unwrap_or(prompt).trim();
    prompt == name || phrase == name || phrase.strip_suffix('吗') == Some(name)
}

fn numbered(name: &str, at: usize, count: usize, lang: Lang) -> SharedString {
    let (separator, position) = match lang {
        Lang::Zh => ("，", format!("第 {at} 项，共 {count} 项")),
        Lang::En => (", ", format!("{at} of {count}")),
    };
    if name.is_empty() || name.ends_with(['?', '？']) {
        named(&position, name, lang)
    } else {
        format!("{name}{separator}{position}").into()
    }
}

pub(super) fn answer(
    choices: &[Choice],
    buttons: &[Answer],
    index: usize,
    asking: bool,
    reason: Option<Reason>,
    lang: Lang,
) -> Spoken {
    let choice = &choices[index];
    let name = choice.name.trim();
    let question = if asking { buttons[index].confirm.trim() } else { "" };
    let original = stem(name);
    let prompt = stem(question);
    let repeated = choices.iter().enumerate().any(|(other, peer)| {
        if other == index {
            return false;
        }
        let target = stem(&peer.name);
        original == target
            || !prompt.is_empty() && (prompt == target || prompt == stem(&buttons[other].confirm))
    });
    let hint = reason.filter(|why| *why != Reason::Busy).map(|why| why.text(lang));
    let includes_name = !question.is_empty() && asks_for(prompt, original);
    let short_question = !question.is_empty() && !choice.question_above && !includes_name;
    if !repeated && (!asking || short_question) {
        let label = if asking { question } else { name };
        return Spoken {
            name: label.to_owned().into(),
            description: asking.then(|| name.to_owned().into()),
            group: hint.map(|why| named(label, why, lang)),
        };
    }
    let base = if includes_name { question } else { name };
    let mut label = if repeated {
        numbered(base, index + 1, choices.len(), lang)
    } else {
        SharedString::from(base.to_owned())
    };
    if !question.is_empty() && !includes_name {
        label = named(&label, question, lang);
    }
    Spoken {
        name: label,
        description: hint.map(SharedString::from),
        group: None,
    }
}
