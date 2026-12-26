use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::{
    Env, Node,
    view::{
        Banner, Button, Clock, Level, List, Size, Stack, Tone, Trail, badge, button, column, empty, icon, input, row,
        row_item, text, time_text, toast, toggle,
    },
};

use crate::{
    card::{Card, Kind, Question, Verdict},
    desk::{Act, Desk},
    detail::detail,
    files::Found,
    harness::Harness,
    hook::{cut, first_line, folder_name},
    sessions::ordered,
};

const DELAY_MS: u32 = 500;
const CARDS: usize = 3;
const SUMMARY: usize = 80;
pub const STALE_MS: u64 = 30 * 60_000;
const ALLOW_KEYS: &str = "Ctrl+Alt+Y";
const DENY_KEYS: &str = "Ctrl+Alt+N";
const BACK_KEYS: &str = "Ctrl+Alt+E";

fn careful(button: Button) -> Button {
    button.with_delay_ms(DELAY_MS)
}

fn read_first(button: Button, allows: bool) -> Button {
    if allows { button.after_reading() } else { button }
}

fn decide(env: &Env, key: &str, card: &Card, verdict: Verdict) -> Button {
    let act = Act::Decide { id: card.asked.id.clone(), verdict };
    let pressed = button(env.t(key)).on(act).seals(card.seal(verdict)).disabled(card.sending);
    read_first(pressed, !matches!(verdict, Verdict::Deny | Verdict::HandBack))
}

pub fn working<H: Harness>(desk: &Desk<H>, now: u64) -> usize {
    desk
        .sessions
        .iter()
        .filter(|one| {
            !(one.turn_ms == 0 && !one.parent_id.is_empty())
                && !one.ended
                && one.status == Status::Working
                && now.saturating_sub(one.updated_ms) < STALE_MS
        })
        .count()
}

fn waiting<H: Harness>(desk: &Desk<H>, now: u64) -> bool {
    let recent = |one: &Session| now.saturating_sub(one.updated_ms) < STALE_MS;
    !H::APPROVES && desk.sessions.iter().any(|one| !one.ended && !one.stale && one.status == Status::Waiting && recent(one))
}

pub fn trail<H: Harness>(desk: &Desk<H>, env: &Env) -> Option<Trail> {
    let working = working(desk, env.now_ms());
    let (text, tone, level) = if let Some(card) = desk.cards.first() {
        let words = if matches!(card.kind, Kind::Question(_)) { "trail.waiting" } else { "trail.confirm" };
        (env.tf(words, &[("name", &card.name)]), Tone::Warn, Level::Urgent)
    } else if waiting(desk, env.now_ms()) {
        (env.t("trail.waiting").to_owned(), Tone::Warn, Level::Urgent)
    } else if working > 0 {
        (env.tf("trail.working", &[("count", &working)]), Tone::Accent, Level::Active)
    } else {
        return None;
    };
    Some(Trail::new().with_icon(icon("terminal").source.into()).with_name(text.clone()).with_text(text).with_tone(tone).with_level(level))
}

pub fn banner<H: Harness>(desk: &Desk<H>, env: &Env) -> Option<(String, Banner)> {
    let card = desk.cards.first()?;
    let folder = folder_name(&card.body.cwd);
    let (title, mut summary) = match &card.kind {
        Kind::Tool => {
            let title = env.tf("banner.tool", &[("tool", &card.body.tool_name), ("folder", &folder), ("name", &card.name)]);
            (title, first_line(&card.text(), SUMMARY))
        }
        Kind::Plan => {
            let plan = card.text();
            let heading = plan.trim_start_matches(|one: char| one == '#' || one.is_whitespace());
            (env.tf("banner.plan", &[("folder", &folder), ("name", &card.name)]), first_line(heading, SUMMARY))
        }
        Kind::Question(questions) => {
            (env.tf("banner.question", &[("folder", &folder), ("name", &card.name)]), first_line(&questions[0].question, SUMMARY))
        }
    };
    let more = desk.cards.len() - 1;
    if more > 0 {
        summary = format!("{summary} · {}", env.tf("banner.more", &[("count", &more)]));
    }
    let (_, lines, mut buttons) = body(env, card, true);
    buttons.retain(|button| !button.disabled);
    let banner = Banner::new()
        .with_title(title)
        .with_body(summary)
        .with_icon(icon("terminal").source.into())
        .with_tone(Tone::Warn)
        .with_level(Level::Urgent)
        .with_buttons(buttons)
        .with_content(Some(Box::new(column(lines).gap(Size::Xs).into())));
    Some((card.asked.id.clone(), banner))
}

