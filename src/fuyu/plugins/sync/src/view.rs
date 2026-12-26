use fuyu_plugin::api::Point;
use fuyu_plugin::view::{
    Align, Badge, Banner, Button, Clock as ViewClock, EmptyKind, IconSource, InputKind, Level,
    Node, Row, SendWhen, Size, Stack, Tone, Trail, badge, button, column, empty, icon, input, list,
    row, row_item, text, time_text,
};
use fuyu_plugin::{Env, Surface};

use crate::{
    Act, BAR_ID, CONFIRM_BANNER, CryptoPanel, DEVICES_LIST, LOCKED_BANNER, NoticeKind,
    SETTINGS_PAGE, Sync,
    config::{
        ConfirmReason, EncryptionState, ErrorInfo, SyncBackendKind, SyncConfirm, SyncDevice,
        SyncPhase,
    },
    settings_view::{
        render_backend_section, render_categories_section, render_encryption_section,
    },
};

fn wrapped_row<N: Into<Node>>(children: impl IntoIterator<Item = N>) -> Stack {
    row(children).wrap()
}

pub fn format_error(err: &ErrorInfo, env: &Env) -> String {
    match err {
        ErrorInfo::ConfigUnreadable => env.t("syncErr.configUnreadable").into(),
        ErrorInfo::ConfigDamaged => env.t("syncErr.configDamaged").into(),
        ErrorInfo::LanPeersUnreadable => env.t("syncErr.lanPeersUnreadable").into(),
        ErrorInfo::LanPeersDamaged => env.t("syncErr.lanPeersDamaged").into(),
        ErrorInfo::DeviceUnreadable => env.t("syncErr.deviceUnreadable").into(),
        ErrorInfo::FolderMissing { path } => env.tf("syncErr.folderMissing", &[("path", path)]),
        ErrorInfo::BadFolder => env.t("syncErr.badFolder").into(),
        ErrorInfo::WebdavUrl => env.t("syncErr.webdavUrl").into(),
        ErrorInfo::WebdavUrlCreds => env.t("syncErr.webdavUrlCreds").into(),
        ErrorInfo::WebdavScheme => env.t("syncErr.webdavScheme").into(),
        ErrorInfo::WebdavNutstoreRoot => env.t("syncErr.webdavNutstoreRoot").into(),
        ErrorInfo::WebdavNeedUser => env.t("syncErr.webdavNeedUser").into(),
        ErrorInfo::WebdavNeedPass => env.t("syncErr.webdavNeedPass").into(),
        ErrorInfo::WebdavAuth => env.t("syncErr.webdavAuth").into(),
        ErrorInfo::WebdavNotFound => env.t("syncErr.webdavNotFound").into(),
        ErrorInfo::WebdavRateLimited => env.t("syncErr.webdavRateLimited").into(),
        ErrorInfo::WebdavInvalidXml => env.t("syncErr.webdavInvalidXml").into(),
        ErrorInfo::WebdavOffline { why } => env.tf("syncErr.webdavOffline", &[("why", why)]),
        ErrorInfo::WebdavStatus { status } => env.tf("syncErr.webdavStatus", &[("status", status)]),
        ErrorInfo::PassphraseShort { min } => env.tf("syncErr.passphraseShort", &[("min", min)]),
        ErrorInfo::PassphraseMismatch => env.t("syncErr.passphraseMismatch").into(),
        ErrorInfo::BadPassphrase => env.t("syncErr.badPassphrase").into(),
        ErrorInfo::AlreadyEncrypted => env.t("syncErr.alreadyEncrypted").into(),
        ErrorInfo::NotEncrypted => env.t("syncErr.notEncrypted").into(),
        ErrorInfo::CryptoInvalidMeta => env.t("syncErr.cryptoInvalidMeta").into(),
        ErrorInfo::CryptoTooCostly => env.t("syncErr.cryptoTooCostly").into(),
        ErrorInfo::CryptoNewer => env.t("syncErr.cryptoNewer").into(),
        ErrorInfo::NeedBackend => env.t("syncErr.needBackend").into(),
        ErrorInfo::NoUnlockedKey => env.t("syncErr.noUnlockedKey").into(),
        ErrorInfo::NoDownloads => env.t("syncErr.noDownloads").into(),
        ErrorInfo::FileTooLarge { path } => env.tf("syncErr.fileTooLarge", &[("path", path)]),
        ErrorInfo::SecretsFailed { why } => env.tf("syncErr.secretsFailed", &[("why", why)]),
        ErrorInfo::IoFailed { why } => env.tf("syncErr.ioFailed", &[("why", why)]),
    }
}

