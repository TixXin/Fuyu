use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::{
    Env, Node,
    view::{
        Banner, Button, Clock, Level, List, Size, Stack, Tone, Trail, badge, button, column, empty, icon, input, row,
        row_item, text, time_text,
    },
};

use crate::{
    Act, Claude,
    card::{Card, Kind, Question, Verdict},
    hook::{card_text, cut, first_line, folder_name},
    sessions::ordered,
    setup::Found,
};

const DELAY_MS: u32 = 500;
const CARDS: usize = 5;
const BANNER_LINES: usize = 2;
const BANNER_CHARS: usize = 120;
const STALE_MS: u64 = 30 * 60_000;

fn careful(button: Button) -> Button {
    Button { delay_ms: DELAY_MS, ..button }
}

fn decide(env: &Env, key: &str, card: &Card, verdict: Verdict) -> Button {
    let act = Act::Decide { id: card.asked.id.clone(), verdict };
    button(env.t(key)).on(act).disabled(card.sending)
}

pub fn working(claude: &Claude, now: u64) -> usize {
    claude
        .sessions
        .iter()
        .filter(|one| !one.ended && one.status == Status::Working && now.saturating_sub(one.updated_ms) < STALE_MS)
        .count()
}

pub fn trail(claude: &Claude, env: &Env) -> Option<Trail> {
    let working = working(claude, env.now_ms());
    let (text, tone, level) = if !claude.cards.is_empty() {
        (env.t("trail.waiting").to_owned(), Tone::Warn, Level::Urgent)
    } else if working > 0 {
        (env.tf("trail.working", &[("count", &working)]), Tone::Accent, Level::Active)
    } else {
        return None;
    };
    Some(Trail { icon: icon("terminal").source.into(), name: text.clone(), text, tone, level, ..Trail::default() })
}