fn question(env: &Env, card: &Card, at: usize, one: &Question) -> Stack {
    let id = &card.asked.id;
    let mut lines: Vec<Node> = Vec::new();
    if !one.header.is_empty() {
        lines.push(badge(one.header.clone()).into());
    }
    lines.push(text(one.question.clone()).bold().into());
    if one.multi {
        lines.push(text(env.t("card.multi")).dim().size(Size::S).into());
    }
    for (option, choice) in one.options.iter().enumerate() {
        let pick = Act::Pick { id: id.clone(), question: at, option };
        let seal = card.seal_of_pick(at, option);
        let answers = !seal.is_empty();
        let mut press = careful(button(choice.label.clone()).on(pick).seals(seal).disabled(card.sending));
        press = read_first(press, answers);
        if one.picked.contains(&option) && one.typed.trim().is_empty() {
            press = press.primary().icon("check");
        }
        lines.push(press.into());
        if !choice.description.is_empty() {
            lines.push(text(choice.description.clone()).dim().size(Size::S).into());
        }
    }
    let other = input(format!("type-{id}-{at}"), env.t("card.other"))
        .placeholder(env.t("card.other"))
        .value(one.typed.clone())
        .on(Act::Type { id: id.clone(), question: at });
    lines.push(other.into());
    column(lines).gap(Size::Xs)
}

fn body(env: &Env, card: &Card, keys: bool) -> (String, Vec<Node>, Vec<Button>) {
    let key = |button: Button, combination: &str| if keys { button.shortcut(combination) } else { button };
    let back = key(decide(env, "card.handBack", card, Verdict::HandBack).ghost(), BACK_KEYS);
    match &card.kind {
        Kind::Tool => {
            let (mut lines, cut) = detail(env, card);
            let deny = decide(env, "card.deny", card, Verdict::Deny).danger();
            let mut buttons = vec![careful(key(deny, DENY_KEYS))];
            if !cut {
                if card.has_rules() {
                    let rules = card.rules().into_iter().map(|(tool, content)| {
                        if content.is_empty() { tool } else { format!("{tool}({content})") }
                    });
                    let rules = rules.collect::<Vec<_>>().join(", ");
                    lines.push(text(env.tf("card.rules", &[("rules", &rules)])).dim().size(Size::S).into());
                    buttons.push(careful(decide(env, "card.always", card, Verdict::Always)));
                }
                let allow = decide(env, "card.allow", card, Verdict::Allow).primary();
                buttons.push(careful(key(allow, ALLOW_KEYS)));
            }
            buttons.push(back);
            (env.tf("card.tool", &[("tool", &card.body.tool_name), ("name", &card.name)]), lines, buttons)
        }
        Kind::Plan => {
            let (mut lines, cut) = detail(env, card);
            let id = card.asked.id.clone();
            let feedback = input(format!("feedback-{id}"), env.t("card.feedback"))
                .placeholder(env.t("card.feedback"))
                .value(card.feedback.clone())
                .on(Act::Feedback { id });
            lines.push(feedback.into());
            let mut buttons = Vec::new();
            if !cut {
                let approve = decide(env, "card.approve", card, Verdict::Allow).primary();
                buttons.push(careful(key(approve, ALLOW_KEYS)));
                buttons.push(careful(decide(env, "card.approveEdits", card, Verdict::AcceptEdits)));
            }
            buttons.push(careful(key(decide(env, "card.revise", card, Verdict::Deny), DENY_KEYS)));
            buttons.push(back);
            (env.t("card.plan").to_owned(), lines, buttons)
        }
        Kind::Question(questions) => {
            let lines = questions.iter().enumerate().map(|(at, one)| question(env, card, at, one).into()).collect();
            let complete = questions.iter().all(|one| one.answer().is_some());
            let send = decide(env, "card.send", card, Verdict::Answers).primary().disabled(card.sending || !complete);
            (env.tf("card.question", &[("name", &card.name)]), lines, vec![careful(send), back])
        }
    }
}

fn go(env: &Env, session: &str) -> Button {
    button(env.t("jump.go")).on(Act::Jump { id: session.to_owned() })
}

fn card_view(env: &Env, card: &Card) -> Node {
    let (title, lines, buttons) = body(env, card, false);
    let head = row([
        Node::from(text(title).bold().grow()),
        text(folder_name(&card.body.cwd)).dim().size(Size::S).into(),
    ])
    .gap(Size::S);
    let mut children: Vec<Node> = vec![head.into()];
    children.extend(lines);
    children.push(row(buttons).gap(Size::S).wrap().into());
    column(children).gap(Size::S).card().into()
}

