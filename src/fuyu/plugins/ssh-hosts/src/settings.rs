use fuyu_plugin::view::{Control, Field, Node, Section, Tone, form};
use fuyu_plugin::{Cx, Env};

use crate::hosts::format_custom_address;
use crate::page::{FORM_HOST_LIMIT, proxy_text, tunnel_status};
use crate::tunnel::export_line;
use crate::{Act, SshHosts, UiProblem};

pub fn render_settings(app: &SshHosts, env: &Env) -> Node {
    let mut sections = Vec::new();

    if app.screen.old_problem.is_some()
        || app.screen.config_error.is_some()
        || app.screen.problem.is_some()
        || app.screen.notice.is_some()
    {
        let mut status_rows = Vec::new();
        if let Some(old_problem) = &app.screen.old_problem {
            let mut field = Field::new(
                "status:old",
                env.t("page.retryImport"),
                Control::Button {
                    label: env.t("page.retry").to_owned(),
                },
            );
            field.help = env.t(old_problem.key()).to_owned();
            status_rows.push(field);
        }
        if let Some(reason) = &app.screen.config_error {
            status_rows.push(Field::new(
                "status:config",
                env.t("host.section"),
                Control::Status {
                    text: env.tf("error.sshConfigRead", &[("reason", reason)]),
                    tone: Tone::Danger,
                },
            ));
        }
        if let Some(problem) = &app.screen.problem {
            status_rows.push(Field::new(
                "status:problem",
                env.t("page.title"),
                Control::Status {
                    text: problem.words(env),
                    tone: Tone::Danger,
                },
            ));
        }
        if let Some(notice) = &app.screen.notice {
            status_rows.push(Field::new(
                "status:notice",
                env.t("page.shortTitle"),
                Control::Status {
                    text: notice.words(env),
                    tone: Tone::Good,
                },
            ));
        }
        sections.push(Section {
            title: String::new(),
            hint: String::new(),
            rows: status_rows,
        });
    }

    let mut copy_field = Field::new(
        "proxy:copy",
        env.t("proxy.copy"),
        Control::Button {
            label: env.t("proxy.copy").to_owned(),
        },
    );
    if app.screen.proxy.is_none() {
        copy_field.disabled = env.t("proxy.looking").to_owned();
    }
    sections.push(Section {
        title: env.t("proxy.section").to_owned(),
        hint: env.t("page.keyOnlyHint").to_owned(),
        rows: vec![
            Field::new(
                "proxy:current",
                env.t("proxy.current"),
                Control::Status {
                    text: proxy_text(app, env),
                    tone: Tone::Plain,
                },
            ),
            copy_field,
            Field::new(
                "proxy:refresh",
                env.t("page.refresh"),
                Control::Button {
                    label: env.t("page.refresh").to_owned(),
                },
            ),
        ],
    });

    sections.push(Section {
        title: env.t("host.editTitle").to_owned(),
        hint: env.t("host.editHint").to_owned(),
        rows: vec![
            Field::new(
                "add:host",
                env.t("host.address"),
                Control::Text {
                    value: app.screen.draft_host.clone(),
                    placeholder: env.t("host.addressPlaceholder").to_owned(),
                },
            ),
            Field::new(
                "add:port",
                env.t("host.port"),
                Control::Text {
                    value: app.screen.draft_port.clone(),
                    placeholder: env.t("host.portPlaceholder").to_owned(),
                },
            ),
            Field::new(
                "add:user",
                env.t("host.user"),
                Control::Text {
                    value: app.screen.draft_user.clone(),
                    placeholder: env.t("host.userPlaceholder").to_owned(),
                },
            ),
            Field::new(
                "add:name",
                env.t("host.name"),
                Control::Text {
                    value: app.screen.draft_name.clone(),
                    placeholder: env.t("host.namePlaceholder").to_owned(),
                },
            ),
            Field::new(
                "add:save",
                env.t("host.add"),
                Control::Button {
                    label: env.t("host.save").to_owned(),
                },
            ),
        ],
    });

    let all_names = app.all_host_names();
    let filtered = app.filtered_host_names();
    let mut host_rows = vec![Field::new(
        "filter:query",
        env.t("page.search"),
        Control::Text {
            value: app.screen.query.clone(),
            placeholder: env.t("page.searchPlaceholder").to_owned(),
        },
    )];

    if all_names.is_empty() {
        host_rows.push(Field::new(
            "hosts:empty",
            env.t("page.empty"),
            Control::Status {
                text: env.t("page.emptyHint").to_owned(),
                tone: Tone::Dim,
            },
        ));
    } else if filtered.is_empty() {
        host_rows.push(Field::new(
            "hosts:nomatch",
            env.t("host.section"),
            Control::Status {
                text: env.t("page.noMatch").to_owned(),
                tone: Tone::Dim,
            },
        ));
    } else {
        for host in filtered.iter().take(FORM_HOST_LIMIT) {
            let mut field = Field::new(
                format!("host:on:{host}"),
                env.tf("host.toggle", &[("host", host)]),
                Control::Toggle(app.hosts.is_enabled(host)),
            );
            field.help = match app.hosts.custom_of(host) {
                Some(custom) => format_custom_address(custom),
                None => env.t("host.fromConfig").to_owned(),
            };
            host_rows.push(field);
            if app.hosts.custom_of(host).is_some() {
                host_rows.push(Field::new(
                    format!("host:rm:{host}"),
                    env.tf("host.remove", &[("name", host)]),
                    Control::Button {
                        label: env.tf("host.remove", &[("name", host)]),
                    },
                ));
            }
        }
        if filtered.len() > FORM_HOST_LIMIT {
            host_rows.push(Field::new(
                "hosts:more",
                env.t("host.section"),
                Control::Status {
                    text: env.tf(
                        "page.filteredNote",
                        &[("total", &filtered.len()), ("shown", &FORM_HOST_LIMIT)],
                    ),
                    tone: Tone::Dim,
                },
            ));
        }
    }

    sections.push(Section {
        title: env.t("host.section").to_owned(),
        hint: env.tf("host.sectionHint", &[("on", &app.hosts.enabled.len())]),
        rows: host_rows,
    });

    if !filtered.is_empty() {
        let mut tunnel_rows = Vec::new();
        for host in filtered.iter().take(FORM_HOST_LIMIT) {
            let saved = app.tunnels.get(host);
            let runtime = app.screen.runtime.get(host);
            let enabled = saved.is_some_and(|item| item.enabled);
            let shown_port = runtime
                .and_then(|rt| rt.draft_port.clone())
                .or_else(|| saved.map(|item| item.remote_port.to_string()))
                .unwrap_or_default();
            let (status_words, _) =
                tunnel_status(saved.map(|item| item.remote_port), enabled, runtime, env);

            let mut port_field = Field::new(
                format!("tunnel:port:{host}"),
                env.tf("tunnel.port", &[("host", host)]),
                Control::Text {
                    value: shown_port,
                    placeholder: env.t("tunnel.portPlaceholder").to_owned(),
                },
            );
            port_field.help = status_words;
            tunnel_rows.push(port_field);

            tunnel_rows.push(Field::new(
                format!("tunnel:on:{host}"),
                env.tf("tunnel.toggle", &[("host", host)]),
                Control::Toggle(enabled),
            ));

            if let Some(question) = runtime.and_then(|rt| rt.question.as_ref()) {
                let prompt = match &question.unchecked {
                    None => env.tf(
                        "tunnel.confirmTaken",
                        &[("host", host), ("port", &question.port)],
                    ),
                    Some(problem) => {
                        let reason = problem.words(env);
                        env.tf(
                            "tunnel.confirmUnchecked",
                            &[("host", host), ("port", &question.port), ("reason", &reason)],
                        )
                    }
                };
                tunnel_rows.push(Field::new(
                    format!("tunnel:yes:{host}"),
                    prompt,
                    Control::Button {
                        label: env.t("tunnel.yes").to_owned(),
                    },
                ));
                tunnel_rows.push(Field::new(
                    format!("tunnel:no:{host}"),
                    format!("{host} · {}", env.t("tunnel.no")),
                    Control::Button {
                        label: env.t("tunnel.no").to_owned(),
                    },
                ));
            }

            if let Some(entry) = saved.filter(|item| item.enabled) {
                let mut copy_export = Field::new(
                    format!("tunnel:copy:{host}"),
                    format!("{host} · {}", env.t("tunnel.copyExport")),
                    Control::Button {
                        label: env.t("tunnel.copyExport").to_owned(),
                    },
                );
                copy_export.help = export_line(entry.remote_port);
                tunnel_rows.push(copy_export);
            }
        }
        sections.push(Section {
            title: env.t("tunnel.section").to_owned(),
            hint: env.t("tunnel.sectionHint").to_owned(),
            rows: tunnel_rows,
        });
    }

    form(sections).on(Act::FormChanged).into()
}

