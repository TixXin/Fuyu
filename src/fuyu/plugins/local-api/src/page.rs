use fuyu_plugin::Env;
use fuyu_plugin::view::{
    Align, Amount, Banner, Button, EmptyKind, IconSource, Level, Node, SendWhen, Size, Tone, Trail,
    badge, button, column, empty, icon, input, progress, row, text, toast,
};

use crate::activities::{Activity, is_finished};
use crate::ask::{AskKind, Choice, PendingAsk, caller_key};
use crate::clipboard_api::ClipboardAction;
use crate::external_agents::ExternalAgentStatus;
use crate::{Act, Feedback, ListenPhase, LocalApi};

pub fn activity_icon_name(icon_key: Option<&str>) -> &'static str {
    match icon_key {
        Some("download") => "download",
        Some("upload") => "upload",
        Some("build") => "hammer",
        Some("test") => "flask-conical",
        Some("deploy") => "rocket",
        Some("sync") => "refresh-cw",
        Some("bell") => "bell",
        _ => "terminal",
    }
}

pub fn activity_tone(state: &str) -> Tone {
    match state {
        "waiting" => Tone::Warn,
        "success" => Tone::Good,
        "failed" => Tone::Danger,
        _ => Tone::Accent,
    }
}

fn activity_state_label<'a>(env: &'a Env, state: &str) -> &'a str {
    match state {
        "waiting" => env.t("page.stateWaiting"),
        "success" => env.t("page.stateSuccess"),
        "failed" => env.t("page.stateFailed"),
        _ => env.t("page.stateRunning"),
    }
}

fn agent_phase_label<'a>(env: &'a Env, phase: &str) -> (&'a str, Tone) {
    match phase {
        "running" => (env.t("page.phaseRunning"), Tone::Accent),
        "waiting" => (env.t("page.phaseWaiting"), Tone::Warn),
        "completed" => (env.t("page.phaseCompleted"), Tone::Good),
        "failed" | "stale" => (env.t("page.phaseFailed"), Tone::Danger),
        _ => (env.t("page.phaseIdle"), Tone::Dim),
    }
}

pub fn ask_title(entry: &PendingAsk, env: &Env) -> String {
    match &entry.kind {
        AskKind::UserQuestion => entry.ask.title.clone(),
        AskKind::Clipboard { action, .. } => {
            let key = match action {
                ClipboardAction::Copy => "ask.copyTitle",
                ClipboardAction::Pin => "ask.pinTitle",
                ClipboardAction::Unpin => "ask.unpinTitle",
                ClipboardAction::Delete => "ask.deleteTitle",
            };
            env.tf(key, &[("name", &entry.ask.name)])
        }
    }
}

pub fn ask_choices(entry: &PendingAsk, env: &Env) -> Vec<Choice> {
    match &entry.kind {
        AskKind::Clipboard { .. } => vec![
            Choice {
                id: "allow".into(),
                label: env.t("ask.allow").to_owned(),
            },
            Choice {
                id: "deny".into(),
                label: env.t("ask.deny").to_owned(),
            },
        ],
        AskKind::UserQuestion if entry.ask.options.is_empty() => vec![
            Choice {
                id: "yes".into(),
                label: env.t("ask.yes").to_owned(),
            },
            Choice {
                id: "no".into(),
                label: env.t("ask.no").to_owned(),
            },
        ],
        AskKind::UserQuestion => entry.ask.options.clone(),
    }
}

pub fn feedback_toast(feedback: &Feedback, env: &Env) -> Node {
    let (tone, message) = match feedback {
        Feedback::UrlCopied => (Tone::Good, env.t("notice.urlCopied").to_owned()),
        Feedback::TokenCopied => (Tone::Good, env.t("notice.tokenCopied").to_owned()),
        Feedback::CommandCopied => (Tone::Good, env.t("notice.commandCopied").to_owned()),
        Feedback::ExampleCopied => (Tone::Good, env.t("notice.exampleCopied").to_owned()),
        Feedback::TokenReset => (Tone::Good, env.t("notice.tokenReset").to_owned()),
        Feedback::TokenCopyOutdated(path) => (
            Tone::Warn,
            env.tf("notice.tokenCopyOutdated", &[("path", path)]),
        ),
        Feedback::McpUpdated(client) => (
            Tone::Good,
            env.tf("notice.mcpUpdated", &[("client", &client.display_name())]),
        ),
        Feedback::McpRemoved(client) => (
            Tone::Good,
            env.tf("notice.mcpRemoved", &[("client", &client.display_name())]),
        ),
        Feedback::Failed(why) => (Tone::Danger, env.tf("notice.failed", &[("why", why)])),
    };
    toast("local-api-feedback", message)
        .tone(tone)
        .gone(Act::ToastGone)
        .into()
}

