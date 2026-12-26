use fuyu_contracts_ai::usage::{Problem, Usage, Window};
use fuyu_plugin::{
    Env, Node,
    view::{
        Control, Field, Menu, Stack, Tone, badge, button, column, menu, menu_item, progress, row,
        text,
    },
};

use crate::{
    Act,
    alerts::{self, STALE, WindowSub},
    cursor::{self, CursorProblem},
    dsh::{self, DshProblem, DshSource},
    relay::{self, Relay},
    reset_feed::{self, OfficialResetEvent},
    show, workbuddy,
};

fn window_label(env: &Env, window: &Window) -> String {
    match window.name.as_str() {
        "" => env.t("window.fiveHour").to_owned(),
        "day" => env.t("window.day").to_owned(),
        "month" => env.t("window.month").to_owned(),
        "cursorAuto" => env.t("window.cursorAuto").to_owned(),
        "cursorApi" => env.t("window.cursorApi").to_owned(),
        name => name.to_owned(),
    }
}

fn cursor_problem(env: &Env, problem: CursorProblem) -> &str {
    env.t(match problem {
        CursorProblem::NoCredentials => "cursor.noCredentials",
        CursorProblem::SafeStorageUnsupported => "cursor.safeStorageUnsupported",
        CursorProblem::LoginRequired => "cursor.loginRequired",
        CursorProblem::Forbidden => "cursor.forbidden",
        CursorProblem::EndpointChanged => "cursor.endpointChanged",
        CursorProblem::RateLimited => "cursor.rateLimited",
        CursorProblem::Network => "cursor.network",
        CursorProblem::Http => "cursor.http",
        CursorProblem::InvalidResponse => "cursor.invalidResponse",
    })
}

pub fn cursor_card(env: &Env, state: &cursor::State, now: i64) -> Option<Stack> {
    let has_data = !state.windows.is_empty();
    let show_problem = state
        .problem
        .filter(|problem| *problem != CursorProblem::NoCredentials);
    if !has_data && show_problem.is_none() {
        return None;
    }
    let old = state.updated_ms.is_some_and(|at| now - at > STALE);
    let mut heading: Vec<Node> = vec![text(show::name("cursor")).bold().grow().into()];
    heading.extend(state.plan.clone().map(|plan| badge(plan).into()));
    let mut body: Vec<Node> = vec![row(heading).into()];
    for window in &state.windows {
        let title = window_label(env, window);
        let mut right = show::percent(env, window.used);
        if let Some(at) = window.resets_at_ms {
            right = format!("{right} · {}", show::resets(env, at, now));
        }
        let bar = progress(format!("{title} {right}"), show::amount(env, window.used))
            .tone(show::tone(window.used, old));
        body.push(
            column([
                Node::from(row([
                    Node::from(text(title).grow()),
                    text(right).dim().into(),
                ])),
                bar.into(),
            ])
            .into(),
        );
    }
    if let Some(problem) = show_problem {
        body.push(
            text(cursor_problem(env, problem))
                .tone(Tone::Warn)
                .lines(3)
                .into(),
        );
    }
    if let Some(updated) = state.updated_ms.filter(|_| has_data) {
        let key = if old { "page.stale" } else { "page.updated" };
        let ago = show::ago(env, updated, now);
        body.push(
            text(env.tf(key, &[("ago", &ago), ("source", &env.t("source.cursor"))]))
                .dim()
                .lines(2)
                .into(),
        );
    }
    Some(column(body).key("cursor").card())
}

fn relay_problem(env: &Env, problem: Problem) -> &str {
    env.t(match problem {
        Problem::NoCredentials => "relay.noCredentials",
        Problem::LoginRequired | Problem::TokenExpired => "relay.loginRequired",
        Problem::Forbidden => "relay.forbidden",
        Problem::RateLimited => "relay.rateLimited",
        Problem::Network | Problem::NoProxy => "relay.network",
        Problem::Http => "relay.http",
        Problem::InvalidResponse | Problem::EndpointChanged | Problem::InsecureAddress => {
            "relay.invalidResponse"
        }
    })
}

