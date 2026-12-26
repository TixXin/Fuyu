use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::{
    Env, Node, Row,
    view::{
        Banner, Button, Clock, Level, List, Size, Tone, Trail, badge, button, column, empty, icon, input, list, row,
        row_item, text, time_text, toast,
    },
};

use crate::cards::{ApprovalCard, Verdict, card_detail};
use crate::hooks::Found;
use crate::model::{Config, Mode, RecentCall, VerdictTag};
use crate::sessions::{
    SessionExtra, WORKING_STALE_MS, cut, first_line, folder_name, ordered_sessions, visible_session,
};
use crate::{Act, Antigravity};

const DELAY_MS: u32 = 500;
const SHOWN_CARDS: usize = 3;
const INLINE_ROWS: usize = 20;
const SUMMARY_CHARS: usize = 80;
const ALLOW_KEYS: &str = "Ctrl+Alt+Y";
const DENY_KEYS: &str = "Ctrl+Alt+N";
const BACK_KEYS: &str = "Ctrl+Alt+E";

#[derive(Debug, Clone)]
pub struct Said {
    pub number: u64,
    pub words: String,
    pub short: bool,
}

fn careful(btn: Button) -> Button {
    btn.with_delay_ms(DELAY_MS)
}

fn decide_button(env: &Env, key: &str, card: &ApprovalCard, verdict: Verdict) -> Button {
    let act = Act::Decide {
        id: card.asked.id.clone(),
        verdict,
    };
    let btn = button(env.t(key))
        .on(act)
        .seals(card.seal(verdict))
        .disabled(card.sending);
    if verdict == Verdict::Allow {
        btn.after_reading()
    } else {
        btn
    }
}

fn card_body(env: &Env, card: &ApprovalCard, with_keys: bool) -> (String, Vec<Node>, Vec<Button>) {
    let key = |btn: Button, combo: &str| if with_keys { btn.shortcut(combo) } else { btn };
    let (mut lines, is_cut) = card_detail(env, card);
    let id = card.asked.id.clone();
    let feedback = input(format!("feedback-{id}"), env.t("card.feedback"))
        .placeholder(env.t("card.feedback"))
        .value(card.feedback.clone())
        .on(Act::Feedback { id });
    lines.push(feedback.into());

    let deny = careful(key(decide_button(env, "card.deny", card, Verdict::Deny).danger(), DENY_KEYS));
    let mut buttons = vec![deny];
    if !is_cut {
        let allow = careful(key(
            decide_button(env, "card.allow", card, Verdict::Allow).primary(),
            ALLOW_KEYS,
        ));
        buttons.push(allow);
    }
    let back = key(
        decide_button(env, "card.handBack", card, Verdict::HandBack).ghost(),
        BACK_KEYS,
    );
    buttons.push(back);

    let title = env.tf("card.tool", &[("tool", &card.call.tool_name)]);
    (title, lines, buttons)
}

pub fn working_count(app: &Antigravity, now: u64) -> usize {
    app.sessions
        .iter()
        .filter(|one| {
            !one.ended
                && visible_session(one, &app.extras)
                && one.status == Status::Working
                && now.saturating_sub(one.updated_ms) < WORKING_STALE_MS
        })
        .count()
}

fn has_waiting_session(app: &Antigravity) -> bool {
    app.sessions.iter().any(|one| {
        !one.ended
            && visible_session(one, &app.extras)
            && one.status == Status::Waiting
            && !app.queue.has_session(&one.id)
    })
}

pub fn trail(app: &Antigravity, env: &Env) -> Option<Trail> {
    let working = working_count(app, env.now_ms());
    let (words, tone, level) = if !app.queue.active.is_empty() {
        (env.t("trail.confirm").to_owned(), Tone::Warn, Level::Urgent)
    } else if has_waiting_session(app) {
        (env.t("trail.waiting").to_owned(), Tone::Warn, Level::Urgent)
    } else if working > 0 {
        (
            env.tf("trail.working", &[("count", &working)]),
            Tone::Accent,
            Level::Active,
        )
    } else {
        return None;
    };
    Some(Trail::new()
        .with_icon(icon("terminal").source.into())
        .with_name(words.clone())
        .with_text(words)
        .with_tone(tone)
        .with_level(level))
}

