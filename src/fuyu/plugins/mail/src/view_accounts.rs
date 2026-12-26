use fuyu_plugin::Env;
use fuyu_plugin::view::{
    InputKind, List, Node, Tone, badge, button, column, icon, input, row, row_item, text,
};

use crate::address::{MAX_ACCOUNTS, PRESET_DOMAINS, has_qq_help, imap_host};
use crate::{AccountStatus, Act, Mail};

pub fn status_label(status: AccountStatus, env: &Env) -> (&str, Tone) {
    match status {
        AccountStatus::Disconnected => (env.t("accounts.statusDisconnected"), Tone::Dim),
        AccountStatus::Connecting => (env.t("accounts.statusConnecting"), Tone::Accent),
        AccountStatus::Connected => (env.t("accounts.statusConnected"), Tone::Good),
        AccountStatus::Paused => (env.t("accounts.statusPaused"), Tone::Dim),
        AccountStatus::AuthRequired => (env.t("accounts.statusAuthRequired"), Tone::Warn),
        AccountStatus::Error => (env.t("accounts.statusError"), Tone::Danger),
    }
}

pub fn render_accounts(mail: &Mail, env: &Env, in_island: bool, is_onboarding: bool) -> Node {
    let mut root: Vec<Node> = Vec::new();

    if in_island && !mail.accounts.is_empty() {
        root.push(
            row([button(env.t("accounts.back"))
                .icon("arrow-left")
                .ghost()
                .on(Act::BackToInbox)])
            .wrap()
            .into(),
        );
    }

    if is_onboarding {
        root.push(text(env.t("accounts.onboardingHint")).dim().into());
    }

    if !mail.accounts.is_empty() {
        let mut account_rows = Vec::with_capacity(mail.accounts.len());
        for acc in &mail.accounts {
            let rt = mail.runtime_of(&acc.email);
            let status = mail.effective_status(acc);
            let (st_text, st_tone) = status_label(status, env);
            let host_display = if acc.imap_host == imap_host(&acc.email) {
                format!("{} ({})", acc.imap_host, env.t("accounts.defaultHost"))
            } else {
                acc.imap_host.clone()
            };

            let mut item = row_item(format!("acc:{}", acc.email), &acc.email)
                .lead(icon("mail").tone(st_tone))
                .meta(badge(st_text).tone(st_tone))
                .meta(text(host_display).dim());

            if let Some(unread) = rt.and_then(|r| r.unread_count).filter(|&n| n > 0) {
                item = item.meta(badge(env.tf("page.unread", &[("count", &unread)])));
            }
            if let Some(err) = rt.and_then(|r| r.error.as_ref()) {
                item = item.extra(text(err.render(env)).tone(Tone::Danger));
            }

            if status == AccountStatus::AuthRequired {
                item = item.button(
                    button(env.t("page.reauthorize"))
                        .primary()
                        .on(Act::StartReauth(acc.email.clone())),
                );
            } else if status == AccountStatus::Error {
                item = item.button(
                    button(env.t("page.retry")).on(Act::RefreshAccount(acc.email.clone())),
                );
            }

            let toggle_label = if acc.enabled {
                env.t("page.pause")
            } else {
                env.t("page.resume")
            };
            item = item
                .button(button(toggle_label).ghost().on(Act::ToggleAccount(acc.email.clone())))
                .button(
                    button(env.t("accounts.disconnect"))
                        .danger()
                        .ghost()
                        .confirm(env.t("accounts.confirmDisconnect"))
                        .on(Act::DisconnectAccount(acc.email.clone())),
                );
            account_rows.push(item);
        }
        root.push(
            List::of("mail-accounts", account_rows)
                .name(env.t("accounts.title"))
                .into(),
        );
    }

    let can_show_form = mail.form.reauth_email.is_some() || mail.accounts.len() < MAX_ACCOUNTS;
    if can_show_form {
        let heading = match &mail.form.reauth_email {
            Some(email) => env.tf("accounts.sectionReauth", &[("email", email)]),
            None => env.t("accounts.sectionAdd").to_owned(),
        };
        let mut form_children: Vec<Node> = Vec::new();

        if let Some(ref err) = mail.form.error {
            form_children.push(text(err.render(env)).tone(Tone::Danger).into());
        }

        if mail.form.reauth_email.is_none() {
            form_children.push(
                input("account-email", env.t("accounts.email"))
                    .placeholder(env.t("accounts.emailPlaceholder"))
                    .value(&mail.form.email)
                    .on(Act::EditAccountEmail)
                    .submit(Act::SubmitConnect)
                    .into(),
            );
            let presets = PRESET_DOMAINS.iter().map(|&domain| {
                button(domain)
                    .ghost()
                    .on(Act::PickDomainPreset(domain.to_owned()))
            });
            form_children.push(row(presets).wrap().into());
        }

        form_children.push(
            input("account-code", env.t("accounts.code"))
                .kind(InputKind::Password)
                .placeholder(env.t("accounts.codePlaceholder"))
                .value(&mail.form.code)
                .on(Act::EditAccountCode)
                .submit(Act::SubmitConnect)
                .into(),
        );

        form_children.push(
            input("account-host", env.t("accounts.host"))
                .placeholder(env.t("accounts.hostPlaceholder"))
                .value(&mail.form.host)
                .on(Act::EditAccountHost)
                .submit(Act::SubmitConnect)
                .into(),
        );

        let connect_label = if mail.form.connecting {
            env.t("accounts.connecting")
        } else {
            env.t("accounts.connect")
        };
        let mut actions: Vec<Node> = vec![
            button(connect_label)
                .primary()
                .busy(mail.form.connecting)
                .on(Act::SubmitConnect)
                .into(),
        ];
        if mail.form.reauth_email.is_some() {
            actions.push(
                button(env.t("accounts.cancelReauth"))
                    .ghost()
                    .on(Act::CancelReauth)
                    .into(),
            );
        }
        let check_email = mail
            .form
            .reauth_email
            .as_deref()
            .unwrap_or(&mail.form.email);
        if has_qq_help(check_email) {
            actions.push(
                button(env.t("accounts.help"))
                    .ghost()
                    .icon("external-link")
                    .on(Act::OpenQqHelp)
                    .into(),
            );
        }
        form_children.push(row(actions).wrap().into());

        root.push(column(form_children).card().title(heading).into());
    }

    column(root).padded().into()
}
