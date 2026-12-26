use fuyu_plugin::Env;
use fuyu_plugin::view::{
    Align, Control, Field, InputKind, Node, Opt, Section, Size, Stack, Tone, badge, button, choice,
    column, form, input, row, text, toggle,
};

use crate::{
    Act, CryptoPanel, Sync,
    categories::{OPTIONAL_GROUPS, SyncCategory},
    config::{CategoryState, EncryptionState, SyncBackendKind},
};

fn wrapped_row<N: Into<Node>>(children: impl IntoIterator<Item = N>) -> Stack {
    row(children).wrap()
}

pub fn render_backend_section(plugin: &Sync, env: &Env) -> Node {
    let selected = match plugin.screen.draft_backend {
        SyncBackendKind::Folder | SyncBackendKind::Off => "folder",
        SyncBackendKind::Webdav => "webdav",
        SyncBackendKind::Lan => "lan",
    };
    let picker = choice(
        env.t("syncBackend.method"),
        [
            Opt::new("folder", env.t("syncBackend.folder")),
            Opt::new("webdav", env.t("syncBackend.webdav")),
            Opt::new("lan", env.t("syncBackend.lan")),
        ],
    )
    .pick(selected)
    .on(Act::PickBackendTab);

    let mut box_col = column([
        Node::from(text(env.t("syncBackend.group")).bold()),
        Node::from(text(env.t("syncBackend.hint")).dim().size(Size::Xs)),
        Node::from(picker),
    ])
    .card()
    .gap(Size::S);

    match selected {
        "folder" => {
            let current_folder = plugin
                .screen
                .draft_folder
                .clone()
                .or_else(|| plugin.status.folder.clone())
                .unwrap_or_default();
            let path_field = Field::new(
                "folderPath",
                env.t("syncBackend.folderLabel"),
                Control::Path {
                    value: current_folder,
                    folder: true,
                },
            );
            box_col = box_col.push(
                form([Section {
                    rows: vec![path_field],
                    ..Section::default()
                }])
                .on(Act::BackendForm),
            );
            if let Some(active_folder) = plugin
                .status
                .folder
                .as_deref()
                .filter(|_| plugin.status.backend == SyncBackendKind::Folder)
            {
                box_col = box_col.push(
                    text(env.tf("syncBackend.folderCurrent", &[("path", &active_folder)]))
                        .dim()
                        .size(Size::Xs),
                );
                box_col = box_col.push(
                    wrapped_row([
                        button(env.t("syncBackend.reveal")).on(Act::RevealFolder),
                        button(env.t("syncBackend.stop"))
                            .danger()
                            .confirm(env.t("syncBackend.stopConfirm"))
                            .on(Act::StopSync),
                    ])
                    .gap(Size::S),
                );
            }
        }
        "webdav" => {
            let has_saved_pw = plugin
                .status
                .webdav
                .as_ref()
                .is_some_and(|w| w.has_password);
            let kept = has_saved_pw || !plugin.screen.draft_webdav_pass.is_empty();
            let pw_placeholder = if kept {
                env.t("syncWebdav.passwordKeptPlaceholder")
            } else {
                env.t("syncWebdav.passwordPlaceholder")
            };
            let mut url_field = Field::new(
                "webdavUrl",
                env.t("syncWebdav.url"),
                Control::Text {
                    value: plugin.screen.draft_webdav_url.clone(),
                    placeholder: env.t("syncWebdav.urlPlaceholder").into(),
                },
            );
            url_field.help = env.t("syncWebdav.urlHelp").into();
            let user_field = Field::new(
                "webdavUser",
                env.t("syncWebdav.username"),
                Control::Text {
                    value: plugin.screen.draft_webdav_user.clone(),
                    placeholder: env.t("syncWebdav.usernamePlaceholder").into(),
                },
            );
            let pass_field = Field::new(
                "webdavPassword",
                env.t("syncWebdav.password"),
                Control::Secret {
                    kept,
                    placeholder: pw_placeholder.into(),
                },
            );
            box_col = box_col.push(
                form([Section {
                    rows: vec![url_field, user_field, pass_field],
                    ..Section::default()
                }])
                .on(Act::BackendForm),
            );
            if plugin
                .screen
                .draft_webdav_url
                .trim()
                .to_ascii_lowercase()
                .starts_with("http://")
            {
                box_col = box_col.push(
                    text(env.t("syncWebdav.httpWarn"))
                        .tone(Tone::Warn)
                        .size(Size::Xs),
                );
            }
            let pw_status = if has_saved_pw {
                env.t("syncWebdav.passwordKept")
            } else {
                env.t("syncWebdav.passwordMissing")
            };
            box_col = box_col.push(text(pw_status).dim().size(Size::Xs));

            let test_label = if plugin.screen.testing_webdav {
                env.t("syncWebdav.testing")
            } else {
                env.t("syncWebdav.test")
            };
            let mut btns = vec![
                button(test_label)
                    .busy(plugin.screen.testing_webdav)
                    .disabled(plugin.screen.busy || plugin.screen.testing_webdav)
                    .on(Act::TestWebdav),
                button(env.t("syncWebdav.save"))
                    .primary()
                    .disabled(plugin.screen.busy)
                    .on(Act::SaveWebdav),
            ];
            if plugin.status.backend == SyncBackendKind::Webdav || has_saved_pw {
                btns.push(
                    button(env.t("syncWebdav.forget"))
                        .danger()
                        .confirm(env.t("syncWebdav.forgetConfirm"))
                        .on(Act::ForgetWebdav),
                );
            }
            box_col = box_col.push(wrapped_row(btns).gap(Size::S));
        }
        _ => {
            box_col = box_col.push(text(env.t("syncBackend.lanPending")).dim().size(Size::S));
            if plugin.status.lan_peers_count > 0 {
                box_col = box_col.push(
                    text(env.tf(
                        "syncBackend.lanPeersKept",
                        &[("count", &plugin.status.lan_peers_count)],
                    ))
                    .size(Size::Xs)
                    .tone(Tone::Good),
                );
            }
        }
    }

    box_col.into()
}