fn format_notice(notice: &NoticeKind, env: &Env) -> String {
    match notice {
        NoticeKind::Synced => env.t("syncNotice.synced").into(),
        NoticeKind::WebdavTested => env.t("syncWebdav.testOk").into(),
        NoticeKind::WebdavSaved => env.t("syncNotice.webdavSaved").into(),
        NoticeKind::FolderSaved(path) => env.tf("syncNotice.folderSaved", &[("path", path)]),
        NoticeKind::Stopped => env.t("syncNotice.stopped").into(),
        NoticeKind::EncEnabled => env.t("syncNotice.encEnabled").into(),
        NoticeKind::EncUnlocked => env.t("syncNotice.encUnlocked").into(),
        NoticeKind::EncChanged => env.t("syncNotice.encChanged").into(),
        NoticeKind::EncDisabled => env.t("syncNotice.encDisabled").into(),
        NoticeKind::RemoteReset => env.t("syncNotice.remoteReset").into(),
        NoticeKind::RecoveryCopied => env.t("syncNotice.recoveryCopied").into(),
        NoticeKind::RecoverySaved(path) => env.tf("syncNotice.recoverySaved", &[("path", path)]),
    }
}

pub fn build_trail(plugin: &Sync, env: &Env) -> Option<Trail> {
    if !env.setting::<bool>("showOnBar") {
        return None;
    }
    match plugin.status.phase {
        SyncPhase::NeedsConfirm => Some(Trail {
            icon: Some(IconSource::Name("alert-triangle".into())),
            text: env.t("syncStatus.barPaused").into(),
            name: env.t("syncPhase.needsConfirmTitle").into(),
            tone: Tone::Warn,
            level: Level::Urgent,
            ..Trail::default()
        }),
        SyncPhase::Locked => Some(Trail {
            icon: Some(IconSource::Name("lock".into())),
            text: env.t("syncStatus.barLocked").into(),
            name: env.t("syncPhase.lockedTitle").into(),
            tone: Tone::Warn,
            level: Level::Active,
            ..Trail::default()
        }),
        SyncPhase::Error | SyncPhase::NewerVersion => Some(Trail {
            icon: Some(IconSource::Name("cloud-off".into())),
            text: env.t("syncStatus.barError").into(),
            name: env.t("syncPhase.errorTitle").into(),
            tone: Tone::Danger,
            level: Level::Active,
            ..Trail::default()
        }),
        _ => None,
    }
}

fn confirm_strings(confirm: &SyncConfirm, env: &Env) -> (String, String, String, Button) {
    match confirm.reason {
        ConfirmReason::ManyDeletions => {
            let cat_name = confirm
                .category
                .map(|c| env.t(c.text_key()))
                .unwrap_or_default();
            (
                env.t("syncConfirm.deletionsTitle").into(),
                env.tf(
                    "syncConfirm.deletionsBody",
                    &[
                        ("category", &cat_name),
                        ("removed", &confirm.removed),
                        ("total", &confirm.total),
                    ],
                ),
                env.t("syncConfirm.deletionsHint").into(),
                button(env.t("syncConfirm.approve"))
                    .primary()
                    .on(Act::ApproveConfirm),
            )
        }
        ConfirmReason::RemoteCleared => (
            env.t("syncConfirm.clearedTitle").into(),
            env.t("syncConfirm.clearedBody").into(),
            env.t("syncConfirm.deletionsHint").into(),
            button(env.t("syncConfirm.approve"))
                .primary()
                .on(Act::ApproveConfirm),
        ),
        ConfirmReason::EncryptionRemoved => (
            env.t("syncConfirm.encRemovedTitle").into(),
            env.t("syncConfirm.encRemovedBody").into(),
            env.t("syncConfirm.encRemovedHint").into(),
            button(env.t("syncConfirm.encRemovedApprove"))
                .danger()
                .on(Act::ApproveConfirm),
        ),
    }
}

pub fn build_confirm_banner(plugin: &Sync, env: &Env) -> Option<Banner> {
    if !env.setting::<bool>("bannerOnProblem")
        || plugin.screen.dismissed_confirm
        || plugin.status.phase != SyncPhase::NeedsConfirm
    {
        return None;
    }
    let confirm = plugin.status.confirm.as_ref()?;
    let (title, body, _, approve_btn) = confirm_strings(confirm, env);
    let stop_btn = button(env.t("syncConfirm.stop")).on(Act::StopSync);
    Some(Banner {
        title,
        body,
        icon: Some(IconSource::Name("alert-triangle".into())),
        tone: Tone::Warn,
        level: Level::Urgent,
        buttons: vec![approve_btn, stop_btn],
        ..Banner::default()
    })
}

