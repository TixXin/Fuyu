use fuyu_plugin::Env;
use fuyu_plugin::view::{
    Button, Clock, Node, Size, Tone, badge, button, column, row, text, time_text,
};

use crate::page::arrange::{Entry, one_line};
use crate::page::view::{shown_agent, shown_title, status_icon};
use crate::page::PageAct;
use crate::{Act, Agents};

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
    let detail = one_line(&entry.session.detail, 160);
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

pub fn detail_card(agents: &Agents, entry: &Entry, env: &Env) -> Node {
    let title = shown_title(entry, env);
    let mut blocks: Vec<Node> = vec![
        row([
            status_icon(entry, env),
            text(title).bold().size(Size::L).grow().into(),
            badge(env.t(entry.light.status_key()))
                .tone(entry.light.tone(entry.session.unseen))
                .into(),
        ])
        .gap(Size::S)
        .wrap()
        .into(),
    ];

    let mut chips: Vec<Node> = vec![badge(shown_agent(entry, env)).into()];
    if entry.session.remote {
        chips.push(badge(env.t("row.remote")).tone(Tone::Info).into());
    }
    if entry.session.unseen {
        chips.push(badge(env.t("row.unseen")).tone(Tone::Accent).into());
    }
    if entry.session.started_ms > 0 {
        chips.push(text(env.t("detail.started")).dim().size(Size::S).into());
        chips.push(
            time_text(Clock::Ago(entry.session.started_ms))
                .size(Size::S)
                .tone(Tone::Dim)
                .into(),
        );
    }
    if entry.session.updated_ms > 0 {
        chips.push(text(env.t("detail.updated")).dim().size(Size::S).into());
        chips.push(
            time_text(Clock::Ago(entry.session.updated_ms))
                .size(Size::S)
                .tone(Tone::Dim)
                .into(),
        );
    }
    blocks.push(row(chips).gap(Size::Xs).wrap().into());

    if !entry.session.folder.is_empty() {
        blocks.push(
            column([
                Node::from(text(env.t("detail.folder")).dim().size(Size::S)),
                text(entry.session.folder.as_str()).size(Size::S).lines(2).into(),
            ])
            .gap(Size::Xs)
            .into(),
        );
    }

    blocks.push(
        column([
            Node::from(text(env.t("detail.sessionId")).dim().size(Size::S)),
            text(entry.session.id.as_str()).size(Size::S).lines(1).into(),
        ])
        .gap(Size::Xs)
        .into(),
    );

    if let Some((problem, tone)) = agents.row_problem(&entry.key) {
        blocks.push(text(problem).tone(tone).size(Size::S).into());
    }

    let prompt = one_line(&entry.session.last_prompt, 200);
    if !prompt.is_empty() {
        blocks.push(
            column([
                Node::from(text(env.t("detail.latestPrompt")).dim().size(Size::S)),
                text(prompt.as_str()).size(Size::S).lines(3).into(),
            ])
            .gap(Size::Xs)
            .into(),
        );
    }

    let detail = one_line(&entry.session.detail, 200);
    if !detail.is_empty() {
        blocks.push(
            column([
                Node::from(text(env.t("detail.latestActivity")).dim().size(Size::S)),
                text(detail).size(Size::S).lines(3).into(),
            ])
            .gap(Size::Xs)
            .into(),
        );
    } else if prompt.is_empty() {
        blocks.push(text(env.t("detail.noActivity")).dim().size(Size::S).into());
    }

    let mut actions: Vec<Node> = vec![
        button(env.t("menu.focus"))
            .icon("app-window")
            .primary()
            .on(Act::Jump(entry.key.clone()))
            .into(),
        button(env.t("menu.read"))
            .icon("message-square-text")
            .on(Act::Open(entry.key.clone()))
            .into(),
    ];
    if !entry.session.folder.trim().is_empty() {
        if !entry.session.remote {
            actions.push(
                button(env.t("menu.reveal"))
                    .icon("folder-open")
                    .on(Act::Page(PageAct::RevealOne(entry.key.clone())))
                    .into(),
            );
        }
        actions.push(
            Button::icon_only("copy", env.t("menu.copyPath"))
                .on(Act::Page(PageAct::CopyPathOne(entry.key.clone())))
                .into(),
        );
    }
    actions.push(
        Button::icon_only("hash", env.t("menu.copyId"))
            .on(Act::Page(PageAct::CopyIdOne(entry.key.clone())))
            .into(),
    );
    actions.push(
        button(env.t("menu.archive"))
            .icon("archive")
            .ghost()
            .on(Act::Page(PageAct::ArchiveOne(entry.key.clone())))
            .into(),
    );
    blocks.push(row(actions).gap(Size::S).wrap().into());

    column(blocks).gap(Size::S).into()
}