pub fn relay_card(env: &Env, relay: Relay, state: &relay::State, now: i64) -> Stack {
    let mut body: Vec<Node> = vec![row([Node::from(text(relay.name()).bold().grow())]).into()];
    for wallet in &state.wallets {
        let amount = show::currency_amount(&wallet.currency, &wallet.total);
        body.push(text(env.tf("relay.balance", &[("amount", &amount)])).into());
    }
    if let Some(problem) = state.problem {
        body.push(
            text(relay_problem(env, problem))
                .tone(Tone::Warn)
                .lines(3)
                .into(),
        );
    }
    if let Some(updated) = state.updated_ms.filter(|_| !state.wallets.is_empty()) {
        let old = now - updated > STALE;
        let key = if old { "page.stale" } else { "page.updated" };
        let ago = show::ago(env, updated, now);
        body.push(
            text(env.tf(key, &[("ago", &ago), ("source", &env.t("source.relay"))]))
                .dim()
                .lines(2)
                .into(),
        );
    }
    column(body).key(relay.id()).card()
}

fn dsh_problem(env: &Env, problem: DshProblem) -> &str {
    env.t(match problem {
        DshProblem::NoSessions => "dsh.noSessions",
        DshProblem::NoCredentials => "dsh.noCredentials",
        DshProblem::CustomEndpoint => "dsh.customEndpoint",
        DshProblem::LoginRequired => "dsh.loginRequired",
        DshProblem::RateLimited => "dsh.rateLimited",
        DshProblem::Network => "dsh.network",
        DshProblem::Http => "dsh.http",
        DshProblem::InvalidResponse => "dsh.invalidResponse",
    })
}

pub fn dsh_card(env: &Env, state: &dsh::State, now: i64) -> Stack {
    let mut body: Vec<Node> = vec![row([Node::from(text(show::name("dsh")).bold().grow())]).into()];
    for wallet in &state.wallets {
        let amount = show::currency_amount(&wallet.currency, &wallet.total);
        body.push(text(env.tf("dsh.balance", &[("amount", &amount)])).into());
        if wallet.granted.parse::<f64>().is_ok_and(|value| value > 0.0) {
            let topped = show::currency_amount(&wallet.currency, &wallet.topped_up);
            let granted = show::currency_amount(&wallet.currency, &wallet.granted);
            body.push(
                text(env.tf("dsh.breakdown", &[("topped", &topped), ("granted", &granted)]))
                    .dim()
                    .into(),
            );
        }
    }
    if let Some(problem) = state.problem {
        body.push(
            text(dsh_problem(env, problem))
                .tone(Tone::Warn)
                .lines(3)
                .into(),
        );
    }
    if let Some(updated) = state.updated_ms.filter(|_| !state.wallets.is_empty()) {
        let old = now - updated > STALE;
        let key = if old { "page.stale" } else { "page.updated" };
        let ago = show::ago(env, updated, now);
        let source_key = match state.source {
            Some(DshSource::Account) => "source.dshAccount",
            _ => "source.dshApi",
        };
        body.push(
            text(env.tf(key, &[("ago", &ago), ("source", &env.t(source_key))]))
                .dim()
                .lines(2)
                .into(),
        );
    }
    column(body).key("dsh").card()
}

pub fn workbuddy_card(env: &Env, state: &workbuddy::State, now: i64) -> Stack {
    let mut heading: Vec<Node> = vec![text(show::name("workbuddy")).bold().grow().into()];
    heading.extend(state.plan.clone().map(|plan| badge(plan).into()));
    let mut body: Vec<Node> = vec![row(heading).into()];
    if let Some(credits) = &state.credits {
        let seven = crate::parse::fixed(credits.seven_day, 2);
        let today = crate::parse::fixed(credits.today, 2);
        body.push(text(env.tf("workbuddy.sevenDay", &[("credits", &seven)])).into());
        body.push(
            text(env.tf(
                "workbuddy.today",
                &[("today", &today), ("sessions", &credits.sessions)],
            ))
            .dim()
            .into(),
        );
        if let Some(updated) = state.updated_ms {
            let ago = show::ago(env, updated, now);
            body.push(
                text(env.tf(
                    "page.updated",
                    &[("ago", &ago), ("source", &env.t("source.workbuddy"))],
                ))
                .dim()
                .lines(2)
                .into(),
            );
        }
    } else if state.no_sessions {
        body.push(text(env.t("workbuddy.noSessions")).dim().lines(2).into());
    }
    column(body).key("workbuddy").card()
}