pub fn build_activity_trail(activities: &[Activity], env: &Env) -> Option<Trail> {
    let chosen = activities
        .iter()
        .find(|item| item.state == "waiting")
        .or_else(|| activities.iter().find(|item| !is_finished(&item.state)))
        .or_else(|| activities.first())?;
    let level = if chosen.state == "waiting" {
        Level::Urgent
    } else {
        Level::Active
    };
    Some(Trail {
        icon: Some(IconSource::Name(activity_icon_name(chosen.icon.as_deref()).into())),
        text: chosen.title.clone(),
        progress: chosen.progress.map(Amount::Value),
        tone: activity_tone(&chosen.state),
        level,
        name: env.t("bar.activityName").to_owned(),
        ..Trail::default()
    })
}

pub fn build_activity_banner(activities: &[Activity]) -> Option<Banner> {
    let chosen = activities
        .iter()
        .find(|item| item.state == "waiting" || !item.buttons.is_empty())?;
    let buttons: Vec<Button> = chosen
        .buttons
        .iter()
        .enumerate()
        .map(|(idx, btn)| {
            let mut made = button(btn.label.clone()).on(Act::PressActivity {
                id: chosen.id.clone(),
                button: btn.id.clone(),
            });
            if idx == 0 {
                made = made.primary();
            }
            made
        })
        .collect();
    let content = chosen
        .progress
        .map(|val| Box::new(Node::from(progress(chosen.title.clone(), Amount::Value(val)))));
    Some(Banner {
        title: chosen.title.clone(),
        body: chosen.body.clone().unwrap_or_else(|| chosen.name.clone()),
        icon: Some(IconSource::Name(activity_icon_name(chosen.icon.as_deref()).into())),
        tone: activity_tone(&chosen.state),
        level: if chosen.state == "waiting" {
            Level::Urgent
        } else {
            Level::Active
        },
        buttons,
        content,
        ..Banner::default()
    })
}

pub fn build_ask_banner(entry: &PendingAsk, env: &Env) -> Banner {
    let choices = ask_choices(entry, env);
    let buttons: Vec<Button> = choices
        .into_iter()
        .enumerate()
        .map(|(idx, choice)| {
            let mut btn = button(choice.label).on(Act::AnswerAsk {
                id: entry.ask.id,
                option: Some(choice.id.clone()),
            });
            if choice.id == "deny" {
                btn = btn.danger();
            } else if idx == 0 {
                btn = btn.primary();
            }
            btn
        })
        .collect();
    let body = match &entry.ask.body {
        Some(detail) if !detail.is_empty() => format!("{} · {detail}", entry.ask.name),
        _ => entry.ask.name.clone(),
    };
    Banner {
        title: ask_title(entry, env),
        body,
        icon: Some(IconSource::Name("message-circle-question".into())),
        tone: Tone::Warn,
        level: Level::Urgent,
        buttons,
        ..Banner::default()
    }
}

