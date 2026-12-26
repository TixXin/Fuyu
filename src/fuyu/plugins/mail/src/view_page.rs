use fuyu_plugin::Env;
use fuyu_plugin::view::{
    Badge, BadgeKind, Button, Clock, EmptyKind, List, Node, Span, Tab, Tone, badge, button,
    column, empty, icon, input, markdown, menu, menu_item, row, row_item, table, table_column,
    table_row, tabs, text, textarea, time_text,
};

use crate::compose::ComposeForm;
use crate::mime::format_bytes;
use crate::view_accounts::render_accounts;
use crate::{AccountStatus, Act, Mail, ReaderState, SavedAccount, ViewMode};

pub fn display_sender<'a>(sender: &'a str, env: &'a Env) -> &'a str {
    if sender.trim().is_empty() {
        env.t("page.unknownSender")
    } else {
        sender
    }
}

pub fn display_subject<'a>(subject: &'a str, env: &'a Env) -> &'a str {
    if subject.trim().is_empty() {
        env.t("page.noSubject")
    } else {
        subject
    }
}

pub fn render_main_page(mail: &Mail, env: &Env) -> Node {
    if !mail.mail_enabled(env) {
        return empty(env.t("page.disabled"))
            .hint(env.t("page.disabledHint"))
            .action(button(env.t("page.manage")).on(Act::OpenPluginSettings))
            .into();
    }

    if mail.mode == ViewMode::Accounts {
        return render_accounts(mail, env, true, false);
    }

    if mail.accounts.is_empty() {
        return empty(env.t("page.noMailbox"))
            .hint(env.t("page.noMailboxHint"))
            .action(
                button(env.t("page.addMailbox"))
                    .primary()
                    .on(Act::OpenAccountsView),
            )
            .into();
    }

    if mail.mode == ViewMode::Compose
        && let Some(ref compose) = mail.compose
    {
        return render_compose(compose, env);
    }

    if mail.mode == ViewMode::Reader
        && let Some(ref reader) = mail.reader
    {
        return render_reader(mail, reader, env);
    }

    render_inbox(mail, env)
}

