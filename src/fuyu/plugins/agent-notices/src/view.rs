use fuyu_contracts_agents::{
    Session,
    jump::{Landed, Reach, Why},
};
use fuyu_plugin::api::Point;
use fuyu_plugin::view::{
    Action, Align, Banner, Button, Clock, EmptyKind, IconSource, Level, List, Size, Tone, badge,
    button, column, empty, icon, markdown, row, row_item, text, time_text,
};
use fuyu_plugin::{Env, Node, Surface};

use crate::detect::{AlertKind, WaitingKind, clean_detail, provider_label, session_title};
use crate::settings::{preview_page, sounds_page};
use crate::stack::{NoticeEntry, NoticeStay, RecentNotice};
use crate::{Act, AgentNotices, PREVIEW_PAGE, SOUNDS_PAGE};

const NARROW_WIDTH: u32 = 460;
const BANNER_BODY_CHARS: usize = 600;

pub(crate) fn truncate_chars(input: &str, max_chars: usize) -> String {
    match input.char_indices().nth(max_chars) {
        Some((idx, _)) => format!("{}…", input[..idx].trim_end()),
        None => input.to_owned(),
    }
}

fn truncate_lines(input: &str, max_lines: usize, max_chars: usize) -> String {
    let normalized = input.replace("\r\n", "\n");
    let sliced = if max_lines == 0 {
        normalized.as_str()
    } else {
        match normalized.match_indices('\n').nth(max_lines.saturating_sub(1)) {
            Some((idx, _)) => &normalized[..idx],
            None => normalized.as_str(),
        }
    };
    let clipped_lines = sliced.len() < normalized.trim_end().len();
    let out = truncate_chars(sliced, max_chars);
    if clipped_lines && !out.ends_with('…') {
        format!("{}…", out.trim_end())
    } else {
        out
    }
}

pub fn entry_tone(kind: AlertKind) -> Tone {
    match kind {
        AlertKind::Waiting => Tone::Warn,
        AlertKind::Failed => Tone::Danger,
        AlertKind::Completed => Tone::Good,
        AlertKind::Started => Tone::Accent,
    }
}

pub fn entry_icon(kind: AlertKind, waiting: Option<WaitingKind>) -> &'static str {
    match (kind, waiting) {
        (AlertKind::Waiting, Some(WaitingKind::Question | WaitingKind::YourTurn)) => {
            "message-circle-question"
        }
        (AlertKind::Waiting, _) => "shield-alert",
        (AlertKind::Failed, _) => "circle-alert",
        (AlertKind::Completed, _) => "circle-check",
        (AlertKind::Started, _) => "play",
    }
}

pub fn state_label(kind: AlertKind, waiting: Option<WaitingKind>, env: &Env) -> &str {
    match (kind, waiting) {
        (AlertKind::Waiting, Some(WaitingKind::Question)) => env.t("state.question"),
        (AlertKind::Waiting, Some(WaitingKind::YourTurn)) => env.t("state.yourTurn"),
        (AlertKind::Waiting, _) => env.t("state.approval"),
        (AlertKind::Failed, _) => env.t("state.failed"),
        (AlertKind::Completed, _) => env.t("state.done"),
        (AlertKind::Started, _) => env.t("state.started"),
    }
}

pub(crate) fn decorated_title(session: &Session, env: &Env) -> String {
    let base = session_title(session);
    if session.remote {
        env.tf("banner.remote", &[("title", &base)])
    } else {
        base
    }
}

