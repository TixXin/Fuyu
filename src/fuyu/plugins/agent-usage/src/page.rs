use fuyu_contracts_ai::usage::{Problem, Source, Usage, Window};
use fuyu_plugin::{
    Env, Node,
    view::{
        Button, Control, Field, Section, Stack, Tone, badge, button, column, empty, form, progress,
        row, text,
    },
};

use crate::{
    Act,
    alerts::{WindowSub, stale},
    cards, cursor, dsh,
    relay::{self, Relay},
    reset_feed::OfficialResetEvent,
    show, workbuddy,
};

fn source(env: &Env, source: Source) -> &str {
    env.t(match source {
        Source::Hud => "source.hud",
        Source::ClaudeDesktop => "source.claudeDesktop",
        Source::Api => "source.api",
        Source::Magpie => "source.magpie",
        Source::Codex => "source.codex",
        Source::Antigravity => "source.antigravity",
        Source::AntigravityCloud => "source.antigravityCloud",
        Source::Glm => "source.glm",
        Source::Kimi => "source.kimi",
        Source::Cursor => "source.cursor",
    })
}

fn reason(env: &Env, source: Source) -> Option<&str> {
    match source {
        Source::Hud => Some(env.t("reason.hud")),
        Source::Codex => Some(env.t("reason.codex")),
        Source::ClaudeDesktop => Some(env.t("reason.claudeDesktop")),
        _ => None,
    }
}

fn problem(env: &Env, account: &str, problem: Problem) -> String {
    let group = match account {
        "antigravity" => "antigravity",
        "glm" | "kimi" => "plan",
        _ => "claude",
    };
    let key = match problem {
        Problem::NoCredentials => "noCredentials",
        Problem::TokenExpired => "tokenExpired",
        Problem::LoginRequired => "loginRequired",
        Problem::Forbidden => "forbidden",
        Problem::RateLimited => "rateLimited",
        Problem::NoProxy => "noProxy",
        Problem::Network => "network",
        Problem::Http => "http",
        Problem::InvalidResponse => "invalidResponse",
        Problem::EndpointChanged => "endpointChanged",
        Problem::InsecureAddress => return env.t("codex.insecureAddress").to_owned(),
    };
    env.t(&format!("{group}.{key}")).to_owned()
}

fn label(env: &Env, window: &Window, fallback: &str) -> String {
    match window.name.as_str() {
        "" => env.t(fallback).to_owned(),
        "day" => env.t("window.day").to_owned(),
        "month" => env.t("window.month").to_owned(),
        "mcpMonth" => env.t("window.mcpMonth").to_owned(),
        "gemini5h" | "3p5h" => env.t("window.fiveHour").to_owned(),
        "gemini7d" | "3p7d" => env.t("window.sevenDay").to_owned(),
        name => name.to_owned(),
    }
}

fn line(env: &Env, title: String, window: &Window, old: bool, now: i64) -> Node {
    let mut right = show::percent(env, window.used);
    if let Some(at) = window.resets_at_ms {
        right = format!("{right} · {}", show::resets(env, at, now));
    }
    let bar = progress(format!("{title} {right}"), show::amount(env, window.used))
        .tone(show::tone(window.used, old));
    column([
        Node::from(row([
            Node::from(text(title).grow()),
            text(right).dim().into(),
        ])),
        bar.into(),
    ])
    .into()
}

fn lines(env: &Env, account: &str, usage: &Usage, now: i64) -> Vec<Node> {
    let old = stale(usage, now);
    let windows: Vec<(&Window, &str)> = usage
        .five_hour
        .iter()
        .map(|window| (window, "window.fiveHour"))
        .chain(
            usage
                .seven_day
                .iter()
                .map(|window| (window, "window.sevenDay")),
        )
        .chain(
            usage
                .models
                .iter()
                .map(|window| (window, "window.sevenDay")),
        )
        .collect();
    let grouped = [
        ("window.gemini", ["gemini7d", "gemini5h"]),
        ("window.others", ["3p7d", "3p5h"]),
    ];
    let known = |name: &str| grouped.iter().any(|(_, names)| names.contains(&name));
    if account != "antigravity"
        || windows.is_empty()
        || !windows.iter().all(|(window, _)| known(&window.name))
    {
        return windows
            .into_iter()
            .map(|(window, fallback)| line(env, label(env, window, fallback), window, old, now))
            .collect();
    }
    let mut found = Vec::new();
    for (title, names) in grouped {
        let rows: Vec<Node> = names
            .iter()
            .filter_map(|name| windows.iter().find(|(window, _)| window.name == *name))
            .map(|(window, fallback)| line(env, label(env, window, fallback), window, old, now))
            .collect();
        if !rows.is_empty() {
            found.push(text(env.t(title)).bold().into());
            found.extend(rows);
        }
    }
    found
}