fn render_inbox(mail: &Mail, env: &Env) -> Node {
    let mut children: Vec<Node> = Vec::new();
    let Some(active) = mail.current_account() else {
        return empty(env.t("page.noMailbox"))
            .hint(env.t("page.noMailboxHint"))
            .action(
                button(env.t("page.addMailbox"))
                    .primary()
                    .on(Act::OpenAccountsView),
            )
            .into();
    };

    if mail.accounts.len() > 1 {
        let tab_items: Vec<Tab> = mail
            .accounts
            .iter()
            .map(|acc| {
                let rt = mail.runtime_of(&acc.email);
                let status = mail.effective_status(acc);
                let count = if acc.enabled {
                    rt.and_then(|r| r.unread_count).filter(|&n| n > 0)
                } else {
                    None
                };
                let dot = matches!(status, AccountStatus::AuthRequired | AccountStatus::Error);
                Tab {
                    id: acc.email.clone(),
                    label: acc.email.clone(),
                    count,
                    dot,
                }
            })
            .collect();
        children.push(
            tabs(&active.email, tab_items)
                .name(env.t("page.manage"))
                .on(Act::SelectAccount)
                .into(),
        );
    }

    children.push(render_inbox_toolbar(mail, active, env));

    if let Some(note_key) = mail.notice_key {
        children.push(text(env.t(note_key)).tone(Tone::Good).into());
    }

    let rt = mail.runtime_of(&active.email);
    let status = mail.effective_status(active);

    if status == AccountStatus::AuthRequired {
        let err_msg = rt
            .and_then(|r| r.error.as_ref())
            .map_or_else(|| env.t("page.authRequiredHint").to_owned(), |e| e.render(env));
        children.push(
            column([
                Node::from(text(env.t("page.authRequired")).bold().tone(Tone::Warn)),
                text(err_msg).dim().into(),
                row([button(env.t("page.reauthorize"))
                    .primary()
                    .on(Act::StartReauth(active.email.clone()))])
                .wrap()
                .into(),
            ])
            .card()
            .into(),
        );
    } else if let Some(err) = rt.and_then(|r| r.error.as_ref()) {
        children.push(
            column([
                Node::from(text(err.render(env)).tone(Tone::Danger)),
                row([button(env.t("page.retry")).on(Act::RefreshAccount(active.email.clone()))])
                    .wrap()
                    .into(),
            ])
            .card()
            .into(),
        );
    } else if !active.enabled {
        children.push(
            column([
                Node::from(text(env.t("accounts.statusPaused")).dim()),
                row([button(env.t("page.resume"))
                    .primary()
                    .on(Act::ToggleAccount(active.email.clone()))])
                .wrap()
                .into(),
            ])
            .card()
            .into(),
        );
    }

    let items = rt.map_or(&[][..], |r| r.items.as_slice());
    let syncing = rt.is_some_and(|r| r.syncing);
    let otp_on = mail.otp_enabled(env);

    let rows = items.iter().map(|item| {
        let subj = display_subject(&item.subject, env);
        let snd = display_sender(&item.sender, env);
        let title_span = if item.unread {
            Span::new(subj).bold()
        } else {
            Span::new(subj)
        };
        let mut r = fuyu_plugin::view::Row {
            id: item.id.clone(),
            title: vec![title_span],
            ..fuyu_plugin::view::Row::default()
        }
        .on(Act::OpenMail(item.id.clone()))
        .meta(text(snd).dim());

        if let Some(at_ms) = item.received_at_ms.and_then(|ms| u64::try_from(ms).ok()) {
            r = r.meta(time_text(Clock::Ago(at_ms)).tone(Tone::Dim));
        }
        if item.unread {
            r = r.trail(Badge::of(BadgeKind::Dot).tone(Tone::Accent));
        }
        if otp_on
            && let Some(ref code) = item.otp
        {
            r = r.button(
                button(env.tf("reader.copyCode", &[("code", code)]))
                    .ghost()
                    .icon("key")
                    .on(Act::CopyOtp(code.clone())),
            );
        }

        let mut row_menu_items = vec![
            menu_item("reply", env.t("reader.reply"))
                .icon("reply")
                .on(Act::ReplyToItem(item.id.clone())),
        ];
        if item.unread {
            row_menu_items.push(
                menu_item("mark-read", env.t("reader.markRead"))
                    .icon("check")
                    .on(Act::MarkItemRead(item.id.clone())),
            );
        }
        if otp_on
            && let Some(ref code) = item.otp
        {
            row_menu_items.push(
                menu_item(
                    "copy-code",
                    env.tf("reader.copyCode", &[("code", code)]),
                )
                .icon("key")
                .on(Act::CopyOtp(code.clone())),
            );
        }
        row_menu_items.push(
            menu_item("open-web", env.t("page.openWeb"))
                .icon("external-link")
                .on(Act::OpenWebmail),
        );

        r.menu(menu(env.t("page.more"), row_menu_items))
    });

    let empty_node = if syncing {
        empty(env.t("page.syncing")).kind(EmptyKind::Loading)
    } else {
        empty(env.t("page.empty"))
    };

    children.push(
        List::of("mail-inbox", rows)
            .name(env.t("page.inbox"))
            .empty(empty_node)
            .into(),
    );

    column(children).padded().into()
}

fn render_inbox_toolbar(mail: &Mail, active: &SavedAccount, env: &Env) -> Node {
    let rt = mail.runtime_of(&active.email);
    let syncing = rt.is_some_and(|r| r.syncing);
    let unread = rt.and_then(|r| r.unread_count).unwrap_or(0);

    let mut bar: Vec<Node> = Vec::new();
    if syncing {
        bar.push(text(env.t("page.syncing")).dim().grow().into());
    } else if unread > 0 {
        bar.push(
            text(env.tf("page.unread", &[("count", &unread)]))
                .bold()
                .grow()
                .into(),
        );
    } else if let Some(synced_ms) = rt.and_then(|r| r.last_synced_at) {
        bar.push(
            row([
                Node::from(text(env.t("page.syncedAgo")).dim()),
                time_text(Clock::Ago(synced_ms)).tone(Tone::Dim).into(),
            ])
            .grow()
            .wrap()
            .into(),
        );
    } else {
        bar.push(text(env.t("page.inbox")).dim().grow().into());
    }

    bar.push(
        button(env.t("page.compose"))
            .ghost()
            .icon("edit")
            .on(Act::OpenCompose)
            .into(),
    );
    bar.push(
        Button::icon_only("refresh-cw", env.t("page.refresh"))
            .busy(syncing)
            .disabled(!active.enabled)
            .on(Act::RefreshAccount(active.email.clone()))
            .into(),
    );

    let toggle_label = if active.enabled {
        env.t("page.pause")
    } else {
        env.t("page.resume")
    };
    let more_menu = menu(
        env.t("page.more"),
        [
            menu_item("mark-all-read", env.t("page.markAllRead"))
                .icon("check")
                .disabled(!active.enabled || unread == 0)
                .on(Act::MarkAllRead),
            menu_item("toggle-pause", toggle_label).on(Act::ToggleAccount(active.email.clone())),
            menu_item("reauthorize", env.t("page.reauthorize"))
                .on(Act::StartReauth(active.email.clone())),
            menu_item("open-web", env.t("page.openWeb"))
                .icon("external-link")
                .on(Act::OpenWebmail),
            menu_item("manage-accounts", env.t("page.manage"))
                .icon("settings")
                .on(Act::OpenAccountsView),
        ],
    );
    bar.push(more_menu.into());

    row(bar).wrap().into()
}