fn render_crypto_panel(plugin: &Sync, panel: CryptoPanel, env: &Env) -> Node {
    let cancel_btn = button(env.t("syncCrypto.cancel"))
        .ghost()
        .on(Act::OpenCryptoPanel(CryptoPanel::None));
    match panel {
        CryptoPanel::None => column(std::iter::empty::<Node>()).into(),
        CryptoPanel::Enable => column([
            Node::from(text(env.t("syncCrypto.warnLost")).tone(Tone::Warn).size(Size::Xs)),
            Node::from(
                input("crypto-pass", env.t("syncCrypto.passphrase"))
                    .kind(InputKind::Password)
                    .placeholder(env.t("syncCrypto.passphrasePlaceholder"))
                    .value(&plugin.screen.crypto_pass)
                    .on(Act::DraftCryptoPass),
            ),
            Node::from(
                input("crypto-confirm", env.t("syncCrypto.confirmPassphrase"))
                    .kind(InputKind::Password)
                    .placeholder(env.t("syncCrypto.confirmPlaceholder"))
                    .value(&plugin.screen.crypto_confirm)
                    .on(Act::DraftCryptoConfirm)
                    .submit(Act::SubmitEnableCrypto),
            ),
            Node::from(
                wrapped_row([
                    button(env.t("syncCrypto.enableSubmit"))
                        .primary()
                        .busy(plugin.screen.busy)
                        .disabled(plugin.screen.busy)
                        .on(Act::SubmitEnableCrypto),
                    cancel_btn,
                ])
                .gap(Size::S),
            ),
        ])
        .gap(Size::S)
        .into(),
        CryptoPanel::Change => column([
            Node::from(
                input("crypto-current", env.t("syncCrypto.currentSecret"))
                    .kind(InputKind::Password)
                    .placeholder(env.t("syncCrypto.unlockPlaceholder"))
                    .value(&plugin.screen.crypto_current)
                    .on(Act::DraftCryptoCurrent),
            ),
            Node::from(
                input("crypto-pass", env.t("syncCrypto.newPassphrase"))
                    .kind(InputKind::Password)
                    .placeholder(env.t("syncCrypto.passphrasePlaceholder"))
                    .value(&plugin.screen.crypto_pass)
                    .on(Act::DraftCryptoPass),
            ),
            Node::from(
                input("crypto-confirm", env.t("syncCrypto.confirmPassphrase"))
                    .kind(InputKind::Password)
                    .placeholder(env.t("syncCrypto.confirmPlaceholder"))
                    .value(&plugin.screen.crypto_confirm)
                    .on(Act::DraftCryptoConfirm)
                    .submit(Act::SubmitChangePassphrase),
            ),
            Node::from(
                wrapped_row([
                    button(env.t("syncCrypto.changeSubmit"))
                        .primary()
                        .busy(plugin.screen.busy)
                        .disabled(plugin.screen.busy)
                        .on(Act::SubmitChangePassphrase),
                    cancel_btn,
                ])
                .gap(Size::S),
            ),
        ])
        .gap(Size::S)
        .into(),
        CryptoPanel::Disable => column([
            Node::from(text(env.t("syncCrypto.disableWarn")).tone(Tone::Warn).size(Size::Xs)),
            Node::from(
                input("crypto-current", env.t("syncCrypto.currentSecret"))
                    .kind(InputKind::Password)
                    .placeholder(env.t("syncCrypto.unlockPlaceholder"))
                    .value(&plugin.screen.crypto_current)
                    .on(Act::DraftCryptoCurrent)
                    .submit(Act::SubmitDisableCrypto),
            ),
            Node::from(
                wrapped_row([
                    button(env.t("syncCrypto.disableSubmit"))
                        .danger()
                        .busy(plugin.screen.busy)
                        .disabled(plugin.screen.busy)
                        .on(Act::SubmitDisableCrypto),
                    cancel_btn,
                ])
                .gap(Size::S),
            ),
        ])
        .gap(Size::S)
        .into(),
        CryptoPanel::Reset => column([
            Node::from(text(env.t("syncCrypto.resetWarn")).tone(Tone::Danger).size(Size::Xs)),
            Node::from(
                input("crypto-pass", env.t("syncCrypto.resetPassphrase"))
                    .kind(InputKind::Password)
                    .placeholder(env.t("syncCrypto.passphrasePlaceholder"))
                    .value(&plugin.screen.crypto_pass)
                    .on(Act::DraftCryptoPass)
                    .submit(Act::SubmitResetRemote),
            ),
            Node::from(
                wrapped_row([
                    button(env.t("syncCrypto.resetSubmit"))
                        .danger()
                        .busy(plugin.screen.busy)
                        .disabled(plugin.screen.busy)
                        .on(Act::SubmitResetRemote),
                    cancel_btn,
                ])
                .gap(Size::S),
            ),
        ])
        .gap(Size::S)
        .into(),
    }
}