pub fn build_locked_banner(plugin: &Sync, env: &Env) -> Option<Banner> {
    if !env.setting::<bool>("bannerOnProblem")
        || plugin.screen.dismissed_locked
        || plugin.status.phase != SyncPhase::Locked
    {
        return None;
    }
    Some(Banner {
        title: env.t("syncPhase.lockedTitle").into(),
        body: env.t("syncPhase.lockedHint").into(),
        icon: Some(IconSource::Name("lock".into())),
        tone: Tone::Warn,
        level: Level::Active,
        buttons: vec![
            button(env.t("syncStatus.openSettings"))
                .primary()
                .on(Act::OpenSettings),
        ],
        ..Banner::default()
    })
}

fn phase_headline(plugin: &Sync, env: &Env) -> (String, String, Tone) {
    if plugin.screen.busy {
        return (
            env.t("syncPhase.syncingTitle").into(),
            env.t("syncPhase.syncingHint").into(),
            Tone::Accent,
        );
    }
    match plugin.status.phase {
        SyncPhase::Off => (
            env.t("syncPhase.offTitle").into(),
            env.t("syncPhase.offHint").into(),
            Tone::Dim,
        ),
        SyncPhase::Idle => (
            env.t("syncPhase.idleTitle").into(),
            env.t("syncPhase.idleHint").into(),
            Tone::Good,
        ),
        SyncPhase::Syncing => (
            env.t("syncPhase.syncingTitle").into(),
            env.t("syncPhase.syncingHint").into(),
            Tone::Accent,
        ),
        SyncPhase::FolderMissing => match plugin.status.backend {
            SyncBackendKind::Webdav => (
                env.t("syncPhase.webdavMissingTitle").into(),
                env.t("syncPhase.webdavMissingHint").into(),
                Tone::Warn,
            ),
            _ => {
                let path = plugin.status.folder.as_deref().unwrap_or("-");
                (
                    env.t("syncPhase.folderMissingTitle").into(),
                    env.tf("syncPhase.folderMissingHint", &[("path", &path)]),
                    Tone::Warn,
                )
            }
        },
        SyncPhase::NeedsConfirm => (
            env.t("syncPhase.needsConfirmTitle").into(),
            env.t("syncPhase.needsConfirmHint").into(),
            Tone::Warn,
        ),
        SyncPhase::NewerVersion => (
            env.t("syncPhase.newerVersionTitle").into(),
            env.t("syncPhase.newerVersionHint").into(),
            Tone::Warn,
        ),
        SyncPhase::Locked => (
            env.t("syncPhase.lockedTitle").into(),
            env.t("syncPhase.lockedHint").into(),
            Tone::Warn,
        ),
        SyncPhase::Error => (
            env.t("syncPhase.errorTitle").into(),
            env.t("syncPhase.errorHint").into(),
            Tone::Danger,
        ),
    }
}

fn encryption_badge(plugin: &Sync, env: &Env) -> Badge {
    if plugin.status.backend == SyncBackendKind::Lan {
        return badge(env.t("syncStatus.lanEncrypted")).tone(Tone::Good);
    }
    match plugin.status.encryption.state {
        EncryptionState::Unlocked => badge(env.t("syncStatus.encrypted")).tone(Tone::Good),
        EncryptionState::Locked => badge(env.t("syncCrypto.stateLocked")).tone(Tone::Warn),
        EncryptionState::Off => badge(env.t("syncStatus.notEncrypted")).tone(Tone::Dim),
    }
}

