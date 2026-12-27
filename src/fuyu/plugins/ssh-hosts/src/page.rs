use fuyu_plugin::view::{
    Align, Button, EmptyKind, InputKind, List, Node, Row, SendWhen, Size, Tab, Tone, badge,
    button, code, column, empty, icon, input, list, row, row_item, tabs, text, toast, toggle,
};
use fuyu_plugin::{Env, Point, Surface};

use crate::hosts::{MAX_ENABLED, format_custom_address};
use crate::settings::render_settings;
use crate::tunnel::{LiveState, PortQuestion, TunnelRuntime, export_line};
use crate::{Act, LIST_ID, SshHosts, ViewTab};

pub const NARROW_WIDTH: u32 = 420;
pub const INLINE_LIMIT: usize = 20;
pub const FORM_HOST_LIMIT: usize = 20;

pub fn is_narrow(env: &Env) -> bool {
    let width = env.frame().width;
    width > 0 && width < NARROW_WIDTH
}

pub fn tunnel_port_key(host: &str) -> String {
    format!("port:{host}")
}

fn named_button(label: impl Into<String>, name: impl Into<String>) -> Button {
    let mut made = button(label);
    made.name = name.into();
    made
}

pub fn render(app: &SshHosts, surface: &Surface, env: &Env) -> Node {
    match surface.point {
        Point::Settings => render_settings(app, env),
        _ => render_island(app, env),
    }
}

pub fn rows(app: &SshHosts, list_id: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
    if list_id != LIST_ID {
        return Vec::new();
    }
    let filtered = app.filtered_host_names();
    let start = usize::try_from(from).unwrap_or(usize::MAX).min(filtered.len());
    let end = usize::try_from(to).unwrap_or(usize::MAX).min(filtered.len());
    let narrow = is_narrow(env);
    filtered[start..end]
        .iter()
        .map(|host| build_host_row(app, host, narrow, env))
        .collect()
}

pub(crate) fn proxy_text(app: &SshHosts, env: &Env) -> String {
    match app.screen.proxy {
        Some(found) => env.tf(
            "proxy.line",
            &[("port", &found.port), ("source", &env.t(found.found.label_key()))],
        ),
        None => env.t("proxy.looking").to_owned(),
    }
}

fn render_island(app: &SshHosts, env: &Env) -> Node {
    let narrow = is_narrow(env);
    let mut items: Vec<Node> = Vec::new();
    items.push(header_bar(app, narrow, env));

    if let Some(old_problem) = &app.screen.old_problem {
        items.push(
            row([
                Node::from(text(env.t(old_problem.key())).tone(Tone::Danger).grow()),
                button(env.t("page.retryImport")).on(Act::RetryImport).into(),
            ])
            .align(Align::Center)
            .gap(Size::S)
            .wrap()
            .card()
            .into(),
        );
    }

    if let Some(reason) = &app.screen.config_error {
        items.push(
            row([
                Node::from(
                    text(env.tf("error.sshConfigRead", &[("reason", reason)]))
                        .tone(Tone::Danger)
                        .grow(),
                ),
                button(env.t("page.retry")).on(Act::Refresh).into(),
            ])
            .align(Align::Center)
            .gap(Size::S)
            .wrap()
            .card()
            .into(),
        );
    }

    if let Some(problem) = &app.screen.problem {
        items.push(text(problem.words(env)).tone(Tone::Danger).into());
    }

    items.push(proxy_bar(app, narrow, env));

    if app.screen.adding {
        items.push(add_host_card(app, narrow, env));
    }

    let all_names = app.all_host_names();
    if !app.screen.config_loaded && all_names.is_empty() {
        items.push(empty(env.t("page.loading")).kind(EmptyKind::Loading).into());
    } else if all_names.is_empty() {
        items.push(
            empty(env.t("page.empty"))
                .hint(env.t("page.emptyHint"))
                .action(
                    button(env.t("host.add"))
                        .icon("plus")
                        .primary()
                        .on(Act::OpenAdd),
                )
                .into(),
        );
    } else {
        items.push(tab_and_search(app, &all_names, env));
        let filtered = app.filtered_host_names();
        if filtered.is_empty() {
            items.push(
                List::of(LIST_ID, Vec::new())
                    .name(env.t("host.section"))
                    .empty(empty(env.t("page.noMatch")).kind(EmptyKind::NoMatch))
                    .into(),
            );
        } else if filtered.len() <= INLINE_LIMIT {
            let built: Vec<Row> = filtered
                .iter()
                .map(|host| build_host_row(app, host, narrow, env))
                .collect();
            items.push(List::of(LIST_ID, built).name(env.t("host.section")).into());
        } else {
            let total = u32::try_from(filtered.len()).unwrap_or(u32::MAX);
            items.push(list(LIST_ID, total).name(env.t("host.section")).into());
        }
        items.push(text(env.t("page.keyOnlyHint")).dim().size(Size::S).into());
    }

    if let Some(notice) = &app.screen.notice {
        items.push(
            toast("notice", notice.words(env))
                .tone(Tone::Good)
                .gone(Act::DismissNotice)
                .into(),
        );
    }

    column(items).padded().gap(Size::M).into()
}

