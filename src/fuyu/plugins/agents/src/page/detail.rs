use fuyu_plugin::Env;
use fuyu_plugin::view::{
    Level, Node, Size, Tone, Trail, badge, column, icon, row, text,
};

use fuyu_contracts_agents::Status;
use crate::page::arrange::{Entry, Light, one_line};
use crate::page::view::{doing, short, shown_title};

const TRAIL_TITLE: usize = 28;

pub fn peek_card(entry: &Entry, env: &Env) -> Node {
    let mut lines: Vec<Node> = vec![
        row([
            Node::from(text(shown_title(entry, env)).bold().grow()),
            badge(env.t(entry.light.status_key()))
                .tone(entry.light.tone(entry.session.unseen))
                .into(),
        ])
        .gap(Size::S)
        .into(),
    ];
    if !entry.session.folder.is_empty() {
        lines.push(
            text(env.tf("page.peekFolder", &[("path", &entry.session.folder)]))
                .dim()
                .size(Size::S)
                .lines(1)
                .into(),
        );
    }
    let prompt = one_line(&entry.session.last_prompt, 160);
    if !prompt.is_empty() {
        lines.push(
            text(env.tf("page.peekPrompt", &[("text", &prompt)]))
                .dim()
                .size(Size::S)
                .lines(2)
                .into(),
        );
    }
    let detail = doing(&one_line(&entry.session.detail, 160), &entry.session.last_prompt, env);
    if !detail.is_empty() {
        lines.push(
            text(env.tf("page.peekDetail", &[("text", &detail)]))
                .size(Size::S)
                .lines(2)
                .into(),
        );
    }
    column(lines).gap(Size::Xs).card().into()
}

pub fn trail(entries: &[Entry], env: &Env) -> Option<Trail> {
    let waiting: Vec<&Entry> = entries.iter().filter(|one| matches!(one.light, Light::Waiting | Light::YourTurn)).collect();
    let at_work = entries.iter().filter(|one| one.light == Light::Working).count();
    if !waiting.is_empty() {
        let count = waiting.len();
        let first = short(shown_title(waiting[0], env), TRAIL_TITLE);
        let (words, name) = match (count, at_work) {
            (1, 0) => {
                let name = env.tf("bar.waitingOne", &[("title", &first)]);
                (first, name)
            }
            (_, 0) => {
                let text = env.tf("bar.waiting", &[("n", &count)]);
                (text.clone(), text)
            }
            _ => {
                let text = env.tf("bar.waitingAndWorking", &[("n", &count), ("m", &at_work)]);
                (text.clone(), text)
            }
        };
        let asks_now = waiting.iter().any(|one| one.light == Light::Waiting);
        return Some(Trail::new()
            .with_icon(Some(icon("hand").source))
            .with_text(words)
            .with_name(name)
            .with_tone(Tone::Warn)
            .with_level(if asks_now { Level::Urgent } else { Level::Active }));
    }

    let failed: Vec<&Entry> = entries
        .iter()
        .filter(|one| one.session.unseen && one.session.status == Status::Failed)
        .collect();
    if !failed.is_empty() {
        let count = failed.len();
        let first = short(shown_title(failed[0], env), TRAIL_TITLE);
        let (words, name) = if count == 1 {
            let name = env.tf("bar.failedOne", &[("title", &first)]);
            (first, name)
        } else {
            let text = env.tf("bar.failed", &[("n", &count)]);
            (text.clone(), text)
        };
        return Some(Trail::new()
            .with_icon(Some(icon("circle-x").source))
            .with_text(words)
            .with_name(name)
            .with_tone(Tone::Danger)
            .with_level(Level::Urgent));
    }

    let working: Vec<&Entry> = entries
        .iter()
        .filter(|one| one.light == Light::Working)
        .collect();
    if !working.is_empty() {
        let count = working.len();
        let first = short(shown_title(working[0], env), TRAIL_TITLE);
        let (words, name) = if count == 1 {
            let name = env.tf("bar.workingOne", &[("title", &first)]);
            (first, name)
        } else {
            let text = count.to_string();
            let name = env.tf("bar.working", &[("n", &count)]);
            (text, name)
        };
        return Some(Trail::new()
            .with_icon(Some(icon("bot").source))
            .with_text(words)
            .with_name(name)
            .with_tone(Tone::Accent)
            .with_level(Level::Active));
    }

    let stale = entries
        .iter()
        .filter(|one| one.light == Light::Stale)
        .count();
    if stale > 0 {
        let name = env.tf("bar.stale", &[("n", &stale)]);
        return Some(Trail::new()
            .with_icon(Some(icon("clock").source))
            .with_text(stale.to_string())
            .with_name(name)
            .with_tone(Tone::Warn)
            .with_level(Level::Active));
    }

    None
}