pub fn bell_menu(
    env: &Env,
    accounts: &[(&str, &Usage)],
    subs: &[WindowSub],
    now: i64,
) -> Option<Menu> {
    let windows = alerts::subscribable_windows(accounts, now);
    if windows.is_empty() {
        return None;
    }
    let active = windows
        .iter()
        .filter(|(agent, window, _)| alerts::has_window_sub(subs, agent, window))
        .count();
    let name = if active > 0 {
        env.tf("bell.active", &[("count", &active)])
    } else {
        env.t("bell.label").to_owned()
    };
    let items = windows.into_iter().map(|(agent, window, resets_at)| {
        let selected = alerts::has_window_sub(subs, &agent, &window);
        let left = show::remaining_span(env, resets_at - now);
        let label = env.tf(
            "bell.item",
            &[
                ("agent", &show::short_name(&agent)),
                ("span", &show::span(env, &window)),
                ("left", &left),
            ],
        );
        menu_item(format!("{agent}:{window}"), label)
            .checked(selected)
            .stays()
            .on(Act::ToggleSub(agent, window, resets_at))
    });
    Some(
        menu(name, items).icon(if active > 0 { "bell-ring" } else { "bell" }),
    )
}

pub fn reset_strip(
    env: &Env,
    events: &[&OfficialResetEvent],
    error: Option<&str>,
    now: i64,
) -> Option<Stack> {
    if events.is_empty() && error.is_none() {
        return None;
    }
    let mut body: Vec<Node> = vec![text(env.t("reset.title")).bold().into()];
    for event in events {
        let (title, summary) = show::official_reset_text(env, event, now);
        let mut line: Vec<Node> = vec![text(title).grow().into()];
        if let Some(url) = reset_feed::action_url(event) {
            line.push(
                button(env.t("reset.open"))
                    .on(Act::OpenReset(url.to_owned()))
                    .ghost()
                    .into(),
            );
        }
        body.push(row(line).into());
        if !summary.is_empty() {
            body.push(text(summary).dim().lines(2).into());
        }
    }
    if let Some(error) = error {
        body.push(
            text(env.tf("reset.error", &[("error", &error)]))
                .tone(Tone::Warn)
                .lines(2)
                .into(),
        );
    }
    Some(column(body).key("official-reset").card())
}

pub fn relay_key_rows(env: &Env, relays: &[(Relay, &relay::State)]) -> Vec<Field> {
    let mut rows = Vec::new();
    for &(relay, state) in relays {
        let id = relay.id();
        if relay != Relay::OpenRouter {
            rows.push(Field::new(
                format!("{id}.url"),
                env.t(&format!("keys.{id}Url")),
                Control::Text {
                    value: state.url.clone().unwrap_or_default(),
                    placeholder: env.t("keys.urlPlaceholder").to_owned(),
                },
            ));
        }
        let placeholder = if state.saved {
            env.t("keys.replace")
        } else if relay == Relay::Sub2Api {
            env.t("keys.sub2apiPlaceholder")
        } else {
            env.t("keys.enter")
        };
        rows.push(Field::new(
            id,
            env.t(&format!("keys.{id}")),
            Control::Secret {
                kept: state.saved,
                placeholder: placeholder.to_owned(),
            },
        ));
        if relay == Relay::Sub2Api {
            rows.push(Field::new(
                format!("{id}.refresh"),
                env.t("keys.sub2apiRefresh"),
                Control::Secret {
                    kept: state.has_refresh,
                    placeholder: env
                        .t(if state.has_refresh {
                            "keys.replace"
                        } else {
                            "keys.refreshPlaceholder"
                        })
                        .to_owned(),
                },
            ));
        }
        if state.saved {
            rows.push(Field::new(
                format!("{id}.forget"),
                env.t(&format!("keys.{id}Forget")),
                Control::Button {
                    label: env.t("keys.forget").to_owned(),
                },
            ));
        }
    }
    rows
}