pub fn render_encryption_section(plugin: &Sync, env: &Env) -> Node {
    let state_label = match plugin.status.encryption.state {
        EncryptionState::Off => env.t("syncCrypto.stateOff"),
        EncryptionState::Unlocked => env.t("syncCrypto.stateUnlocked"),
        EncryptionState::Locked => env.t("syncCrypto.stateLocked"),
    };
    let local_key_line = if plugin.status.encryption.has_local_key {
        env.t("syncCrypto.localKeyKept")
    } else {
        env.t("syncCrypto.localKeyNone")
    };

    let mut sec = column([
        Node::from(
            wrapped_row([
                Node::from(text(env.t("syncCrypto.group")).bold().grow()),
                Node::from(badge(state_label)),
            ])
            .gap(Size::S)
            .align(Align::Center),
        ),
        Node::from(text(env.t("syncCrypto.hint")).dim().size(Size::Xs)),
        Node::from(text(local_key_line).dim().size(Size::Xs)),
    ])
    .card()
    .gap(Size::S);

    if let Some(id) = &plugin.status.encryption.key_id {
        sec = sec.push(text(env.tf("syncCrypto.keyId", &[("id", id)])).dim().size(Size::Xs));
    }

    if matches!(
        plugin.status.backend,
        SyncBackendKind::Off | SyncBackendKind::Lan
    ) {
        return sec
            .push(text(env.t("syncCrypto.needBackend")).dim().size(Size::S))
            .into();
    }

    match plugin.status.encryption.state {
        EncryptionState::Off => {
            sec = sec.push(
                wrapped_row([
                    button(env.t("syncCrypto.openEnable"))
                        .on(Act::OpenCryptoPanel(CryptoPanel::Enable)),
                    button(env.t("syncCrypto.openReset"))
                        .ghost()
                        .on(Act::OpenCryptoPanel(CryptoPanel::Reset)),
                ])
                .gap(Size::S),
            );
        }
        EncryptionState::Unlocked => {
            sec = sec.push(text(env.t("syncCrypto.recoveryHint")).dim().size(Size::Xs));
            sec = sec.push(
                wrapped_row([
                    button(env.t("syncCrypto.copyRecovery")).on(Act::CopyRecovery),
                    button(env.t("syncCrypto.saveRecovery")).on(Act::SaveRecovery),
                ])
                .gap(Size::S),
            );
            sec = sec.push(
                wrapped_row([
                    button(env.t("syncCrypto.openChange"))
                        .on(Act::OpenCryptoPanel(CryptoPanel::Change)),
                    button(env.t("syncCrypto.openDisable"))
                        .on(Act::OpenCryptoPanel(CryptoPanel::Disable)),
                    button(env.t("syncCrypto.openReset"))
                        .ghost()
                        .on(Act::OpenCryptoPanel(CryptoPanel::Reset)),
                ])
                .gap(Size::S),
            );
        }
        EncryptionState::Locked => {
            sec = sec.push(
                wrapped_row([button(env.t("syncCrypto.openReset"))
                    .ghost()
                    .on(Act::OpenCryptoPanel(CryptoPanel::Reset))])
                .gap(Size::S),
            );
        }
    }

    if plugin.screen.crypto_panel != CryptoPanel::None {
        sec = sec.push(render_crypto_panel(plugin, plugin.screen.crypto_panel, env));
    }

    sec.into()
}

