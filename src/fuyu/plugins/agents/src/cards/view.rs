use fuyu_contracts_agents::approvals::{Kind, Verdict};
use fuyu_libs_agents::text::{first_line, folder_name};
use fuyu_plugin::{
    Env, Node,
    view::{Banner, Button, Level, Size, Stack, Tone, badge, button, column, icon, input, row, text},
};

use super::{Card, CardAct, Deck, detail::detail, needs_press};
use crate::Act;

const DELAY_MS: u32 = 500;
const CARDS: usize = 3;
const SUMMARY: usize = 80;
const ALLOW_KEYS: &str = "Ctrl+Alt+Y";
const DENY_KEYS: &str = "Ctrl+Alt+N";
const BACK_KEYS: &str = "Ctrl+Alt+E";

type Names<'a> = &'a dyn Fn(&str) -> String;

fn careful(button: Button) -> Button {
    button.with_delay_ms(DELAY_MS)
}

fn read_first(button: Button, allows: bool) -> Button {
    if allows { button.after_reading() } else { button }
}

fn decide(env: &Env, key: &str, card: &Card, verdict: Verdict) -> Button {
    let act = Act::Card(CardAct::Decide { id: card.asked.id.clone(), verdict });
    let pressed = button(env.t(key)).on(act).seals(card.seal(verdict)).disabled(card.is_sending(env.now_ms()));
    read_first(pressed, needs_press(verdict))
}

pub fn banner(deck: &Deck, env: &Env, names: Names<'_>) -> Option<(String, Banner)> {
    let card = deck.cards.first()?;
    let (folder, name) = (folder_name(&card.asked.folder), names(&card.asked.agent));
    let (title, mut summary) = match card.asked.kind {
        Kind::Plan => {
            let plan = card.text();
            let heading = plan.trim_start_matches(|one: char| one == '#' || one.is_whitespace());
            (env.tf("banner.plan", &[("folder", &folder), ("name", &name)]), first_line(heading, SUMMARY))
        }
        Kind::Question => {
            let asks = card.asked.questions.first().map_or("", |one| one.question.as_str());
            (env.tf("banner.question", &[("folder", &folder), ("name", &name)]), first_line(asks, SUMMARY))
        }
        _ => {
            let title = env.tf("banner.tool", &[("tool", &card.asked.tool), ("folder", &folder), ("name", &name)]);
            (title, first_line(&card.text(), SUMMARY))
        }
    };
    let more = deck.cards.len() - 1;
    if more > 0 {
        summary = format!("{summary} · {}", env.tf("banner.more", &[("count", &more)]));
    }
    let (_, lines, mut buttons) = body(env, card, &name, true);
    buttons.retain(|button| !button.disabled);
    let banner = Banner::new()
        .with_title(title)
        .with_body(summary)
        .with_icon(icon("bot").source.into())
        .with_tone(Tone::Warn)
        .with_level(Level::Urgent)
        .with_buttons(buttons)
        .with_expires_ms(card.asked.deadline_ms)
        .with_content(Some(Box::new(column(lines).gap(Size::Xs).into())));
    Some((card.asked.id.clone(), banner))
}

fn question(env: &Env, card: &Card, at: usize) -> Stack {
    let (id, one, picked) = (&card.asked.id, &card.asked.questions[at], &card.picked[at]);
    let sending = card.is_sending(env.now_ms());
    let mut lines: Vec<Node> = Vec::new();
    if !one.header.is_empty() {
        lines.push(badge(one.header.clone()).into());
    }
    lines.push(text(one.question.clone()).bold().into());
    if one.multi {
        lines.push(text(env.t("card.multi")).dim().size(Size::S).into());
    }
    let answers = card.answers_at_once(at);
    for (option, choice) in one.options.iter().enumerate() {
        let pick = Act::Card(CardAct::Pick { id: id.clone(), question: at, option });
        let seal = if answers { card.seal(Verdict::Answers) } else { String::new() };
        let mut press = careful(button(choice.label.clone()).on(pick).seals(seal).disabled(sending));
        press = read_first(press, answers);
        if picked.options.contains(&option) && picked.typed.trim().is_empty() {
            press = press.primary().icon("check");
        }
        lines.push(press.into());
        if !choice.description.is_empty() {
            lines.push(text(choice.description.clone()).dim().size(Size::S).into());
        }
    }
    if one.custom {
        let other = input(format!("type-{id}-{at}"), env.t("card.other"))
            .placeholder(env.t("card.other"))
            .value(picked.typed.clone())
            .on(Act::Card(CardAct::Type { id: id.clone(), question: at }));
        lines.push(other.into());
    }
    column(lines).gap(Size::Xs)
}