pub fn banner(app: &Antigravity, env: &Env) -> Option<(String, Banner)> {
    let card = app.queue.active.first()?;
    let raw_folder = folder_name(&card.call.cwd);
    let folder = if raw_folder.is_empty() { "Antigravity" } else { raw_folder };
    let title = env.tf("banner.tool", &[("tool", &card.call.tool_name), ("folder", &folder)]);
    let base_summary = first_line(&card.call.command, SUMMARY_CHARS);
    let mut summary = if base_summary.is_empty() {
        card.call.tool_name.clone()
    } else {
        base_summary
    };
    let more = app.queue.total().saturating_sub(1);
    if more > 0 {
        summary = format!("{summary} · {}", env.tf("banner.more", &[("count", &more)]));
    }
    let (_, lines, mut buttons) = card_body(env, card, true);
    buttons.retain(|btn| !btn.disabled);
    let built = Banner::new()
        .with_title(title)
        .with_body(summary)
        .with_icon(icon("terminal").source.into())
        .with_tone(Tone::Warn)
        .with_level(Level::Urgent)
        .with_buttons(buttons)
        .with_content(Some(Box::new(column(lines).gap(Size::Xs).into())));
    Some((card.asked.id.clone(), built))
}

fn card_view(env: &Env, card: &ApprovalCard) -> Node {
    let (title, lines, buttons) = card_body(env, card, false);
    let mut head_items: Vec<Node> = vec![text(title).bold().grow().into()];
    let folder = folder_name(&card.call.cwd);
    if !folder.is_empty() {
        head_items.push(text(folder).dim().size(Size::S).into());
    }
    let head = row(head_items).gap(Size::S).wrap();
    let mut children: Vec<Node> = vec![head.into()];
    children.extend(lines);
    children.push(row(buttons).gap(Size::S).wrap().into());
    column(children).gap(Size::S).card().into()
}

fn mode_badge(env: &Env, mode: Mode) -> Node {
    let (key, tone) = match mode {
        Mode::Turbo => ("mode.turbo", Tone::Dim),
        Mode::Triage => ("mode.triage", Tone::Accent),
        Mode::Strict => ("mode.strict", Tone::Warn),
    };
    badge(env.t(key)).tone(tone).into()
}

fn setup_view(app: &Antigravity, cfg: &Config, env: &Env) -> Node {
    let install_btn = |key: &str| button(env.t(key)).on(Act::Install).disabled(app.busy);
    let uninstall_btn = button(env.t("hooks.uninstall"))
        .ghost()
        .confirm(env.t("hooks.uninstallConfirm"))
        .on(Act::Uninstall)
        .disabled(app.busy);
    let refresh_btn = button(env.t("hooks.again")).on(Act::Refresh).disabled(app.busy);
    let settings_btn = button(env.t("hooks.settings")).ghost().on(Act::OpenSettings);

    let (words, mut buttons) = match app.hooks {
        Found::Unknown => (env.t("hooks.checking"), Vec::new()),
        Found::Absent => (env.t("hooks.absent"), vec![refresh_btn]),
        Found::Disabled => (env.t("hooks.disabled"), vec![refresh_btn]),
        Found::Missing => (env.t("hooks.missing"), vec![install_btn("hooks.install").primary()]),
        Found::Ours => {
            let key = if cfg.mode.stops_commands() {
                "hooks.oursApproval"
            } else {
                "hooks.ours"
            };
            (env.t(key), vec![uninstall_btn])
        }
        Found::Partial => (
            env.t("hooks.partial"),
            vec![install_btn("hooks.repair").primary(), uninstall_btn],
        ),
        Found::Old => (
            env.t("hooks.old"),
            vec![
                install_btn("hooks.takeOver")
                    .primary()
                    .confirm(env.t("hooks.takeOverConfirm")),
            ],
        ),
        Found::Broken => (env.t("hooks.broken"), vec![refresh_btn]),
    };
    buttons.push(settings_btn);

    let status_row = row([Node::from(text(words).dim().grow()), mode_badge(env, cfg.mode)])
        .gap(Size::S)
        .wrap();
    let action_row = row(buttons.into_iter().map(Node::from).collect::<Vec<_>>())
        .gap(Size::S)
        .wrap();
    let mut lines: Vec<Node> = vec![status_row.into(), action_row.into()];

    if app.hooks == Found::Old {
        lines.push(text(env.t("hooks.oldNote")).dim().size(Size::S).into());
    }
    if app.hooks == Found::Ours && !app.kept.is_empty() {
        lines.push(text(env.t("hooks.keptNote")).dim().size(Size::S).into());
    }
    if cfg.mode.stops_commands() && !matches!(app.hooks, Found::Ours | Found::Unknown) {
        lines.push(text(env.t("mode.needHooks")).tone(Tone::Warn).size(Size::S).into());
    }
    if cfg.mode == Mode::Triage {
        let (ai_key, ai_tone) = if !app.ai_info.ready {
            ("mode.aiMissing", Tone::Warn)
        } else if app.ai_info.local {
            ("mode.aiLocal", Tone::Dim)
        } else if !cfg.allow_cloud_ai {
            ("mode.aiCloudOff", Tone::Warn)
        } else {
            ("mode.aiCloudOn", Tone::Dim)
        };
        lines.push(text(env.t(ai_key)).tone(ai_tone).size(Size::S).into());
    }
    if cfg.prefixes_clipped {
        let kept = cfg.allow_prefixes.len();
        lines.push(
            text(env.tf("mode.prefixClipped", &[("kept", &kept)]))
                .tone(Tone::Warn)
                .size(Size::S)
                .into(),
        );
    }

    column(lines).gap(Size::Xs).into()
}