fn cat_state_text<'a>(state: CategoryState, env: &'a Env) -> &'a str {
    match state {
        CategoryState::Off => env.t("syncCats.stateOff"),
        CategoryState::Waiting => env.t("syncCats.stateWaiting"),
        CategoryState::Ok => env.t("syncCats.stateOk"),
        CategoryState::NotReady => env.t("syncCats.stateNotReady"),
        CategoryState::NewerVersion => env.t("syncCats.stateNewer"),
        CategoryState::NeedsConfirm => env.t("syncCats.stateConfirm"),
        CategoryState::Error => env.t("syncCats.stateError"),
    }
}

pub fn render_categories_section(plugin: &Sync, env: &Env) -> Node {
    let mut col = column([
        Node::from(text(env.t("syncCats.group")).bold()),
        Node::from(text(env.t("syncCats.hint")).dim().size(Size::Xs)),
    ])
    .card()
    .gap(Size::S);

    let unlocked = plugin.status.encryption.state == EncryptionState::Unlocked;
    for cat in SyncCategory::ALL {
        let cat_status = plugin.status.categories.iter().find(|c| c.category == cat);
        let state = cat_status.map_or(CategoryState::Off, |c| c.state);
        let is_on = state != CategoryState::Off;
        let state_badge = cat_state_text(state, env);
        let base_help = env.t(cat.help_key());
        let hint = if cat.needs_encryption() && !unlocked {
            format!("{} ({})", env.t("syncCats.needsEncryption"), base_help)
        } else {
            format!("{state_badge} · {base_help}")
        };
        let mut sw = toggle(env.t(cat.text_key()), is_on)
            .hint(hint)
            .on(Act::ToggleCategory(cat));
        if cat.needs_encryption() && !unlocked {
            sw.disabled = true;
        }
        col = col.push(sw);
    }
    col.into()
}

fn optional_group_label<'a>(group: &'a str, env: &'a Env) -> &'a str {
    match group {
        "translationProvider" => env.t("syncOpt.translationProvider"),
        "screenshotCapture" => env.t("syncOpt.screenshotCapture"),
        "agentSoundOutput" => env.t("syncOpt.agentSoundOutput"),
        "agentPushDelivery" => env.t("syncOpt.agentPushDelivery"),
        "qqMail" => env.t("syncOpt.qqMail"),
        "collapsedItems" => env.t("syncOpt.collapsedItems"),
        _ => group,
    }
}

pub fn render_optional_section(plugin: &Sync, env: &Env) -> Node {
    let enabled_count = plugin.status.optional_groups.len();
    let title = format!(
        "{} ({})",
        env.t("syncOpt.group"),
        env.tf(
            "syncOpt.summary",
            &[("on", &enabled_count), ("total", &OPTIONAL_GROUPS.len())],
        )
    );
    let mut col = column(std::iter::empty::<Node>())
        .card()
        .gap(Size::S)
        .title(title)
        .foldable("optional-groups", false);
    for group in OPTIONAL_GROUPS {
        let on = plugin.status.optional_groups.iter().any(|g| g == group);
        col = col.push(
            toggle(optional_group_label(group, env), on)
                .on(Act::ToggleOptionalGroup(group.to_owned())),
        );
    }
    col.into()
}