fn render_question_card(plugin: &LocalApi, entry: &PendingAsk, env: &Env) -> Node {
    let ask = &entry.ask;
    let choices = ask_choices(entry, env);
    let mut header = row::<Node>([
        badge(ask.name.clone()).tone(Tone::Warn).into(),
        text(ask_title(entry, env)).bold().grow().into(),
        Button::icon_only("x", env.t("page.dismiss"))
            .on(Act::DismissAsk { id: ask.id })
            .into(),
    ])
    .align(Align::Center)
    .gap(Size::S)
    .wrap();
    if let Some(cwd) = ask.cwd.as_deref().filter(|cwd| !cwd.is_empty()) {
        header = header.push(text(cwd).dim().size(Size::S));
    }

    let mut card = column([Node::from(header)]).gap(Size::S).card();
    if let Some(body) = ask.body.as_deref().filter(|body| !body.is_empty()) {
        card = card.push(text(body).lines(4));
    }

    let option_buttons: Vec<Node> = choices
        .into_iter()
        .enumerate()
        .map(|(idx, choice)| {
            let mut btn = button(choice.label).on(Act::AnswerAsk {
                id: ask.id,
                option: Some(choice.id.clone()),
            });
            if choice.id == "deny" {
                btn = btn.danger();
            } else if idx == 0 {
                btn = btn.primary();
            }
            btn.into()
        })
        .collect();
    card = card.push(row(option_buttons).gap(Size::S).wrap());

    if ask.allow_text {
        let draft = plugin
            .runtime
            .draft_replies
            .get(&ask.id)
            .cloned()
            .unwrap_or_default();
        let reply_box = input(format!("ask-reply-{}", ask.id), env.t("page.replyLabel"))
            .value(draft)
            .placeholder(env.t("page.replyPlaceholder"))
            .send(SendWhen::Every)
            .on(Act::DraftReply { id: ask.id })
            .submit(Act::SubmitAskReply { id: ask.id });
        card = card.push(reply_box);
        card = card.push(
            row::<Node>([button(env.t("page.sendReply"))
                .on(Act::SubmitAskReply { id: ask.id })
                .into()])
            .gap(Size::S)
            .wrap(),
        );
    }

    if matches!(entry.kind, AskKind::UserQuestion) {
        let caller = caller_key(&ask.source, ask.cwd.as_deref());
        let remembered = plugin.allowed_callers.contains(&caller);
        let mut caller_actions: Vec<Node> = Vec::new();
        if !remembered {
            caller_actions.push(
                button(env.t("page.allowAlways"))
                    .ghost()
                    .on(Act::AllowCallerAlways { id: ask.id })
                    .into(),
            );
        }
        caller_actions.push(
            button(env.t("page.declineCaller"))
                .ghost()
                .danger()
                .on(Act::DeclineAsk { id: ask.id })
                .into(),
        );
        card = card.push(row(caller_actions).gap(Size::S).wrap());
    }

    card.into()
}

fn render_activity_card(activity: &Activity, env: &Env) -> Node {
    let tone = activity_tone(&activity.state);
    let head = row::<Node>([
        icon(activity_icon_name(activity.icon.as_deref()))
            .tone(tone)
            .into(),
        text(activity.title.clone()).bold().grow().into(),
        badge(activity_state_label(env, &activity.state))
            .tone(tone)
            .into(),
        Button::icon_only("x", env.t("page.clearActivity"))
            .on(Act::RemoveActivity {
                id: activity.id.clone(),
            })
            .into(),
    ])
    .align(Align::Center)
    .gap(Size::S)
    .wrap();

    let mut card = column([
        Node::from(head),
        Node::from(text(activity.name.clone()).dim().size(Size::S)),
    ])
    .gap(Size::S)
    .card();

    if let Some(body) = activity.body.as_deref().filter(|body| !body.is_empty()) {
        card = card.push(text(body).lines(3));
    }
    if let Some(amount) = activity.progress {
        card = card.push(progress(activity.title.clone(), Amount::Value(amount)).tone(tone));
    }
    if !activity.buttons.is_empty() {
        let btns: Vec<Node> = activity
            .buttons
            .iter()
            .enumerate()
            .map(|(idx, btn)| {
                let mut made = button(btn.label.clone()).on(Act::PressActivity {
                    id: activity.id.clone(),
                    button: btn.id.clone(),
                });
                if idx == 0 {
                    made = made.primary();
                }
                made.into()
            })
            .collect();
        card = card.push(row(btns).gap(Size::S).wrap());
    }
    card.into()
}