fn render_status_card(plugin: &Sync, is_settings: bool, env: &Env) -> Node {
    let (title, hint, tone) = phase_headline(plugin, env);
    let mut card = column([
        Node::from(
            wrapped_row([
                Node::from(text(title).bold().tone(tone).grow()),
                Node::from(encryption_badge(plugin, env)),
            ])
            .gap(Size::S)
            .align(Align::Center),
        ),
        Node::from(text(hint).dim().size(Size::S)),
    ])
    .card()
    .gap(Size::S);

    let mut meta_items: Vec<Node> = Vec::new();
    if let Some(at) = plugin.status.last_sync_at {
        meta_items.push(text(env.t("syncStatus.lastSynced")).dim().size(Size::Xs).into());
        meta_items.push(time_text(ViewClock::Ago(at)).size(Size::Xs).tone(Tone::Dim).into());
    } else if plugin.status.backend != SyncBackendKind::Off {
        meta_items.push(text(env.t("syncStatus.neverSynced")).dim().size(Size::Xs).into());
    }
    if !plugin.status.devices.is_empty() {
        meta_items.push(
            badge(env.tf(
                "syncStatus.devicesCount",
                &[("count", &plugin.status.devices.len())],
            ))
            .into(),
        );
    }
    if !meta_items.is_empty() {
        card = card.push(wrapped_row(meta_items).gap(Size::S).align(Align::Center));
    }

    if plugin.status.skipped_files > 0 {
        card = card.push(
            text(env.tf(
                "syncStatus.skipped",
                &[("count", &plugin.status.skipped_files)],
            ))
            .tone(Tone::Warn)
            .size(Size::Xs),
        );
    }

    if let Some(err) = plugin
        .screen
        .local_error
        .as_ref()
        .or(plugin.status.error.as_ref())
    {
        card = card.push(text(format_error(err, env)).tone(Tone::Danger).size(Size::S));
    } else if let Some(notice) = &plugin.screen.notice {
        card = card.push(
            text(format_notice(notice, env))
                .tone(Tone::Good)
                .size(Size::S),
        );
    }

    let mut actions: Vec<Node> = Vec::new();
    if plugin.status.backend != SyncBackendKind::Off
        && plugin.status.backend != SyncBackendKind::Lan
    {
        let sync_label = if plugin.screen.busy {
            env.t("syncStatus.syncing")
        } else {
            env.t("syncStatus.syncNow")
        };
        actions.push(
            button(sync_label)
                .primary()
                .busy(plugin.screen.busy)
                .disabled(plugin.screen.busy)
                .on(Act::SyncNow)
                .into(),
        );
    }
    if !is_settings {
        let manage_label = if plugin.screen.managing {
            env.t("syncStatus.manageDone")
        } else {
            env.t("syncStatus.manage")
        };
        actions.push(button(manage_label).on(Act::ToggleManage).into());
        actions.push(
            button(env.t("syncStatus.openSettings"))
                .ghost()
                .on(Act::OpenSettings)
                .into(),
        );
    }
    if !actions.is_empty() {
        card = card.push(wrapped_row(actions).gap(Size::S));
    }
    card.into()
}

fn render_confirm_card(confirm: &SyncConfirm, env: &Env) -> Node {
    let (title, body, hint, approve_btn) = confirm_strings(confirm, env);
    let stop_btn = button(env.t("syncConfirm.stop"))
        .confirm(env.t("syncBackend.stopConfirm"))
        .on(Act::StopSync);
    column([
        Node::from(text(title).bold().tone(Tone::Warn)),
        Node::from(text(body).size(Size::S)),
        Node::from(text(hint).dim().size(Size::Xs)),
        Node::from(wrapped_row([approve_btn, stop_btn]).gap(Size::S)),
    ])
    .card()
    .gap(Size::S)
    .into()
}

fn render_unlock_card(plugin: &Sync, env: &Env) -> Node {
    column([
        Node::from(text(env.t("syncPhase.lockedTitle")).bold().tone(Tone::Warn)),
        Node::from(text(env.t("syncPhase.lockedHint")).dim().size(Size::S)),
        Node::from(
            input("unlock-secret", env.t("syncCrypto.unlockLabel"))
                .kind(InputKind::Password)
                .placeholder(env.t("syncCrypto.unlockPlaceholder"))
                .value(&plugin.screen.unlock_secret)
                .send(SendWhen::Pause)
                .on(Act::DraftUnlock)
                .submit(Act::SubmitUnlock),
        ),
        Node::from(
            wrapped_row([
                button(env.t("syncCrypto.unlockSubmit"))
                    .primary()
                    .busy(plugin.screen.busy)
                    .disabled(plugin.screen.busy)
                    .on(Act::SubmitUnlock),
                button(env.t("syncCrypto.openReset"))
                    .ghost()
                    .on(Act::OpenCryptoPanel(CryptoPanel::Reset)),
            ])
            .gap(Size::S),
        ),
    ])
    .card()
    .gap(Size::S)
    .into()
}