fn header_bar(app: &SshHosts, narrow: bool, env: &Env) -> Node {
    let count = badge(format!("{}/{}", app.hosts.enabled.len(), MAX_ENABLED));
    if narrow {
        let add_btn = if app.screen.adding {
            Button::icon_only("x", env.t("host.cancelAdd")).on(Act::CancelAdd)
        } else {
            Button::icon_only("plus", env.t("host.add")).on(Act::OpenAdd)
        };
        row([
            Node::from(text(env.t("page.shortTitle")).bold().grow()),
            count.into(),
            Button::icon_only("refresh-cw", env.t("page.refresh"))
                .on(Act::Refresh)
                .into(),
            add_btn.into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap()
        .into()
    } else {
        let add_btn = if app.screen.adding {
            button(env.t("host.cancelAdd")).ghost().on(Act::CancelAdd)
        } else {
            button(env.t("host.add")).icon("plus").on(Act::OpenAdd)
        };
        row([
            Node::from(icon("terminal")),
            text(env.t("page.title")).bold().grow().into(),
            count.into(),
            button(env.t("page.refresh"))
                .icon("refresh-cw")
                .ghost()
                .on(Act::Refresh)
                .into(),
            add_btn.into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap()
        .into()
    }
}

fn proxy_bar(app: &SshHosts, narrow: bool, env: &Env) -> Node {
    let copy_btn = if narrow {
        Button::icon_only("copy", env.t("proxy.copy"))
            .disabled(app.screen.proxy.is_none())
            .on(Act::CopyProxy)
    } else {
        button(env.t("proxy.copy"))
            .icon("copy")
            .ghost()
            .disabled(app.screen.proxy.is_none())
            .on(Act::CopyProxy)
    };
    let line = match app.screen.proxy {
        Some(_) => text(proxy_text(app, env)).bold().grow(),
        None => text(proxy_text(app, env)).dim().grow(),
    };
    row([
        Node::from(text(env.t("proxy.current")).dim().size(Size::S)),
        line.into(),
        copy_btn.into(),
    ])
    .align(Align::Center)
    .gap(Size::S)
    .wrap()
    .card()
    .into()
}

fn add_host_card(app: &SshHosts, narrow: bool, env: &Env) -> Node {
    let host_in = input("add-host", env.t("host.address"))
        .value(&app.screen.draft_host)
        .placeholder(env.t("host.addressPlaceholder"))
        .send(SendWhen::Every)
        .on(Act::DraftHost)
        .submit(Act::SaveCustom);
    let port_in = input("add-port", env.t("host.port"))
        .value(&app.screen.draft_port)
        .placeholder(env.t("host.portPlaceholder"))
        .kind(InputKind::Number)
        .send(SendWhen::Every)
        .on(Act::DraftPort)
        .submit(Act::SaveCustom);
    let user_in = input("add-user", env.t("host.user"))
        .value(&app.screen.draft_user)
        .placeholder(env.t("host.userPlaceholder"))
        .send(SendWhen::Every)
        .on(Act::DraftUser)
        .submit(Act::SaveCustom);
    let name_in = input("add-name", env.t("host.name"))
        .value(&app.screen.draft_name)
        .placeholder(env.t("host.namePlaceholder"))
        .send(SendWhen::Every)
        .on(Act::DraftName)
        .submit(Act::SaveCustom);

    let fields: Node = if narrow {
        column([
            Node::from(host_in),
            port_in.into(),
            user_in.into(),
            name_in.into(),
        ])
        .gap(Size::S)
        .into()
    } else {
        column([
            Node::from(row([Node::from(host_in), port_in.into()]).gap(Size::S).wrap()),
            row([Node::from(user_in), name_in.into()])
                .gap(Size::S)
                .wrap()
                .into(),
        ])
        .gap(Size::S)
        .into()
    };

    column([
        Node::from(text(env.t("host.editHint")).dim().size(Size::S)),
        fields,
        row([
            Node::from(button(env.t("host.save")).primary().on(Act::SaveCustom)),
            button(env.t("host.cancelAdd"))
                .ghost()
                .on(Act::CancelAdd)
                .into(),
        ])
        .gap(Size::S)
        .wrap()
        .into(),
    ])
    .title(env.t("host.editTitle"))
    .gap(Size::S)
    .card()
    .into()
}

fn tab_and_search(app: &SshHosts, all_names: &[String], env: &Env) -> Node {
    let active_tunnels = app.tunnels.hosts.iter().filter(|item| item.enabled).count();
    let tab_bar = tabs(
        app.screen.tab.id(),
        [
            Tab::new()
                .with_id(ViewTab::All.id().to_owned())
                .with_label(env.t("page.tabAll").to_owned())
                .with_count(u32::try_from(all_names.len()).ok())
                .with_dot(false),
            Tab::new()
                .with_id(ViewTab::Hosts.id().to_owned())
                .with_label(env.t("page.tabHosts").to_owned())
                .with_count(u32::try_from(app.hosts.enabled.len()).ok())
                .with_dot(false),
            Tab::new()
                .with_id(ViewTab::Tunnels.id().to_owned())
                .with_label(env.t("page.tabTunnels").to_owned())
                .with_count(u32::try_from(active_tunnels).ok())
                .with_dot(active_tunnels > 0),
        ],
    )
    .name(env.t("page.title"))
    .on(Act::SwitchTab);

    let mut search = input("search-hosts", env.t("page.search"))
        .value(&app.screen.query)
        .placeholder(env.t("page.searchPlaceholder"))
        .send(SendWhen::Every)
        .before(icon("search"))
        .on(Act::Search);
    if !app.screen.query.is_empty() {
        search =
            search.after(Button::icon_only("x", env.t("page.clearSearch")).on(Act::ClearSearch));
    }

    column([
        Node::from(tab_bar),
        text(env.tf("host.sectionHint", &[("on", &app.hosts.enabled.len())]))
            .dim()
            .size(Size::S)
            .into(),
        search.into(),
    ])
    .gap(Size::S)
    .into()
}

fn build_host_row(app: &SshHosts, host: &str, narrow: bool, env: &Env) -> Row {
    let is_enabled = app.hosts.is_enabled(host);
    let custom = app.hosts.custom_of(host);
    let saved_tunnel = app.tunnels.get(host);
    let runtime = app.screen.runtime.get(host);
    let tunnel_on = saved_tunnel.is_some_and(|item| item.enabled);
    let show_host = app.screen.tab != ViewTab::Tunnels;
    let show_tunnel = app.screen.tab != ViewTab::Hosts;

    let mut made = row_item(host, host);
    if show_host {
        made = made.lead(
            toggle(env.tf("host.toggle", &[("host", &host)]), is_enabled)
                .on(Act::ToggleHost(host.to_owned())),
        );
    } else {
        made = made.lead(
            toggle(env.tf("tunnel.toggle", &[("host", &host)]), tunnel_on)
                .on(Act::ToggleTunnel(host.to_owned())),
        );
    }

    let source_words = match custom {
        Some(entry) => format!(
            "{} · {}",
            env.t("host.customBadge"),
            format_custom_address(entry)
        ),
        None => env.t("host.fromConfig").to_owned(),
    };

    if show_tunnel {
        let (words, tone) =
            tunnel_status(saved_tunnel.map(|item| item.remote_port), tunnel_on, runtime, env);
        made = made.meta(text(format!("{source_words} · {words}")).tone(tone).size(Size::S));
    } else {
        let (state_words, tone) = if is_enabled {
            (env.t("host.enabledOn"), Tone::Good)
        } else {
            (env.t("host.enabledOff"), Tone::Dim)
        };
        made = made.meta(
            text(format!("{source_words} · {state_words}"))
                .tone(tone)
                .size(Size::S),
        );
    }

    if !narrow {
        if show_host && show_tunnel {
            made = made.trail(
                toggle(env.tf("tunnel.toggle", &[("host", &host)]), tunnel_on)
                    .on(Act::ToggleTunnel(host.to_owned())),
            );
        }
        if show_host {
            made = made.trail(
                Button::icon_only("file-cog", format!("{} · {host}", env.t("host.writeConfig")))
                    .on(Act::WriteConfig(host.to_owned())),
            );
            if custom.is_some() {
                made = made.trail(remove_host_button(host, env));
            }
        }
    } else if show_host {
        made = made.trail(
            Button::icon_only("file-cog", format!("{} · {host}", env.t("host.writeConfig")))
                .on(Act::WriteConfig(host.to_owned())),
        );
        if custom.is_some() {
            made = made.trail(remove_host_button(host, env));
        }
    }

    let mut extras: Vec<Node> = Vec::new();
    if narrow && show_host && show_tunnel {
        extras.push(
            toggle(env.tf("tunnel.toggle", &[("host", &host)]), tunnel_on)
                .on(Act::ToggleTunnel(host.to_owned()))
                .into(),
        );
    }

    if show_tunnel {
        extras.push(tunnel_port_box(
            host,
            saved_tunnel.map(|item| item.remote_port),
            runtime,
            env,
        ));
        if let Some(question) = runtime.and_then(|rt| rt.question.as_ref()) {
            extras.push(question_card(host, question, narrow, env));
        }
        if let Some(saved) = saved_tunnel.filter(|item| item.enabled) {
            extras.push(export_block(host, saved.remote_port, narrow, env));
        }
    }

    if extras.len() == 1 {
        if let Some(only) = extras.into_iter().next() {
            made = made.extra(only);
        }
    } else if !extras.is_empty() {
        made = made.extra(column(extras).gap(Size::S));
    }
    made
}

fn remove_host_button(host: &str, env: &Env) -> Button {
    Button::icon_only("trash-2", env.tf("host.remove", &[("name", &host)]))
        .danger()
        .confirm(env.tf("host.removeConfirm", &[("name", &host)]))
        .on(Act::RemoveCustom(host.to_owned()))
}

fn tunnel_port_box(
    host: &str,
    saved_port: Option<u16>,
    runtime: Option<&TunnelRuntime>,
    env: &Env,
) -> Node {
    let shown = runtime
        .and_then(|rt| rt.draft_port.clone())
        .or_else(|| saved_port.map(|port| port.to_string()))
        .unwrap_or_default();
    let placeholder = format!(
        "{} ({})",
        env.t("tunnel.portLabel"),
        env.t("tunnel.portPlaceholder")
    );
    let mut box_in = input(tunnel_port_key(host), env.tf("tunnel.port", &[("host", &host)]))
        .value(&shown)
        .placeholder(placeholder)
        .kind(InputKind::Number)
        .send(SendWhen::Pause)
        .on(Act::TunnelPortTyped(host.to_owned()))
        .submit(Act::TunnelPortSubmit(host.to_owned()));
    if !shown.is_empty() || saved_port.is_some() {
        box_in = box_in.after(
            Button::icon_only("x", env.tf("tunnel.clearPort", &[("host", &host)]))
                .on(Act::ClearTunnelPort(host.to_owned())),
        );
    }
    box_in.into()
}

fn question_card(host: &str, question: &PortQuestion, narrow: bool, env: &Env) -> Node {
    let prompt = match &question.unchecked {
        None => env.tf(
            "tunnel.confirmTaken",
            &[("host", &host), ("port", &question.port)],
        ),
        Some(problem) => {
            let reason = problem.words(env);
            env.tf(
                "tunnel.confirmUnchecked",
                &[("host", &host), ("port", &question.port), ("reason", &reason)],
            )
        }
    };
    let yes = named_button(
        env.t("tunnel.yes"),
        format!("{} · {host}", env.t("tunnel.yes")),
    )
    .primary()
    .on(Act::ConfirmTunnel(host.to_owned()));
    let no = named_button(
        env.t("tunnel.no"),
        format!("{} · {host}", env.t("tunnel.no")),
    )
    .ghost()
    .on(Act::CancelTunnelQuestion(host.to_owned()));
    let buttons = row([Node::from(yes), no.into()]).gap(Size::S).wrap();
    if narrow {
        column([
            Node::from(text(prompt).tone(Tone::Warn).size(Size::S)),
            buttons.into(),
        ])
        .gap(Size::S)
        .card()
        .into()
    } else {
        row([
            Node::from(text(prompt).tone(Tone::Warn).size(Size::S).grow()),
            buttons.into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap()
        .card()
        .into()
    }
}

fn export_block(host: &str, remote_port: u16, narrow: bool, env: &Env) -> Node {
    let snippet = code(export_line(remote_port)).language("sh").nowrap();
    let copy_btn = if narrow {
        Button::icon_only("copy", format!("{} · {host}", env.t("tunnel.copyExport")))
            .on(Act::CopyExport(host.to_owned()))
    } else {
        named_button(
            env.t("tunnel.copyExport"),
            format!("{} · {host}", env.t("tunnel.copyExport")),
        )
        .icon("copy")
        .ghost()
        .on(Act::CopyExport(host.to_owned()))
    };
    row([Node::from(snippet), copy_btn.into()])
        .align(Align::Center)
        .gap(Size::S)
        .wrap()
        .into()
}

pub fn tunnel_status(
    saved_port: Option<u16>,
    enabled: bool,
    runtime: Option<&TunnelRuntime>,
    env: &Env,
) -> (String, Tone) {
    if let Some(rt) = runtime {
        if rt.invalid_port {
            return (env.t("tunnel.portInvalid").to_owned(), Tone::Danger);
        }
        if rt.checking.is_some() {
            return (env.t("tunnel.checking").to_owned(), Tone::Accent);
        }
    }
    if !enabled {
        return match saved_port {
            Some(_) => (env.t("tunnel.off").to_owned(), Tone::Dim),
            None => (env.t("tunnel.needsPort").to_owned(), Tone::Dim),
        };
    }
    match runtime.map(|rt| &rt.state) {
        Some(LiveState::Connected) => (env.t("tunnel.connected").to_owned(), Tone::Good),
        Some(LiveState::PortInUse) => (env.t("tunnel.portInUse").to_owned(), Tone::Warn),
        Some(LiveState::Failed(reason)) => {
            (env.tf("tunnel.error", &[("reason", reason)]), Tone::Danger)
        }
        Some(LiveState::Connecting | LiveState::Off) | None => {
            (env.t("tunnel.connecting").to_owned(), Tone::Accent)
        }
    }
}