pub(crate) fn banner_heading(
    entry: &NoticeEntry,
    style: &str,
    total: usize,
    stack_mode: &str,
    env: &Env,
) -> String {
    let agent = provider_label(&entry.session.agent);
    let title = decorated_title(&entry.session, env);
    let mut head = if let Some(waited_ms) = entry.reminded_ms {
        let minutes = waited_ms / 60_000;
        if minutes > 0 {
            env.tf("banner.reminded", &[("agent", &agent), ("minutes", &minutes)])
        } else {
            env.tf("banner.remindedSoon", &[("agent", &agent)])
        }
    } else if style == "compact" {
        let key = match (entry.kind, entry.waiting) {
            (AlertKind::Waiting, Some(WaitingKind::Question)) => "banner.compactQuestion",
            (AlertKind::Waiting, Some(WaitingKind::YourTurn)) => "banner.compactYourTurn",
            (AlertKind::Waiting, _) => "banner.compactApproval",
            (AlertKind::Failed, _) => "banner.compactFailed",
            (AlertKind::Completed, _) => "banner.compactDone",
            (AlertKind::Started, _) => "banner.compactStarted",
        };
        env.tf(key, &[("title", &title)])
    } else {
        let key = match (entry.kind, entry.waiting) {
            (AlertKind::Waiting, Some(WaitingKind::Question)) => "banner.question",
            (AlertKind::Waiting, Some(WaitingKind::YourTurn)) => "banner.yourTurn",
            (AlertKind::Waiting, _) => "banner.approval",
            (AlertKind::Failed, _) => "banner.failed",
            (AlertKind::Completed, _) => "banner.done",
            (AlertKind::Started, _) => "banner.started",
        };
        env.tf(key, &[("agent", &agent)])
    };
    if total > 1 {
        match stack_mode {
            "count" => head.push_str(&env.tf("banner.stackCount", &[("extra", &(total - 1))])),
            "wings" => head = format!("{}{head}", env.tf("banner.stackWings", &[("total", &total)])),
            _ => head.push_str(&env.tf("banner.stackPeek", &[("index", &1), ("total", &total)])),
        }
    }
    truncate_chars(&head, 64)
}

fn line_cap_for(entry: &NoticeEntry, env: &Env) -> usize {
    let is_cmd = entry.kind == AlertKind::Started
        || (entry.kind == AlertKind::Waiting && entry.waiting == Some(WaitingKind::Approval));
    if is_cmd {
        let lines: u32 = env.setting("agentNoticeCommandLines");
        if lines == 0 { 3 } else { lines as usize }
    } else {
        let lines: u32 = env.setting("agentNoticeMessageLines");
        lines as usize
    }
}

pub fn build_banner(stack: &[NoticeEntry], env: &Env, is_test: bool) -> Option<Banner> {
    let top = stack.first()?;
    let style: String = env.setting("agentNoticeStyle");
    let stack_mode: String = env.setting("agentNoticeStack");
    let use_md: bool = env.setting("agentNoticeMarkdown");
    let meta_mode: String = env.setting("agentNoticeMeta");
    let click_mode: String = env.setting("agentNoticeClick");

    let heading = banner_heading(top, &style, stack.len(), &stack_mode, env);
    let session_name = decorated_title(&top.session, env);
    let cleaned = clean_detail(&top.session.detail, top.waiting);
    let cap = line_cap_for(top, env);
    let detail_text = truncate_lines(&cleaned, cap, BANNER_BODY_CHARS);

    let mut body_parts = Vec::new();
    if style != "compact" || top.reminded_ms.is_some() {
        body_parts.push(truncate_chars(&session_name, 100));
    }
    if meta_mode == "inline" && !top.session.last_prompt.trim().is_empty() {
        let prompt = truncate_chars(top.session.last_prompt.trim(), 80);
        body_parts.push(env.tf("banner.you", &[("prompt", &prompt)]));
    }

    let rich_markdown = use_md
        && !detail_text.is_empty()
        && (matches!(top.kind, AlertKind::Completed | AlertKind::Failed)
            || top.waiting == Some(WaitingKind::YourTurn));

    let content = if rich_markdown {
        let md_lines = u32::try_from(cap).unwrap_or(6);
        Some(Box::new(Node::from(markdown(detail_text.clone()).lines(md_lines))))
    } else {
        if !detail_text.is_empty() {
            body_parts.push(detail_text);
        }
        None
    };

    let body = truncate_chars(&body_parts.join("\n"), 140);
    let tone = entry_tone(top.kind);
    let (level, ttl_ms) = match top.stay {
        NoticeStay::Handled | NoticeStay::Looked => (Level::Urgent, 0),
        NoticeStay::Timed(ms) => {
            let lvl = if top.kind == AlertKind::Waiting {
                Level::Urgent
            } else {
                Level::Active
            };
            (lvl, ms)
        }
    };

    let (buttons, on) = if is_test {
        let close = Act::CloseTest;
        (
            vec![button(env.t("banner.testClose")).primary().on(close.clone())],
            Action::of(&close),
        )
    } else if click_mode == "page" {
        let primary = Act::OpenPage;
        let secondary = Act::OpenNotice(top.key.clone());
        (
            vec![
                button(env.t("banner.openPage")).primary().on(primary.clone()),
                button(env.t("banner.openWindow")).on(secondary),
            ],
            Action::of(&primary),
        )
    } else {
        let primary = Act::OpenNotice(top.key.clone());
        let secondary = Act::OpenPage;
        (
            vec![
                button(env.t("banner.openWindow")).primary().on(primary.clone()),
                button(env.t("banner.openPage")).on(secondary),
            ],
            Action::of(&primary),
        )
    };

    Some(Banner::new()
        .with_title(heading)
        .with_body(body)
        .with_icon(Some(IconSource::Name(entry_icon(top.kind, top.waiting).to_owned())))
        .with_tone(tone)
        .with_level(level)
        .with_buttons(buttons)
        .with_content(content)
        .with_on(on)
        .with_ttl_ms(ttl_ms))
}