fn render_devices_section(plugin: &Sync, env: &Env) -> Node {
    let rounds = matches!(
        plugin.status.backend,
        SyncBackendKind::Folder | SyncBackendKind::Webdav
    );
    if rounds && plugin.status.devices.is_empty() {
        let waiting = matches!(plugin.status.phase, SyncPhase::Idle | SyncPhase::Syncing);
        let body: Node = if waiting {
            text(env.t("syncStatus.reading")).dim().into()
        } else {
            wrapped_row([
                Node::from(text(phase_headline(plugin, env).0).dim()),
                Node::from(button(env.t("syncStatus.syncNow")).on(Act::SyncNow)),
            ])
            .gap(Size::S)
            .into()
        };
        return column([Node::from(text(env.t("syncDevs.group")).bold()), body])
            .card()
            .gap(Size::S)
            .into();
    }
    let total = u32::try_from(plugin.status.devices.len()).unwrap_or(u32::MAX);
    let dev_list = list(DEVICES_LIST, total)
        .name(env.t("syncDevs.listName"))
        .empty(empty(env.t("syncDevs.empty")).hint(env.t("syncDevs.emptyHint")));
    column([
        Node::from(text(env.t("syncDevs.group")).bold()),
        Node::from(dev_list),
    ])
    .card()
    .gap(Size::S)
    .into()
}

pub fn device_row(dev: &SyncDevice, env: &Env) -> Row {
    let short_id: String = dev.device_id.chars().take(8).collect();
    let display_name = if dev.name.trim().is_empty() {
        env.tf("syncDevs.unnamed", &[("id", &short_id)])
    } else {
        dev.name.clone()
    };
    let mut item = row_item(&dev.device_id, display_name).lead(icon("laptop").tone(
        if dev.this_device {
            Tone::Accent
        } else {
            Tone::Dim
        },
    ));
    if !dev.platform.is_empty() || !dev.app_version.is_empty() {
        let plat = if dev.platform.is_empty() {
            "-"
        } else {
            dev.platform.as_str()
        };
        let ver = if dev.app_version.is_empty() {
            "0.1.0"
        } else {
            dev.app_version.as_str()
        };
        item = item.meta(
            text(env.tf("syncDevs.meta", &[("platform", &plat), ("version", &ver)]))
                .dim()
                .size(Size::Xs),
        );
    }
    if dev.last_sync_at > 0 {
        item = item.meta(
            time_text(ViewClock::Ago(dev.last_sync_at))
                .size(Size::Xs)
                .tone(Tone::Dim),
        );
    }
    if dev.this_device {
        item = item.trail(badge(env.t("syncDevs.thisDevice")).tone(Tone::Accent));
    }
    item
}

pub fn rows(plugin: &Sync, list_id: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
    if list_id != DEVICES_LIST {
        return Vec::new();
    }
    let start = from as usize;
    let count = to.saturating_sub(from) as usize;
    plugin
        .status
        .devices
        .iter()
        .skip(start)
        .take(count)
        .map(|dev| device_row(dev, env))
        .collect()
}

pub fn view(plugin: &Sync, surface: &Surface, env: &Env) -> Node {
    let is_settings = surface.point == Point::Settings || surface.id == SETTINGS_PAGE;

    if !plugin.screen.loaded {
        return text(env.t("syncStatus.reading")).dim().into();
    }

    if !is_settings
        && plugin.status.backend == SyncBackendKind::Off
        && plugin.status.error.is_none()
        && plugin.screen.local_error.is_none()
        && !plugin.screen.managing
    {
        let kind = if plugin.screen.busy {
            EmptyKind::Loading
        } else {
            EmptyKind::Nothing
        };
        return column([
            Node::from(
                empty(env.t("syncPhase.offTitle"))
                    .kind(kind)
                    .hint(env.t("syncPhase.offHint"))
                    .action(
                        button(env.t("syncStatus.openSettings"))
                            .primary()
                            .on(Act::OpenSettings),
                    ),
            ),
            Node::from(
                wrapped_row([button(env.t("syncStatus.manage"))
                    .ghost()
                    .on(Act::ToggleManage)])
                .gap(Size::S),
            ),
        ])
        .padded()
        .gap(Size::M)
        .into();
    }

    let mut page = column([render_status_card(plugin, is_settings, env)])
        .padded()
        .gap(Size::M);

    if let Some(confirm) = &plugin.status.confirm {
        page = page.push(render_confirm_card(confirm, env));
    }

    if plugin.status.phase == SyncPhase::Locked
        || plugin.status.encryption.state == EncryptionState::Locked
    {
        page = page.push(render_unlock_card(plugin, env));
    }

    if is_settings || plugin.screen.managing {
        page = page.push(render_backend_section(plugin, env));
        page = page.push(render_encryption_section(plugin, env));
        page = page.push(render_categories_section(plugin, env));
    }

    if plugin.status.backend != SyncBackendKind::Off || is_settings {
        page = page.push(render_devices_section(plugin, env));
    }

    if surface.id == BAR_ID || surface.id == CONFIRM_BANNER || surface.id == LOCKED_BANNER {
        return page.into();
    }

    page.into()
}