impl SshHosts {
    pub(crate) fn handle_form_changed(&mut self, cx: &mut Cx<Act>) {
        let Some(row_key) = cx.row().map(str::to_owned) else {
            return;
        };
        match row_key.as_str() {
            "status:old" => {
                self.screen.old_problem = None;
                self.start_import(cx);
            }
            "proxy:copy" => {
                if let Some(found) = self.screen.proxy {
                    self.copy_text(format!("127.0.0.1:{}", found.port), cx);
                }
            }
            "proxy:refresh" => {
                self.reload_ssh_config(true, cx);
                self.refresh_proxy(cx);
            }
            "add:host" => self.screen.draft_host = cx.value::<String>().unwrap_or_default(),
            "add:port" => self.screen.draft_port = cx.value::<String>().unwrap_or_default(),
            "add:user" => self.screen.draft_user = cx.value::<String>().unwrap_or_default(),
            "add:name" => self.screen.draft_name = cx.value::<String>().unwrap_or_default(),
            "add:save" => self.save_custom_host(cx),
            "filter:query" => self.screen.query = cx.value::<String>().unwrap_or_default(),
            _ => {
                if let Some(host) = row_key.strip_prefix("host:on:") {
                    let on = cx.value::<bool>().unwrap_or(false);
                    match self.hosts.toggle_enabled(host, on) {
                        Ok(()) => self.screen.problem = None,
                        Err(problem) => self.screen.problem = Some(UiProblem::Host(problem)),
                    }
                } else if let Some(host) = row_key.strip_prefix("host:rm:") {
                    self.remove_custom_host(host, cx);
                } else if let Some(host) = row_key.strip_prefix("tunnel:port:") {
                    let text = cx.value::<String>().unwrap_or_default();
                    self.handle_port_text(host, text, cx);
                } else if let Some(host) = row_key.strip_prefix("tunnel:on:") {
                    let on = cx.value::<bool>().unwrap_or(false);
                    self.handle_tunnel_toggle(host, on, cx);
                } else if let Some(host) = row_key.strip_prefix("tunnel:yes:") {
                    if let Some(q) = self
                        .screen
                        .runtime
                        .get_mut(host)
                        .and_then(|rt| rt.question.take())
                    {
                        self.enable_and_launch_tunnel(host, q.port, cx);
                    }
                } else if let Some(host) = row_key.strip_prefix("tunnel:no:") {
                    if let Some(rt) = self.screen.runtime.get_mut(host) {
                        rt.question = None;
                    }
                } else if let Some(host) = row_key.strip_prefix("tunnel:copy:")
                    && let Some(entry) = self.tunnels.get(host).filter(|item| item.enabled)
                {
                    self.copy_text(export_line(entry.remote_port), cx);
                }
            }
        }
    }
}