fn copy_login(env: &Env, copied: bool) -> Node {
    let label = if copied { "page.copied" } else { "page.copyLogin" };
    row([Node::from(button(env.t(label)).on(Act::CopyLogin).ghost())]).into()
}

fn card(env: &Env, account: &str, given: &Usage, now: i64, copied: bool, keychain: bool) -> Stack {
    let usage = show::live(given, now);
    let mut heading: Vec<Node> = vec![text(show::name(account)).bold().grow().into()];
    heading.extend(usage.plan.clone().map(|plan| badge(plan).into()));
    let mut body: Vec<Node> = vec![row(heading).into()];
    let rows = lines(env, account, &usage, now);
    let had = given.five_hour.is_some() || given.seven_day.is_some() || !given.models.is_empty();
    if rows.is_empty() && had {
        body.push(text(env.t("page.expired")).dim().into());
    }
    let numbered = !rows.is_empty();
    body.extend(rows);
    let desktop_only =
        usage.source == Source::ClaudeDesktop && usage.problem == Some(Problem::NoCredentials);
    let mut offered = false;
    if let Some(found) = usage.problem.filter(|_| !desktop_only) {
        let hidden_login = keychain && account == "claudeCode" && found == Problem::NoCredentials;
        let said = if hidden_login {
            env.t("claude.keychain").to_owned()
        } else {
            problem(env, account, found)
        };
        body.push(
            text(said)
                .tone(Tone::Warn)
                .lines(3)
                .into(),
        );
        let signed_out = matches!(
            found,
            Problem::NoCredentials
                | Problem::TokenExpired
                | Problem::LoginRequired
                | Problem::Network
        );
        if account == "claudeCode" && signed_out {
            body.push(copy_login(env, copied));
            offered = true;
        }
    }
    if let Some(updated) = usage.updated_ms.filter(|_| had) {
        let old = stale(&usage, now);
        let key = if old { "page.stale" } else { "page.updated" };
        let ago = show::ago(env, updated, now);
        body.push(
            text(env.tf(
                key,
                &[("ago", &ago), ("source", &source(env, usage.source))],
            ))
            .dim()
            .lines(2)
            .into(),
        );
        if let Some(why) = reason(env, usage.source)
            .filter(|_| (old || !numbered) && (usage.problem.is_none() || desktop_only))
        {
            body.push(text(why).dim().lines(3).into());
            if account == "claudeCode" && usage.source == Source::ClaudeDesktop && !offered {
                body.push(copy_login(env, copied));
            }
        }
    }
    let held: u32 = usage
        .reset_credits
        .iter()
        .map(|credit| credit.remaining)
        .sum();
    if held > 0 {
        let mut credits: Vec<Node> = vec![
            text(env.tf("page.credits", &[("count", &held)]))
                .grow()
                .into(),
        ];
        if usage
            .reset_credits
            .iter()
            .any(|credit| credit.redeem_url.is_some())
        {
            credits.push(
                button(env.t("page.redeem"))
                    .on(Act::Redeem(account.to_owned()))
                    .ghost()
                    .into(),
            );
        }
        body.push(row(credits).into());
    }
    column(body).key(account).card()
}

fn keys(
    env: &Env,
    plans: &[(&str, bool)],
    relays: &[(Relay, &relay::State)],
    note: Option<&str>,
) -> Node {
    let mut rows = Vec::new();
    for (id, kept) in plans {
        let placeholder = env.t(if *kept { "keys.replace" } else { "keys.enter" });
        let secret = Control::Secret {
            kept: *kept,
            placeholder: placeholder.to_owned(),
        };
        rows.push(Field::new(*id, env.t(&format!("keys.{id}")), secret));
        if *kept {
            let forget = Control::Button {
                label: env.t("keys.forget").to_owned(),
            };
            let row = format!("{id}.forget");
            rows.push(Field::new(row, env.t(&format!("keys.{id}Forget")), forget));
        }
    }
    rows.extend(cards::relay_key_rows(env, relays));
    let section = Section {
        title: env.t("keys.title").to_owned(),
        hint: env.t(note.unwrap_or("keys.hint")).to_owned(),
        rows,
    };
    form(vec![section]).on(Act::Form).into()
}