pub fn jump_message(landed: &Landed, env: &Env) -> Option<(String, Tone)> {
    match landed.reach {
        Reach::Session if landed.why != Some(Why::Refused) && landed.extension.is_empty() => None,
        Reach::Session if !landed.extension.is_empty() => Some((
            env.tf("jump.missingExtension", &[("editor", &landed.extension)]),
            Tone::Warn,
        )),
        Reach::Session => Some((env.t("jump.refused").to_owned(), Tone::Warn)),
        Reach::Window if !landed.extension.is_empty() => Some((
            env.tf("jump.missingExtension", &[("editor", &landed.extension)]),
            Tone::Warn,
        )),
        Reach::Window if !landed.app.is_empty() => Some((
            env.tf("jump.windowOnly", &[("app", &landed.app)]),
            Tone::Info,
        )),
        Reach::Window => Some((env.t("jump.windowGeneric").to_owned(), Tone::Info)),
        _ => {
            let key = match landed.why {
                Some(Why::Ended) => "jump.ended",
                Some(Why::NotRunning) => "jump.notRunning",
                Some(Why::Hidden) => "jump.hidden",
                Some(Why::Refused) => "jump.refused",
                _ => "jump.notFound",
            };
            Some((env.t(key).to_owned(), Tone::Warn))
        }
    }
}

pub(crate) fn body_node(
    detail: &str,
    waiting: Option<WaitingKind>,
    kind: AlertKind,
    env: &Env,
) -> Node {
    let cleaned = clean_detail(detail, waiting);
    if cleaned.is_empty() {
        return text(env.t("page.noDetail")).dim().size(Size::S).into();
    }
    let clipped = truncate_chars(&cleaned, 2_000);
    let max_lines: u32 = env.setting("agentNoticeMessageLines");
    if env.setting::<bool>("agentNoticeMarkdown")
        && (matches!(kind, AlertKind::Completed | AlertKind::Failed)
            || waiting == Some(WaitingKind::YourTurn))
    {
        markdown(clipped).lines(max_lines).into()
    } else {
        let raw_lines = if max_lines == 0 { 12 } else { max_lines };
        let lines = u8::try_from(raw_lines).unwrap_or(12);
        text(clipped).size(Size::S).lines(lines).into()
    }
}