fn body(env: &Env, card: &Card, name: &str, keys: bool) -> (String, Vec<Node>, Vec<Button>) {
    let key = |button: Button, combination: &str| if keys { button.shortcut(combination) } else { button };
    let back = key(decide(env, "card.handBack", card, Verdict::HandBack).ghost(), BACK_KEYS);
    let (title, mut lines, buttons) = match card.asked.kind {
        Kind::Plan => {
            let (mut lines, cut) = detail(env, card);
            let id = card.asked.id.clone();
            let feedback = input(format!("feedback-{id}"), env.t("card.feedback"))
                .placeholder(env.t("card.feedback"))
                .value(card.feedback.clone())
                .on(Act::Card(CardAct::Feedback { id }));
            lines.push(feedback.into());
            let mut buttons = Vec::new();
            if !cut {
                let approve = decide(env, "card.approve", card, Verdict::Allow).primary();
                buttons.push(careful(key(approve, ALLOW_KEYS)));
                if card.asked.accept_edits {
                    buttons.push(careful(decide(env, "card.approveEdits", card, Verdict::AcceptEdits)));
                }
            }
            buttons.push(careful(key(decide(env, "card.revise", card, Verdict::Deny), DENY_KEYS)));
            buttons.push(back);
            (env.tf("card.plan", &[("name", &name)]), lines, buttons)
        }
        Kind::Question => {
            let count = card.asked.questions.len();
            let lines = (0..count).map(|at| question(env, card, at).into()).collect();
            let complete = count > 0 && (0..count).all(|at| card.answer(at).is_some());
            let sending = card.is_sending(env.now_ms());
            let send = decide(env, "card.send", card, Verdict::Answers).primary().disabled(sending || !complete);
            (env.tf("card.question", &[("name", &name)]), lines, vec![careful(send), back])
        }
        _ => {
            let (mut lines, cut) = detail(env, card);
            let deny = decide(env, "card.deny", card, Verdict::Deny).danger();
            let mut buttons = vec![careful(key(deny, DENY_KEYS))];
            if !cut && card.asked.kind == Kind::Tool {
                if !card.asked.always.is_empty() {
                    let rules = card.asked.always.join(", ");
                    lines.push(text(env.tf("card.rules", &[("rules", &rules)])).dim().size(Size::S).into());
                    buttons.push(careful(decide(env, "card.always", card, Verdict::Always)));
                }
                let allow = decide(env, "card.allow", card, Verdict::Allow).primary();
                buttons.push(careful(key(allow, ALLOW_KEYS)));
            }
            buttons.push(back);
            (env.tf("card.tool", &[("tool", &card.asked.tool), ("name", &name)]), lines, buttons)
        }
    };
    if !card.trouble.is_empty() {
        lines.insert(0, text(card.trouble.clone()).tone(Tone::Warn).into());
    }
    (title, lines, buttons)
}

fn card_view(env: &Env, card: &Card, names: Names<'_>) -> Node {
    let (title, lines, buttons) = body(env, card, &names(&card.asked.agent), false);
    let head = row([
        Node::from(text(title).bold().grow()),
        text(folder_name(&card.asked.folder)).dim().size(Size::S).into(),
    ])
    .gap(Size::S);
    let mut children: Vec<Node> = vec![head.into()];
    children.extend(lines);
    children.push(row(buttons).gap(Size::S).wrap().into());
    column(children).gap(Size::S).card().into()
}

pub fn page(deck: &Deck, env: &Env, names: Names<'_>) -> Vec<Node> {
    let mut nodes: Vec<Node> = deck.cards.iter().take(CARDS).map(|card| card_view(env, card, names)).collect();
    if deck.cards.len() > CARDS {
        let more = deck.cards.len() - CARDS;
        nodes.push(text(env.tf("banner.more", &[("count", &more)])).dim().into());
    }
    nodes
}