pub struct Shown<'a> {
    pub accounts: Vec<(&'a str, &'a Usage)>,
    pub plans: Vec<(&'a str, bool)>,
    pub relays: Vec<(Relay, &'a relay::State)>,
    pub dsh: Option<&'a dsh::State>,
    pub cursor: Option<&'a cursor::State>,
    pub workbuddy: Option<&'a workbuddy::State>,
    pub window_subs: &'a [WindowSub],
    pub reset_events: Vec<&'a OfficialResetEvent>,
    pub reset_error: Option<&'a str>,
    pub note: Option<&'a str>,
    pub bad_proxy: bool,
    pub bad_codex_config: bool,
    pub mac_keychain: bool,
    pub reading: bool,
    pub early: Option<i64>,
    pub copied: bool,
}

pub fn page(env: &Env, shown: &Shown<'_>, now: i64) -> Node {
    let Shown {
        accounts,
        plans,
        relays,
        dsh,
        cursor,
        workbuddy,
        window_subs,
        reset_events,
        reset_error,
        note,
        bad_proxy,
        bad_codex_config,
        mac_keychain,
        reading,
        early,
        copied,
    } = shown;
    let reading = *reading;
    let watched = [
        "claude",
        "codex",
        "antigravity",
        "glm",
        "kimi",
        "openrouter",
        "newapi",
        "sub2api",
        "dsh",
        "cursor",
        "workbuddy",
    ]
    .iter()
    .any(|key| env.setting::<bool>(key));
    let refresh = Button::icon_only("refresh-cw", env.t("page.refresh"))
        .on(Act::Refresh)
        .busy(reading)
        .ghost();
    let mut header: Vec<Node> = vec![text(env.t("page.title")).bold().grow().into()];
    if let Some(bell) = cards::bell_menu(env, accounts, window_subs, now) {
        header.push(bell.into());
    }
    header.push(refresh.into());
    let mut body: Vec<Node> = vec![row(header).into()];
    if *bad_codex_config {
        body.push(text(env.t("codex.unreadableConfig")).tone(Tone::Warn).lines(3).into());
    }
    if *bad_proxy {
        body.push(text(env.t("page.badProxy")).tone(Tone::Warn).lines(3).into());
    }
    if let Some(left) = early.map(|at| (at - now + 999) / 1_000).filter(|left| *left > 0) {
        body.push(text(env.tf("page.early", &[("seconds", &left)])).dim().into());
    }
    if let Some(strip) = cards::reset_strip(env, reset_events, *reset_error, now) {
        body.push(strip.into());
    }
    let mut extra_cards: Vec<Node> = Vec::new();
    if let Some(cursor_state) = cursor
        && let Some(card) = cards::cursor_card(env, cursor_state, now)
    {
        extra_cards.push(card.into());
    }
    for &(relay, state) in relays {
        extra_cards.push(cards::relay_card(env, relay, state, now).into());
    }
    if let Some(dsh_state) = dsh {
        extra_cards.push(cards::dsh_card(env, dsh_state, now).into());
    }
    if let Some(workbuddy_state) = workbuddy {
        extra_cards.push(cards::workbuddy_card(env, workbuddy_state, now).into());
    }
    if accounts.is_empty() && extra_cards.is_empty() {
        let title = if reading {
            "page.loading"
        } else {
            "page.empty"
        };
        let hint = if watched {
            "page.emptyHint"
        } else {
            "page.allOff"
        };
        body.push(empty(env.t(title)).hint(env.t(hint)).into());
    } else {
        body.extend(
            accounts
                .iter()
                .map(|(id, usage)| card(env, id, usage, now, *copied, *mac_keychain).into()),
        );
        body.extend(extra_cards);
    }
    if !plans.is_empty() || !relays.is_empty() {
        body.push(keys(env, plans, relays, *note));
    }
    column(body).padded().into()
}