fn render_reader(mail: &Mail, reader: &ReaderState, env: &Env) -> Node {
    let mut children: Vec<Node> = Vec::new();

    let mut top_bar: Vec<Node> = vec![
        button(env.t("reader.back"))
            .icon("arrow-left")
            .ghost()
            .on(Act::CloseReader)
            .into(),
    ];
    if reader.unread {
        top_bar.push(
            button(env.t("reader.markRead"))
                .icon("check")
                .ghost()
                .on(Act::MarkReaderRead)
                .into(),
        );
    }
    top_bar.push(
        button(env.t("reader.reply"))
            .icon("reply")
            .ghost()
            .busy(reader.reply_loading)
            .on(Act::StartReply)
            .into(),
    );
    if reader.loaded.is_some() {
        let copy_label = if reader.copied {
            env.t("reader.copied")
        } else {
            env.t("reader.copyBody")
        };
        top_bar.push(
            button(copy_label)
                .icon("copy")
                .ghost()
                .on(Act::CopyReaderBody)
                .into(),
        );
    }
    top_bar.push(
        Button::icon_only("external-link", env.t("page.openWeb"))
            .on(Act::OpenWebmail)
            .into(),
    );
    children.push(row(top_bar).wrap().into());

    let mut header_block: Vec<Node> = vec![
        text(display_subject(&reader.subject, env)).bold().into(),
        text(display_sender(&reader.sender, env)).dim().into(),
    ];
    if let Some(ms) = reader.received_at_ms.and_then(|v| u64::try_from(v).ok()) {
        header_block.push(time_text(Clock::Ago(ms)).tone(Tone::Dim).into());
    }
    children.push(column(header_block).card().into());

    if let Some(ref action_err) = reader.action_error {
        children.push(text(action_err.render(env)).tone(Tone::Danger).into());
    }
    if let Some(ref saved_msg) = reader.saved_notice {
        children.push(text(saved_msg).tone(Tone::Good).into());
    }

    if mail.otp_enabled(env)
        && let Some(ref code) = reader.otp
    {
        children.push(
            row([
                Node::from(badge(env.t("reader.codeLabel")).tone(Tone::Accent)),
                text(code).bold().grow().into(),
                button(env.tf("reader.copyCode", &[("code", code)]))
                    .primary()
                    .icon("key")
                    .on(Act::CopyOtp(code.clone()))
                    .into(),
            ])
            .card()
            .wrap()
            .into(),
        );
    }

    if reader.loading {
        children.push(
            empty(env.t("reader.loading"))
                .kind(EmptyKind::Loading)
                .into(),
        );
        return column(children).padded().into();
    }

    if let Some(ref err) = reader.error {
        let can_open_web = matches!(
            err.code_key(),
            "error.bodyOver" | "error.noText" | "error.bodyDecode"
        );
        let action_btn = if can_open_web {
            button(env.t("page.openWeb"))
                .primary()
                .on(Act::OpenWebmail)
        } else {
            button(env.t("page.retry")).on(Act::RetryReaderBody)
        };
        children.push(
            empty(err.render(env))
                .kind(EmptyKind::Failed)
                .action(action_btn)
                .into(),
        );
        return column(children).padded().into();
    }

    let Some(ref loaded) = reader.loaded else {
        return column(children).padded().into();
    };

    if loaded.body.remote_image_count > 0 {
        if reader.allow_remote_images {
            children.push(
                row([button(env.t("reader.blockRemote"))
                    .ghost()
                    .on(Act::SetReaderRemoteImages(false))])
                .wrap()
                .into(),
            );
        } else {
            children.push(
                row([
                    Node::from(
                        text(env.tf(
                            "reader.remoteBlocked",
                            &[("count", &loaded.body.remote_image_count)],
                        ))
                        .dim()
                        .grow(),
                    ),
                    button(env.t("reader.loadRemote"))
                        .on(Act::SetReaderRemoteImages(true))
                        .into(),
                ])
                .card()
                .wrap()
                .into(),
            );
        }
    }

    if loaded.body.inline_image_count > 0 {
        children.push(
            text(env.tf(
                "reader.inlineImages",
                &[("count", &loaded.body.inline_image_count)],
            ))
            .dim()
            .into(),
        );
    }

    if loaded.body.markdown.trim().is_empty() && loaded.body.tables.is_empty() {
        children.push(text(env.t("reader.emptyText")).dim().into());
    } else {
        if !loaded.body.markdown.trim().is_empty() {
            children.push(markdown(&loaded.body.markdown).into());
        }
        for (t_idx, dt) in loaded.body.tables.iter().enumerate() {
            let cols = dt
                .headers
                .iter()
                .enumerate()
                .map(|(c_idx, title)| table_column(format!("c{c_idx}"), title));
            let t_rows = dt
                .rows
                .iter()
                .enumerate()
                .take(40)
                .map(|(r_idx, cells)| table_row(format!("r{r_idx}"), cells.iter().cloned()));
            children.push(
                table(format!("mail-table-{t_idx}"), cols)
                    .name(env.t("page.title"))
                    .rows(t_rows)
                    .into(),
            );
        }
    }

    if !loaded.body.links.is_empty() {
        let link_rows = loaded.body.links.iter().enumerate().map(|(idx, link)| {
            row_item(format!("lnk:{idx}"), &link.label)
                .lead(icon("external-link"))
                .meta(text(&link.url).dim())
                .on(Act::OpenUrl(link.url.clone()))
                .button(
                    button(env.t("reader.openLink"))
                        .ghost()
                        .on(Act::OpenUrl(link.url.clone())),
                )
                .button(
                    button(env.t("reader.copyLink"))
                        .ghost()
                        .on(Act::CopyText(link.url.clone())),
                )
        });
        children.push(
            column([List::of("mail-links", link_rows).name(env.t("reader.links"))])
                .title(env.t("reader.links"))
                .into(),
        );
    }

    if !loaded.attachments.is_empty() {
        let count = loaded.attachments.len();
        let att_rows = loaded.attachments.iter().map(|att| {
            let saving = reader.saving_parts.contains(&att.part);
            let saved = reader.saved_parts.contains(&att.part);
            let btn_label = if saving {
                env.t("reader.savingAttachment")
            } else if saved {
                env.t("reader.savedAttachment")
            } else {
                env.t("reader.saveAttachment")
            };
            row_item(format!("att:{}", att.part), &att.name)
                .lead(icon("paperclip"))
                .meta(text(format_bytes(att.size_bytes)).dim())
                .button(
                    button(btn_label)
                        .busy(saving)
                        .on(Act::SaveAttachment(att.part.clone())),
                )
        });
        children.push(
            column([
                List::of("mail-attachments", att_rows)
                    .name(env.tf("reader.attachments", &[("count", &count)])),
            ])
            .title(env.tf("reader.attachments", &[("count", &count)]))
            .into(),
        );
    }

    children.push(text(env.t("reader.notice")).dim().into());
    column(children).padded().into()
}