pub fn banner(claude: &Claude, env: &Env) -> Option<Banner> {
    let card = claude.cards.first()?;
    let folder = folder_name(&card.body.cwd);
    let more = claude.cards.len() - 1;
    let text = card.text();
    let fits = text.lines().count() <= BANNER_LINES && text.chars().count() <= BANNER_CHARS;
    let (title, mut body, mut buttons) = match &card.kind {
        Kind::Tool => {
            let title = env.tf("banner.tool", &[("tool", &card.body.tool_name), ("folder", &folder)]);
            let mut buttons = vec![careful(decide(env, "card.deny", card, Verdict::Deny).danger())];
            if fits {
                if card.has_rules() {
                    buttons.push(careful(decide(env, "card.always", card, Verdict::Always)));
                }
                buttons.push(careful(decide(env, "card.allow", card, Verdict::Allow).primary()));
                (title, text, buttons)
            } else {
                buttons.push(decide(env, "card.handBack", card, Verdict::HandBack));
                (title, format!("{}\n{}", first_line(&text, 60), env.t("banner.long")), buttons)
            }
        }
        Kind::Plan => (
            env.tf("banner.plan", &[("folder", &folder)]),
            format!("{}\n{}", first_line(&text, 60), env.t("banner.open")),
            vec![decide(env, "card.handBack", card, Verdict::HandBack)],
        ),
        Kind::Question(questions) => (
            env.tf("banner.question", &[("folder", &folder)]),
            format!("{}\n{}", first_line(&questions[0].question, 80), env.t("banner.open")),
            vec![decide(env, "card.handBack", card, Verdict::HandBack)],
        ),
    };
    if more > 0 {
        body = format!("{body}\n{}", env.tf("banner.more", &[("count", &more)]));
    }
    buttons.retain(|button| !button.disabled);
    Some(Banner {
        title,
        body,
        icon: icon("terminal").source.into(),
        tone: Tone::Warn,
        level: Level::Urgent,
        buttons,
        ..Banner::default()
    })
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
        let mut press = button(choice.label.clone()).on(pick).disabled(card.sending);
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

fn body(env: &Env, card: &Card) -> (String, Vec<Node>, Vec<Button>) {
    let back = decide(env, "card.handBack", card, Verdict::HandBack).ghost();
    let shown = |lines: &mut Vec<Node>| {
        let (content, truncated) = card_text(&card.text());
        lines.push(fuyu_plugin::view::Text { selectable: true, ..text(content) }.into());
        if truncated {
            lines.push(text(env.t("card.truncated")).tone(Tone::Warn).into());
        }
    };
    match &card.kind {
        Kind::Tool => {
            let mut lines = Vec::new();
            shown(&mut lines);
            let mut buttons = vec![careful(decide(env, "card.allow", card, Verdict::Allow).primary())];
            if card.has_rules() {
                let rules = card.rules().into_iter().map(|(tool, content)| {
                    if content.is_empty() { tool } else { format!("{tool}({content})") }
                });
                let rules = rules.collect::<Vec<_>>().join(", ");
                lines.push(text(env.tf("card.rules", &[("rules", &rules)])).dim().size(Size::S).into());
                buttons.push(careful(decide(env, "card.always", card, Verdict::Always)));
            }
            buttons.push(careful(decide(env, "card.deny", card, Verdict::Deny).danger()));
            buttons.push(back);
            (env.tf("card.tool", &[("tool", &card.body.tool_name)]), lines, buttons)
        }
        Kind::Plan => {
            let mut lines = Vec::new();
            shown(&mut lines);
            let id = card.asked.id.clone();
            let feedback = input(format!("feedback-{id}"), env.t("card.feedback"))
                .placeholder(env.t("card.feedback"))
                .value(card.feedback.clone())
                .on(Act::Feedback { id });
            lines.push(feedback.into());
            let buttons = vec![
                careful(decide(env, "card.approve", card, Verdict::Allow).primary()),
                careful(decide(env, "card.approveEdits", card, Verdict::AcceptEdits)),
                careful(decide(env, "card.revise", card, Verdict::Deny)),
                back,
            ];
            (env.t("card.plan").to_owned(), lines, buttons)
        }
        Kind::Question(questions) => {
            let lines = questions.iter().enumerate().map(|(at, one)| question(env, card, at, one).into()).collect();
            let complete = questions.iter().all(|one| one.answer().is_some());
            let send = decide(env, "card.send", card, Verdict::Answers).primary().disabled(card.sending || !complete);
            (env.t("card.question").to_owned(), lines, vec![careful(send), back])
        }
    }
}

fn card_view(env: &Env, card: &Card) -> Node {
    let (title, lines, buttons) = body(env, card);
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

fn setup_view(claude: &Claude, env: &Env) -> Node {
    let install = |key: &str| button(env.t(key)).on(Act::Install).disabled(claude.busy);
    let uninstall = button(env.t("hooks.uninstall")).ghost().confirm(env.t("hooks.uninstallConfirm")).on(Act::Uninstall);
    let uninstall = uninstall.disabled(claude.busy);
    let (words, buttons) = match claude.hooks {
        Found::Unknown => (env.t("hooks.checking"), Vec::new()),
        Found::Missing => (env.t("hooks.missing"), vec![install("hooks.install").primary()]),
        Found::Ours => (env.t("hooks.ours"), vec![uninstall]),
        Found::Partial => (env.t("hooks.partial"), vec![install("hooks.repair").primary(), uninstall]),
        Found::Old => (env.t("hooks.old"), vec![install("hooks.takeOver").primary().confirm(env.t("hooks.takeOverConfirm"))]),
        Found::Broken => (env.t("hooks.broken"), vec![button(env.t("hooks.again")).on(Act::Refresh)]),
    };
    let mut children: Vec<Node> = vec![text(words).dim().grow().into()];
    children.extend(buttons.into_iter().map(Node::from));
    row(children).gap(Size::S).wrap().into()
}

fn session_row(env: &Env, one: &Session) -> fuyu_plugin::Row {
    let (mark, tone, key) = match one.status {
        Status::Idle => ("circle", Tone::Dim, "status.idle"),
        Status::Working => ("loader", Tone::Accent, "status.working"),
        Status::Waiting => ("hand", Tone::Warn, "status.waiting"),
        Status::Done => ("check", Tone::Good, "status.done"),
        Status::Failed => ("x", Tone::Danger, "status.failed"),
    };
    let title = if one.title.is_empty() { env.t("sessions.untitled").to_owned() } else { one.title.clone() };
    let status = if one.ended { env.t("status.ended") } else { env.t(key) };
    let mut line = row_item(one.id.clone(), title)
        .lead(icon(mark).tone(tone).name(status))
        .meta(badge(status).tone(tone))
        .meta(text(folder_name(&one.folder)).dim().size(Size::S))
        .trail(time_text(Clock::Ago(one.updated_ms)).size(Size::S).tone(Tone::Dim));
    if !one.detail.is_empty() {
        line = line.extra(text(cut(&one.detail, 100).0).dim().size(Size::S).lines(1));
    }
    line
}

pub fn page(claude: &Claude, env: &Env) -> Node {
    let mut children: Vec<Node> = Vec::new();
    if !claude.trouble.is_empty() {
        children.push(text(claude.trouble.clone()).tone(Tone::Warn).into());
    }
    children.extend(claude.cards.iter().take(CARDS).map(|card| card_view(env, card)));
    if claude.cards.len() > CARDS {
        let more = claude.cards.len() - CARDS;
        children.push(text(env.tf("banner.more", &[("count", &more)])).dim().into());
    }
    children.push(setup_view(claude, env));
    let rows = ordered(&claude.sessions).into_iter().map(|one| session_row(env, one));
    let sessions = List::of("sessions", rows)
        .name(env.t("sessions.title"))
        .empty(empty(env.t("sessions.empty")).hint(env.t("sessions.emptyHint")));
    children.push(sessions.into());
    if claude.sessions.iter().any(|one| one.ended) {
        children.push(button(env.t("sessions.clear")).ghost().on(Act::Clear).into());
    }
    column(children).gap(Size::M).padded().into()
}