fn verdict_tone(verdict: VerdictTag) -> Tone {
    match verdict {
        VerdictTag::Allow | VerdictTag::Low => Tone::Good,
        VerdictTag::Deny | VerdictTag::Unanswered => Tone::Danger,
        VerdictTag::Ask | VerdictTag::NoAi => Tone::Warn,
        VerdictTag::Skipped => Tone::Dim,
    }
}

fn recent_item(env: &Env, item: &RecentCall) -> Node {
    let tag = badge(env.t(item.verdict.text_key())).tone(verdict_tone(item.verdict));
    let cmd = text(first_line(&item.command, SUMMARY_CHARS)).size(Size::S).grow();
    let when = time_text(Clock::Ago(item.at_ms)).size(Size::S).tone(Tone::Dim);
    row([Node::from(tag), cmd.into(), when.into()])
        .gap(Size::S)
        .wrap()
        .into()
}

fn recent_view(app: &Antigravity, env: &Env) -> Node {
    let mut head: Vec<Node> = vec![text(env.t("recent.title")).bold().grow().into()];
    if !app.recent.is_empty() {
        head.push(
            button(env.t("recent.clear"))
                .ghost()
                .on(Act::ClearRecent)
                .into(),
        );
    }
    let mut lines: Vec<Node> = vec![row(head).gap(Size::S).wrap().into()];
    if app.recent.is_empty() {
        lines.push(text(env.t("recent.empty")).dim().size(Size::S).into());
    } else {
        lines.extend(app.recent.iter().map(|item| recent_item(env, item)));
    }
    column(lines).gap(Size::Xs).card().into()
}