fn render_compose(compose: &ComposeForm, env: &Env) -> Node {
    let heading = if compose.is_reply {
        env.t("compose.replyTitle")
    } else {
        env.t("compose.title")
    };
    let send_label = if compose.sending {
        env.t("compose.sending")
    } else {
        env.t("compose.send")
    };

    let mut children: Vec<Node> = vec![
        row([
            Node::from(text(heading).bold().grow()),
            button(env.t("compose.cancel"))
                .ghost()
                .disabled(compose.sending)
                .on(Act::CancelCompose)
                .into(),
            button(send_label)
                .primary()
                .busy(compose.sending)
                .shortcut("Ctrl+Enter")
                .on(Act::SubmitCompose)
                .into(),
        ])
        .wrap()
        .into(),
        text(env.tf("compose.from", &[("email", &compose.from)]))
            .dim()
            .into(),
    ];

    if let Some(err_key) = compose.error_key {
        let msg = match &compose.error_arg {
            Some(addr) if err_key == "error.recipient" => {
                env.tf("error.recipient", &[("address", addr)])
            }
            _ => env.t(err_key).to_owned(),
        };
        children.push(text(msg).tone(Tone::Danger).into());
    }

    children.push(
        input("compose-to", env.t("compose.to"))
            .placeholder(env.t("compose.toPlaceholder"))
            .value(&compose.to)
            .on(Act::EditComposeTo)
            .into(),
    );
    children.push(
        input("compose-cc", env.t("compose.cc"))
            .placeholder(env.t("compose.ccPlaceholder"))
            .value(&compose.cc)
            .on(Act::EditComposeCc)
            .into(),
    );
    children.push(
        input("compose-subject", env.t("compose.subject"))
            .placeholder(env.t("compose.subjectPlaceholder"))
            .value(&compose.subject)
            .on(Act::EditComposeSubject)
            .into(),
    );
    children.push(
        textarea("compose-body", env.t("compose.body"))
            .placeholder(env.t("compose.bodyPlaceholder"))
            .value(&compose.body)
            .lines(5, 10)
            .on(Act::EditComposeBody)
            .submit(Act::SubmitCompose)
            .into(),
    );

    column(children).padded().into()
}