fn active_section(state: &AgentNotices, env: &Env) -> Node {
    let mut head = row([
        Node::from(text(env.t("page.activeTitle")).bold().grow()),
        badge(state.stack.len().to_string()).tone(Tone::Warn).into(),
    ])
    .align(Align::Center)
    .gap(Size::S);
    if state.stack.len() > 1 {
        head = head.push(button(env.t("page.dismissAll")).ghost().on(Act::DismissAll));
    }
    let mut items = vec![Node::from(head)];
    for entry in state.stack.iter().take(6) {
        let tone = entry_tone(entry.kind);
        let agent = provider_label(&entry.session.agent);
        let title = decorated_title(&entry.session, env);
        let header = row([
            Node::from(icon(entry_icon(entry.kind, entry.waiting)).tone(tone)),
            badge(state_label(entry.kind, entry.waiting, env)).tone(tone).into(),
            text(format!("{agent} · {title}")).bold().lines(1).grow().into(),
        ])
        .align(Align::Center)
        .gap(Size::S);
        let mut card = column([
            Node::from(header),
            body_node(&entry.session.detail, entry.waiting, entry.kind, env),
        ])
        .gap(Size::S)
        .card();
        if env.setting::<String>("agentNoticeMeta") == "inline" {
            if entry.session.turn_ms > 0 {
                card = card.push(
                    time_text(Clock::Elapsed(entry.session.turn_ms))
                        .tone(Tone::Dim)
                        .size(Size::Xs),
                );
            }
            if !entry.session.last_prompt.trim().is_empty() {
                let prompt = truncate_chars(entry.session.last_prompt.trim(), 120);
                card = card.push(
                    text(env.tf("banner.you", &[("prompt", &prompt)]))
                        .dim()
                        .size(Size::Xs)
                        .lines(2),
                );
            }
        }
        let actions = row([
            Node::from(
                button(env.t("banner.openWindow"))
                    .primary()
                    .on(Act::OpenNotice(entry.key.clone())),
            ),
            button(env.t("banner.dismiss"))
                .ghost()
                .on(Act::DismissNotice(entry.key.clone()))
                .into(),
        ])
        .wrap()
        .gap(Size::S);
        items.push(card.push(actions).into());
    }
    column(items).gap(Size::S).into()
}