fn session_row(env: &Env, one: &Session, extra: Option<&SessionExtra>, new: bool) -> Row {
    let (mark, tone, key) = match one.status {
        Status::Idle => ("circle", Tone::Dim, "status.idle"),
        Status::Working => ("loader", Tone::Accent, "status.working"),
        Status::Waiting => ("hand", Tone::Warn, "status.waiting"),
        Status::Done => ("check", Tone::Good, "status.done"),
        Status::Failed => ("x", Tone::Danger, "status.failed"),
        _ => ("circle", Tone::Dim, "status.idle"),
    };
    let title = if one.title.is_empty() {
        env.t("sessions.untitled").to_owned()
    } else {
        one.title.clone()
    };
    let status = if one.ended { env.t("status.ended") } else { env.t(key) };
    let mut line = row_item(one.id.clone(), title)
        .lead(icon(mark).tone(tone).name(status))
        .meta(badge(status).tone(tone))
        .trail(time_text(Clock::Ago(one.updated_ms)).size(Size::S).tone(Tone::Dim))
        .button(button(env.t("jump.go")).on(Act::Jump { id: one.id.clone() }))
        .on(Act::Jump { id: one.id.clone() });
    if new {
        line = line.meta(badge(env.t("sessions.unseen")).tone(Tone::Accent));
    }
    if let Some(ext) = extra {
        if let Some(model) = ext.model.as_deref().filter(|s| !s.is_empty()) {
            let label = match ext.effort.as_deref().filter(|s| !s.is_empty()) {
                Some(eff) => format!("{model} · {eff}"),
                None => model.to_owned(),
            };
            line = line.meta(badge(label).tone(Tone::Dim));
        }
        if let Some(pct) = ext.context_percent {
            let pct_tone = if pct >= 85 { Tone::Warn } else { Tone::Dim };
            line = line.meta(badge(env.tf("sessions.context", &[("percent", &pct)])).tone(pct_tone));
        }
    }
    let folder = folder_name(&one.folder);
    if !folder.is_empty() {
        line = line.meta(text(folder).dim().size(Size::S));
    }
    if !one.detail.is_empty() {
        line = line.extra(text(cut(&one.detail, 100).0).dim().size(Size::S).lines(1));
    }
    line
}

pub fn rows(app: &Antigravity, list_id: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
    if list_id != "sessions" {
        return Vec::new();
    }
    let ordered = ordered_sessions(&app.sessions, &app.extras);
    let start = from as usize;
    let count = to.saturating_sub(from) as usize;
    ordered
        .into_iter()
        .skip(start)
        .take(count)
        .map(|one| session_row(env, one, app.extras.get(&one.id), app.unseen.contains(&one.id)))
        .collect()
}

pub fn page(app: &Antigravity, cfg: &Config, env: &Env) -> Node {
    let mut children: Vec<Node> = Vec::new();
    if app.taken {
        children.push(text(env.t("hooks.taken")).tone(Tone::Warn).into());
    }
    if app.settings_lost || cfg.mode_invalid {
        let warn_row = row([
            Node::from(text(env.t("mode.lost")).tone(Tone::Danger).grow()),
            button(env.t("hooks.settings")).on(Act::OpenSettings).into(),
        ])
        .gap(Size::S)
        .wrap();
        children.push(warn_row.into());
    }
    if !app.trouble.is_empty() {
        children.push(text(app.trouble.clone()).tone(Tone::Warn).into());
    }

    let shown = app.queue.active.len().min(SHOWN_CARDS);
    children.extend(app.queue.active.iter().take(SHOWN_CARDS).map(|card| card_view(env, card)));
    let remaining = app.queue.total().saturating_sub(shown);
    if remaining > 0 {
        children.push(
            text(env.tf("banner.more", &[("count", &remaining)]))
                .dim()
                .into(),
        );
    }

    children.push(setup_view(app, cfg, env));

    let ordered = ordered_sessions(&app.sessions, &app.extras);
    let has_ended = ordered.iter().any(|one| one.ended);
    let list_widget = if ordered.len() <= INLINE_ROWS {
        let built: Vec<Row> = ordered
            .into_iter()
            .map(|one| session_row(env, one, app.extras.get(&one.id), app.unseen.contains(&one.id)))
            .collect();
        List::of("sessions", built)
    } else {
        list("sessions", u32::try_from(ordered.len()).unwrap_or(u32::MAX))
    };
    let sessions = list_widget
        .name(env.t("sessions.title"))
        .empty(empty(env.t("sessions.empty")).hint(env.t("sessions.emptyHint")));
    children.push(sessions.into());

    if has_ended {
        children.push(button(env.t("sessions.clear")).ghost().on(Act::ClearEnded).into());
    }

    if cfg.mode.stops_commands() || !app.recent.is_empty() {
        children.push(recent_view(app, env));
    }

    let mut root = column(children).gap(Size::M);
    if let Some(said) = &app.said {
        let tone = if said.short { Tone::Warn } else { Tone::Accent };
        root = root.push(
            toast(format!("jump-{}", said.number), said.words.clone())
                .tone(tone)
                .gone(Act::SaidGone),
        );
    }
    root.padded().into()
}
