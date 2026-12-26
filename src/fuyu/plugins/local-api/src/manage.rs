use fuyu_plugin::Env;
use fuyu_plugin::view::{
    Align, Node, Size, Tone, badge, button, code, column, row, text, toggle,
};

use crate::mcp_config::{McpClientStatus, McpState};
use crate::page::feedback_toast;
use crate::plugin_tools::Tool;
use crate::switches::{
    AGENTS_PLUGIN, CLIPBOARD_PLUGIN, MESSAGES_PLUGIN, NOTES_PLUGIN, TODOS_PLUGIN,
};
use crate::{Act, ListenPhase, LocalApi};

pub fn example_snippet(system: &str, config_path: &str) -> (&'static str, String) {
    if system == "macos" {
        let escaped = config_path.replace('\'', "'\\''");
        let snippet = format!(
            "CFG='{escaped}'\nPORT=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))[\"port\"])' \"$CFG\")\nTOKEN=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))[\"token\"])' \"$CFG\")\ncurl -sS -H \"Authorization: Bearer $TOKEN\" \"http://127.0.0.1:$PORT/v1/health\""
        );
        ("sh", snippet)
    } else {
        let win_path = config_path.replace('/', "\\").replace('\'', "''");
        let snippet = format!(
            "$cfg = Get-Content -Raw -LiteralPath '{win_path}' | ConvertFrom-Json\nInvoke-RestMethod -Headers @{{ Authorization = \"Bearer $($cfg.token)\" }} -Uri \"http://127.0.0.1:$($cfg.port)/v1/health\""
        );
        ("powershell", snippet)
    }
}

fn route_row(
    plugin: &LocalApi,
    env: &Env,
    title_key: &str,
    feature_plugin: &str,
    on_label: &str,
    off_label: &str,
    allowed: bool,
) -> Node {
    let feature_on = plugin.runtime.features.is_on(feature_plugin);
    let (status_text, tone) = if !feature_on {
        (env.t("manage.featureOff"), Tone::Warn)
    } else if allowed {
        (env.t(on_label), Tone::Good)
    } else {
        (env.t(off_label), Tone::Dim)
    };

    let mut line = row::<Node>([
        text(env.t(title_key)).bold().grow().into(),
        badge(status_text).tone(tone).into(),
    ])
    .align(Align::Center)
    .gap(Size::S)
    .wrap();

    if !feature_on {
        line = line.push(
            button(env.t("manage.openSettings"))
                .ghost()
                .on(Act::OpenFeatureSettings {
                    plugin: feature_plugin.to_owned(),
                }),
        );
    }
    line.into()
}