fn recent_detail_card(item: &RecentNotice, narrow: bool, env: &Env) -> Node {
    let tone = entry_tone(item.kind);
    let agent = provider_label(&item.session.agent);
    let title = decorated_title(&item.session, env);
    let mut parts = Vec::new();
    if narrow {
        parts.push(
            button(env.t("page.back"))
                .icon("arrow-left")
                .ghost()
                .on(Act::BackToList)
                .into(),
        );
    }
    parts.push(
        row([
            Node::from(icon(entry_icon(item.kind, item.waiting)).tone(tone)),
            badge(state_label(item.kind, item.waiting, env)).tone(tone).into(),
            text(agent).dim().size(Size::S).grow().into(),
            time_text(Clock::Ago(item.dismissed_ms))
                .tone(Tone::Dim)
                .size(Size::Xs)
                .into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .into(),
    );
    parts.push(text(title).bold().lines(2).into());
    parts.push(body_node(&item.session.detail, item.waiting, item.kind, env));
    if !item.session.last_prompt.trim().is_empty() {
        let prompt = truncate_chars(item.session.last_prompt.trim(), 120);
        parts.push(
            text(env.tf("page.promptLabel", &[("prompt", &prompt)]))
                .dim()
                .size(Size::Xs)
                .lines(2)
                .into(),
        );
    }
    let actions = row([
        Node::from(
            button(env.t("page.openSession"))
                .primary()
                .on(Act::RecallRecent(item.key.clone())),
        ),
        button(env.t("page.removeOne"))
            .ghost()
            .on(Act::RemoveRecent(item.key.clone()))
            .into(),
    ])
    .wrap()
    .gap(Size::S);
    parts.push(actions.into());
    column(parts).gap(Size::S).card().grow().into()
}

fn recent_list_node(state: &AgentNotices, env: &Env) -> Node {
    let rows = state.recent.iter().map(|item| {
        let tone = entry_tone(item.kind);
        let title = decorated_title(&item.session, env);
        let snippet = clean_detail(&item.session.detail, item.waiting);
        let meta_line = if snippet.is_empty() {
            format!(
                "{} · {}",
                provider_label(&item.session.agent),
                state_label(item.kind, item.waiting, env)
            )
        } else {
            format!(
                "{} · {}",
                provider_label(&item.session.agent),
                truncate_chars(&snippet, 60)
            )
        };
        row_item(item.key.clone(), title)
            .lead(icon(entry_icon(item.kind, item.waiting)).tone(tone))
            .meta(text(meta_line).dim().size(Size::Xs).lines(1))
            .trail(time_text(Clock::Ago(item.dismissed_ms)).tone(Tone::Dim).size(Size::Xs))
            .button(
                Button::icon_only("corner-up-left", env.t("page.recall"))
                    .on(Act::RecallRecent(item.key.clone())),
            )
            .button(
                Button::icon_only("x", env.t("page.removeOne"))
                    .on(Act::RemoveRecent(item.key.clone())),
            )
            .on(Act::SelectRecent(item.key.clone()))
    });
    List::of("recent-list", rows)
        .name(env.t("page.recentTitle"))
        .into()
}

pub fn recent_page(state: &AgentNotices, env: &Env) -> Node {
    let mut blocks = Vec::new();
    if let Some((msg, tone)) = &state.jump_note {
        blocks.push(text(msg.as_str()).tone(*tone).size(Size::S).lines(2).into());
    }
    if state.stack.is_empty() && state.recent.is_empty() {
        if let Some(why) = &state.agents_error {
            blocks.push(
                empty(env.tf("page.failed", &[("why", why)]))
                    .kind(EmptyKind::Failed)
                    .action(button(env.t("page.retry")).on(Act::Refresh))
                    .into(),
            );
            return column(blocks).gap(Size::S).padded().grow().into();
        }
        if !state.loaded {
            blocks.push(empty(env.t("page.loading")).kind(EmptyKind::Loading).into());
            return column(blocks).gap(Size::S).padded().grow().into();
        }
    }
    if !state.stack.is_empty() {
        blocks.push(active_section(state, env));
    }
    if !env.setting::<bool>("agentNoticeRecentBar") {
        if state.stack.is_empty() {
            blocks.push(
                empty(env.t("recent.disabled"))
                    .icon("bell-off")
                    .hint(env.t("recent.disabledHint"))
                    .into(),
            );
        }
        return column(blocks).gap(Size::M).padded().grow().into();
    }
    if state.recent.is_empty() {
        if state.stack.is_empty() {
            blocks.push(
                empty(env.t("recent.empty"))
                    .icon("bell")
                    .hint(env.t("recent.emptyHint"))
                    .into(),
            );
        }
        return column(blocks).gap(Size::M).padded().grow().into();
    }

    let head = row([
        Node::from(text(env.t("page.recentTitle")).bold().grow()),
        badge(state.recent.len().to_string()).into(),
        button(env.t("page.clearAll")).ghost().on(Act::ClearRecent).into(),
    ])
    .align(Align::Center)
    .gap(Size::S);
    blocks.push(head.into());

    let narrow = env.frame().width > 0 && env.frame().width < NARROW_WIDTH;
    let selected = state
        .viewing
        .as_deref()
        .and_then(|key| state.recent.iter().find(|item| item.key == key));

    if narrow {
        if let Some(item) = selected {
            blocks.push(recent_detail_card(item, true, env));
        } else {
            blocks.push(recent_list_node(state, env));
        }
    } else {
        let chosen = selected.or_else(|| state.recent.first());
        let list_pane = column([recent_list_node(state, env)]).grow();
        if let Some(item) = chosen {
            blocks.push(
                row([Node::from(list_pane), recent_detail_card(item, false, env)])
                    .gap(Size::M)
                    .grow()
                    .into(),
            );
        } else {
            blocks.push(list_pane.into());
        }
    }
    column(blocks).gap(Size::S).padded().grow().into()
}

pub fn view_surface(state: &AgentNotices, surface: &Surface, env: &Env) -> Node {
    match (surface.point, surface.id.as_str()) {
        (Point::Settings, PREVIEW_PAGE) => preview_page(state, env),
        (Point::Settings, SOUNDS_PAGE) => sounds_page(state, env),
        _ => recent_page(state, env),
    }
}