fn render_external_agent_row(status: &ExternalAgentStatus, env: &Env) -> Node {
    let (label, tone) = agent_phase_label(env, &status.phase);
    let summary = match (&status.title, &status.host) {
        (Some(title), Some(host)) => format!("{title} · {host}"),
        (Some(title), None) => title.clone(),
        (None, Some(host)) => format!("{} · {host}", status.name),
        (None, None) => status.name.clone(),
    };
    row::<Node>([
        badge(status.name.clone()).tone(tone).into(),
        text(summary).grow().lines(1).into(),
        badge(label).tone(tone).into(),
    ])
    .align(Align::Center)
    .gap(Size::S)
    .wrap()
    .card()
    .into()
}

pub fn render_main(plugin: &LocalApi, env: &Env) -> Node {
    if matches!(plugin.runtime.phase, ListenPhase::Starting) && !plugin.runtime.booted {
        return column::<Node>([empty(env.t("page.loading")).kind(EmptyKind::Loading).into()])
            .padded()
            .gap(Size::M)
            .into();
    }

    if let ListenPhase::Failed(ref why) = plugin.runtime.phase {
        let mut root = column::<Node>([empty(env.t("page.error"))
            .kind(EmptyKind::Failed)
            .hint(env.tf("page.errorDetail", &[("why", why)]))
            .action(button(env.t("page.retry")).primary().on(Act::RetryStart))
            .into()])
        .padded()
        .gap(Size::M);
        if let Some(ref fb) = plugin.runtime.feedback {
            root = root.push(feedback_toast(fb, env));
        }
        return root.into();
    }

    let url = plugin.listening_url();
    let status_badge = match plugin.runtime.phase {
        ListenPhase::Running => badge(env.t("page.running")).tone(Tone::Good),
        ListenPhase::Starting => badge(env.t("page.starting")).tone(Tone::Warn),
        ListenPhase::Failed(_) => badge(env.t("page.error")).tone(Tone::Danger),
    };

    let status_bar = column::<Node>([
        row::<Node>([
            status_badge.into(),
            badge(env.t("page.localOnly")).tone(Tone::Dim).into(),
            badge(env.t("page.tokenRequired")).tone(Tone::Dim).into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap()
        .into(),
        text(url).bold().lines(1).into(),
        row::<Node>([
            button(env.t("page.copyUrl"))
                .icon("copy")
                .on(Act::CopyUrl)
                .into(),
            button(env.t("page.copyToken"))
                .icon("key-round")
                .on(Act::CopyToken)
                .into(),
            button(env.t("page.manage"))
                .icon("settings")
                .ghost()
                .on(Act::OpenManage)
                .into(),
        ])
        .gap(Size::S)
        .wrap()
        .into(),
    ])
    .gap(Size::S)
    .card();

    let mut root = column([Node::from(status_bar)]).padded().gap(Size::M);

    let asks = plugin.runtime.asks.entries();
    let activities = plugin.runtime.activities.list();
    let external_agents = plugin.runtime.external_agents.list(env.now_ms());

    if asks.is_empty() && activities.is_empty() && external_agents.is_empty() {
        root = root.push(
            empty(env.t("page.empty"))
                .kind(EmptyKind::Nothing)
                .hint(env.t("page.emptyHint"))
                .action(button(env.t("page.manage")).on(Act::OpenManage)),
        );
    } else {
        if !asks.is_empty() {
            let cards: Vec<Node> = asks
                .iter()
                .map(|entry| render_question_card(plugin, entry, env))
                .collect();
            root = root.push(column(cards).title(env.t("page.questions")).gap(Size::S));
        }
        if !activities.is_empty() {
            let cards: Vec<Node> = activities
                .iter()
                .map(|activity| render_activity_card(activity, env))
                .collect();
            root = root.push(column(cards).title(env.t("page.activities")).gap(Size::S));
        }
        if !external_agents.is_empty() {
            let rows: Vec<Node> = external_agents
                .iter()
                .map(|item| render_external_agent_row(item, env))
                .collect();
            root = root.push(column(rows).title(env.t("page.externalAgents")).gap(Size::S));
        }
    }

    if let Some(ref fb) = plugin.runtime.feedback {
        root = root.push(feedback_toast(fb, env));
    }

    root.into()
}