fn mcp_client_row(status: &McpClientStatus, has_command: bool, env: &Env) -> Node {
    let (badge_text, tone) = match status.state {
        McpState::Installed => (env.t("manage.mcpInstalled"), Tone::Good),
        McpState::Other => (env.t("manage.mcpOther"), Tone::Warn),
        McpState::Broken => (env.t("manage.mcpBroken"), Tone::Danger),
        McpState::TooLarge => (env.t("manage.mcpTooLarge"), Tone::Danger),
        McpState::Missing if status.detected => (env.t("manage.mcpNotSet"), Tone::Dim),
        McpState::Missing => (env.t("manage.mcpNotDetected"), Tone::Dim),
    };

    let mut actions: Vec<Node> = Vec::new();
    let editable = !matches!(status.state, McpState::Broken | McpState::TooLarge);
    if editable && has_command {
        match status.state {
            McpState::Missing => actions.push(
                button(env.t("manage.mcpAdd"))
                    .primary()
                    .on(Act::InstallMcp {
                        client: status.client,
                    })
                    .into(),
            ),
            McpState::Other => actions.push(
                button(env.t("manage.mcpUpdate"))
                    .primary()
                    .on(Act::InstallMcp {
                        client: status.client,
                    })
                    .into(),
            ),
            McpState::Installed | McpState::Broken | McpState::TooLarge => {}
        }
    }
    if editable && matches!(status.state, McpState::Installed | McpState::Other) {
        actions.push(
            button(env.t("manage.mcpRemove"))
                .ghost()
                .danger()
                .on(Act::RemoveMcp {
                    client: status.client,
                })
                .into(),
        );
    }

    let mut block = column::<Node>([
        row::<Node>([
            text(status.client.display_name()).bold().grow().into(),
            badge(badge_text).tone(tone).into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap()
        .into(),
        text(status.config_path.clone()).dim().size(Size::S).lines(1).into(),
    ])
    .gap(Size::S)
    .card();

    if !actions.is_empty() {
        block = block.push(row(actions).gap(Size::S).wrap());
    }
    block.into()
}

fn render_plugin_tool_row(tool: &Tool, env: &Env) -> Node {
    let locale_key = if env.locale().starts_with("zh") {
        "zh-CN"
    } else {
        "en"
    };
    let title = tool
        .title
        .get(locale_key)
        .or_else(|| tool.title.get("en"))
        .cloned()
        .unwrap_or_else(|| tool.tool.clone());
    let origin_badge = if tool.official {
        badge(env.t("manage.toolOfficial")).tone(Tone::Good)
    } else {
        badge(env.t("manage.toolThirdParty")).tone(Tone::Warn)
    };
    let schema_note = env.tf("manage.toolSchema", &[("count", &tool.schema_length)]);

    column::<Node>([
        row::<Node>([
            toggle(format!("{title} ({})", tool.name), tool.enabled)
                .hint(tool.description.clone())
                .on(Act::TogglePluginTool {
                    key: tool.key.clone(),
                    official: tool.official,
                })
                .into(),
        ])
        .wrap()
        .into(),
        row::<Node>([
            origin_badge.into(),
            text(tool.plugin_name.clone()).dim().size(Size::S).into(),
            text(schema_note).dim().size(Size::S).into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap()
        .into(),
    ])
    .gap(Size::S)
    .card()
    .into()
}

pub fn render_manage(plugin: &LocalApi, env: &Env) -> Node {
    let allowed = plugin.allowed_from(env);
    let is_mac = env.system() == "macos";
    let reveal_label = if is_mac {
        env.t("manage.revealMac")
    } else {
        env.t("manage.revealWin")
    };
    let shell_label = if is_mac {
        env.t("manage.shellMac")
    } else {
        env.t("manage.shellWin")
    };

    let address_line = match &plugin.runtime.phase {
        ListenPhase::Running => row::<Node>([
            badge(env.t("page.running")).tone(Tone::Good).into(),
            text(plugin.listening_url()).bold().grow().into(),
            button(env.t("page.copyUrl"))
                .icon("copy")
                .on(Act::CopyUrl)
                .into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap(),
        ListenPhase::Starting => row::<Node>([
            badge(env.t("page.starting")).tone(Tone::Warn).into(),
            text(plugin.listening_url()).dim().grow().into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap(),
        ListenPhase::Failed(why) => row::<Node>([
            badge(env.t("manage.notRunning")).tone(Tone::Danger).into(),
            text(why.clone()).dim().grow().into(),
            button(env.t("page.retry")).primary().on(Act::RetryStart).into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap(),
    };

    let config_path = plugin.config_display_path();
    let mut connection_card = column::<Node>([
        text(env.t("manage.connectionHint")).dim().size(Size::S).into(),
        text(env.t("manage.address")).bold().size(Size::S).into(),
        address_line.into(),
        text(env.t("manage.token")).bold().size(Size::S).into(),
        text(env.t("manage.tokenHint")).dim().size(Size::S).into(),
        row::<Node>([
            button(env.t("page.copyToken"))
                .icon("key-round")
                .primary()
                .on(Act::CopyToken)
                .into(),
            button(env.t("manage.resetToken"))
                .icon("refresh-cw")
                .confirm(env.t("manage.resetConfirm"))
                .on(Act::RegenerateToken)
                .into(),
        ])
        .gap(Size::S)
        .wrap()
        .into(),
        text(env.t("manage.configFile")).bold().size(Size::S).into(),
        row::<Node>([
            text(config_path.clone()).dim().size(Size::S).grow().lines(1).into(),
            button(reveal_label)
                .icon("folder-open")
                .ghost()
                .on(Act::RevealConfig)
                .into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap()
        .into(),
    ])
    .title(env.t("manage.connectionTitle"))
    .gap(Size::S)
    .card();

    if let Some(ref outdated) = plugin.runtime.outdated_copy {
        connection_card = connection_card.push(
            text(env.tf("notice.tokenCopyOutdated", &[("path", outdated)]))
                .tone(Tone::Warn)
                .size(Size::S),
        );
    }

    let routes_card = column::<Node>([
        text(env.t("manage.routesHint")).dim().size(Size::S).into(),
        route_row(
            plugin,
            env,
            "manage.todos",
            TODOS_PLUGIN,
            "manage.canReadWrite",
            "manage.canRead",
            allowed.write,
        ),
        route_row(
            plugin,
            env,
            "manage.notes",
            NOTES_PLUGIN,
            "manage.canReadWrite",
            "manage.canRead",
            allowed.write,
        ),
        route_row(
            plugin,
            env,
            "manage.agents",
            AGENTS_PLUGIN,
            "manage.canReport",
            "manage.needsWrite",
            allowed.write,
        ),
        route_row(
            plugin,
            env,
            "manage.notices",
            MESSAGES_PLUGIN,
            "manage.canNotify",
            "manage.needsNotify",
            allowed.notify,
        ),
        route_row(
            plugin,
            env,
            "manage.activities",
            MESSAGES_PLUGIN,
            "manage.canActivities",
            "manage.needsActivities",
            allowed.activities,
        ),
        route_row(
            plugin,
            env,
            "manage.clipboard",
            CLIPBOARD_PLUGIN,
            "manage.canClipboard",
            "manage.needsClipboard",
            allowed.clipboard_read,
        ),
    ])
    .title(env.t("manage.routesTitle"))
    .gap(Size::S)
    .card();

    let (lang, snippet) = example_snippet(env.system(), &config_path);
    let try_card = column::<Node>([
        row::<Node>([
            badge(shell_label).tone(Tone::Accent).into(),
            text(env.t("manage.tryHint")).dim().size(Size::S).grow().into(),
            button(env.t("page.copyExample"))
                .icon("copy")
                .ghost()
                .on(Act::CopyExample)
                .into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap()
        .into(),
        code(snippet).language(lang).into(),
    ])
    .title(env.t("manage.tryTitle"))
    .gap(Size::S)
    .card();

    let has_command = plugin.runtime.mcp_setup.command.is_some();
    let command_line: Node = match plugin.runtime.mcp_setup.command.as_deref() {
        Some(cmd) => row::<Node>([
            badge(env.t("manage.mcpCommand")).tone(Tone::Dim).into(),
            text(cmd.to_owned()).size(Size::S).grow().lines(1).into(),
            button(env.t("page.copyCommand"))
                .icon("copy")
                .ghost()
                .on(Act::CopyCommand)
                .into(),
            button(env.t("manage.refreshMcp"))
                .icon("refresh-cw")
                .ghost()
                .on(Act::RefreshMcp)
                .into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap()
        .into(),
        None => row::<Node>([
            text(env.t("manage.mcpMissing"))
                .tone(Tone::Warn)
                .size(Size::S)
                .grow()
                .into(),
            button(env.t("manage.refreshMcp"))
                .icon("refresh-cw")
                .ghost()
                .on(Act::RefreshMcp)
                .into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap()
        .into(),
    };

    let mut mcp_items: Vec<Node> = vec![
        text(env.t("manage.mcpHint")).dim().size(Size::S).into(),
        command_line,
    ];
    for client_status in &plugin.runtime.mcp_setup.clients {
        mcp_items.push(mcp_client_row(client_status, has_command, env));
    }
    let mcp_card = column(mcp_items)
        .title(env.t("manage.mcpTitle"))
        .gap(Size::S)
        .card();

    let seen_senders = plugin.runtime.senders.seen(&plugin.muted_sources);
    let mut sender_nodes: Vec<Node> = vec![text(env.t("manage.sendersHint")).dim().size(Size::S).into()];
    if seen_senders.is_empty() {
        sender_nodes.push(text(env.t("manage.senderEmpty")).dim().size(Size::S).into());
    } else {
        for sender in seen_senders {
            let muted = plugin.muted_sources.contains(&sender.source);
            let label = if sender.name == sender.source {
                sender.source.clone()
            } else {
                format!("{} ({})", sender.name, sender.source)
            };
            let state_badge = if muted {
                badge(env.t("manage.senderMuted")).tone(Tone::Warn)
            } else {
                badge(env.t("manage.senderActive")).tone(Tone::Good)
            };
            sender_nodes.push(
                row::<Node>([
                    toggle(label, !muted)
                        .on(Act::ToggleMuteSender {
                            source: sender.source,
                        })
                        .into(),
                    state_badge.into(),
                ])
                .align(Align::Center)
                .gap(Size::S)
                .wrap()
                .into(),
            );
        }
    }
    let senders_card = column(sender_nodes)
        .title(env.t("manage.sendersTitle"))
        .gap(Size::S)
        .card();

    let mut caller_nodes: Vec<Node> = Vec::new();
    if plugin.allowed_callers.is_empty() {
        caller_nodes.push(text(env.t("manage.callersEmpty")).dim().size(Size::S).into());
    } else {
        for caller in &plugin.allowed_callers {
            caller_nodes.push(
                row::<Node>([
                    text(caller.clone()).grow().lines(1).into(),
                    button(env.t("manage.forgetCaller"))
                        .ghost()
                        .danger()
                        .on(Act::ForgetCaller {
                            caller: caller.clone(),
                        })
                        .into(),
                ])
                .align(Align::Center)
                .gap(Size::S)
                .wrap()
                .into(),
            );
        }
    }
    let callers_card = column(caller_nodes)
        .title(env.t("manage.callersTitle"))
        .gap(Size::S)
        .card();

    let catalog = plugin.current_tools();
    let mut tool_nodes: Vec<Node> = vec![text(env.t("manage.toolsHint")).dim().size(Size::S).into()];
    if catalog.is_empty() {
        tool_nodes.push(text(env.t("manage.toolsEmpty")).dim().size(Size::S).into());
    } else {
        for tool in &catalog {
            tool_nodes.push(render_plugin_tool_row(tool, env));
        }
    }
    let tools_card = column(tool_nodes)
        .title(env.t("manage.toolsTitle"))
        .gap(Size::S)
        .card();

    let mut root = column([
        Node::from(connection_card),
        Node::from(routes_card),
        Node::from(try_card),
        Node::from(mcp_card),
        Node::from(senders_card),
        Node::from(callers_card),
        Node::from(tools_card),
    ])
    .padded()
    .gap(Size::M);

    if let Some(ref fb) = plugin.runtime.feedback {
        root = root.push(feedback_toast(fb, env));
    }

    root.into()
}