fn setup_view<H: Harness>(desk: &Desk<H>, env: &Env) -> Node {
    let install = |key: &str| button(env.t(key)).on(Act::Install).disabled(desk.busy);
    let uninstall = button(env.t("hooks.uninstall")).ghost().confirm(env.t("hooks.uninstallConfirm")).on(Act::Uninstall);
    let uninstall = uninstall.disabled(desk.busy);
    let (words, buttons) = match desk.hooks {
        Found::Unknown => (env.t("hooks.checking"), Vec::new()),
        Found::Missing => (env.t("hooks.missing"), vec![install("hooks.install").primary()]),
        Found::Ours => (env.t("hooks.ours"), vec![uninstall]),
        Found::Partial => (env.t("hooks.partial"), vec![install("hooks.repair").primary(), uninstall]),
        Found::Old => (env.t("hooks.old"), vec![install("hooks.takeOver").primary().confirm(env.t("hooks.takeOverConfirm"))]),
        Found::Broken => (env.t("hooks.broken"), vec![button(env.t("hooks.again")).on(Act::Refresh)]),
        Found::Refused => (env.t("hooks.refused"), vec![button(env.t("hooks.again")).on(Act::Refresh)]),
    };
    let mut children: Vec<Node> = vec![text(words).dim().grow().into()];
    children.extend(buttons.into_iter().map(Node::from));
    let mut lines: Vec<Node> = vec![row(children).gap(Size::S).wrap().into()];
    if desk.hooks == Found::Old {
        lines.push(text(env.t("hooks.oldNote")).dim().into());
    }
    if desk.hooks == Found::Ours && !desk.kept.is_empty() {
        lines.push(text(env.t("hooks.keptNote")).dim().into());
    }
    if H::TRUST_NOTE && desk.hooks == Found::Ours && !desk.heard {
        lines.push(text(env.t("hooks.trust")).tone(Tone::Warn).into());
    }
    column(lines).gap(Size::Xs).into()
}

fn session_row(env: &Env, one: &Session, new: bool, name: &str) -> fuyu_plugin::Row {
    let (mark, tone, key) = match one.status {
        Status::Idle => ("circle", Tone::Dim, "status.idle"),
        Status::Working => ("loader", Tone::Accent, "status.working"),
        Status::Waiting => ("hand", Tone::Warn, "status.waiting"),
        Status::Done if one.your_turn => ("corner-down-left", Tone::Warn, "status.yourTurn"),
        Status::Done => ("check", Tone::Good, "status.done"),
        Status::Failed => ("x", Tone::Danger, "status.failed"),
        _ => ("circle", Tone::Dim, "status.idle"),
    };
    let title = if one.title.is_empty() { env.t("sessions.untitled").to_owned() } else { one.title.clone() };
    let status = if one.ended { env.t("status.ended") } else { env.t(key) };
    let mut line = row_item(one.id.clone(), title)
        .lead(icon(mark).tone(tone).name(status))
        .meta(badge(status).tone(tone))
        .meta(text(folder_name(&one.folder)).dim().size(Size::S))
        .trail(time_text(Clock::Ago(one.updated_ms)).size(Size::S).tone(Tone::Dim))
        .button(go(env, &one.id))
        .on(Act::Jump { id: one.id.clone() });
    if !name.is_empty() {
        line = line.meta(badge(name).tone(Tone::Dim));
    }
    if new {
        line = line.meta(badge(env.t("sessions.unseen")).tone(Tone::Accent));
    }
    if !one.detail.is_empty() {
        line = line.extra(text(cut(&one.detail, 100).0).dim().size(Size::S).lines(1));
    }
    line
}

pub fn page<H: Harness>(desk: &Desk<H>, env: &Env) -> Node {
    let mut children: Vec<Node> = Vec::new();
    if desk.taken {
        children.push(text(env.t("hooks.taken")).tone(Tone::Warn).into());
    }
    if !desk.trouble.is_empty() {
        children.push(text(desk.trouble.clone()).tone(Tone::Warn).into());
    }
    children.extend(desk.cards.iter().take(CARDS).map(|card| card_view(env, card)));
    if desk.cards.len() > CARDS {
        let more = desk.cards.len() - CARDS;
        children.push(text(env.tf("banner.more", &[("count", &more)])).dim().into());
    }
    if let Some(on) = desk.approve {
        children.push(toggle(env.t("approve.label"), on).on(Act::Approve).into());
        children.push(text(env.t(if on { "approve.on" } else { "approve.off" })).dim().size(Size::S).into());
    }
    children.push(setup_view(desk, env));
    let rows = ordered(&desk.sessions).into_iter().map(|one| session_row(env, one, desk.unseen.contains(&one.id), H::name(&one.agent)));
    let sessions = List::of("sessions", rows)
        .name(env.t("sessions.title"))
        .empty(empty(env.t("sessions.empty")).hint(env.t("sessions.emptyHint")));
    children.push(sessions.into());
    if desk.sessions.iter().any(|one| one.ended) {
        children.push(button(env.t("sessions.clear")).ghost().on(Act::Clear).into());
    }
    let mut page = column(children).gap(Size::M);
    if let Some(said) = &desk.said {
        let tone = if said.short { Tone::Warn } else { Tone::Accent };
        page = page.push(toast(format!("jump-{}", said.number), said.words.clone()).tone(tone).gone(Act::SaidGone));
    }
    page.padded().into()
}
