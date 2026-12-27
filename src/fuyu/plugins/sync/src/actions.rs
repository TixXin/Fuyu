use std::sync::Arc;

use fuyu_contracts_sync::data::{Asked, SyncDataV1, Write};
use fuyu_contracts_island::Settings as IslandSettings;
use fuyu_plugin::Cx;
use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::retry_after;
use fuyu_system_integration::shell::Reveal;

use fuyu_system_machine::crypto::CryptoV1;

use crate::{
    Act, CLEAR_RECOVERY_TIMER, CryptoPanel, NoticeKind, PULL_TIMER, PUSH_DEBOUNCE_MS, PUSH_TIMER,
    RECOVERY_CLEAR_MS, RETRY_TIMER, STARTUP_TIMER, Sync,
    categories::SyncCategory,
    config::{
        CONFIG_FILE, ConfirmReason, ErrorInfo, SyncBackendKind, SyncConfig, WEBDAV_PASSWORD_SECRET,
        load_config, save_config,
    },
    crypto::{KdfStrength, Keys, MIN_PASSPHRASE_CHARS, check_passphrase_strength},
    e2ee::{
        change_passphrase, clear_recovery_clipboard, copy_recovery_key, disable_encryption,
        enable_encryption, remove_secret_val, reset_remote, save_recovery_key_file,
        unlock_encryption,
    },
    round::RoundOptions,
    services::{ClipboardV1, FsV1, IslandV1, SecretsV1, ShellIntegrationV1},
    store::{LoadProblem, enter_target, leave_target, set_aside_file},
};

impl Sync {
    pub(crate) fn handle_act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::SyncNow => {
                self.trigger_round(cx, RoundOptions::default(), Some(NoticeKind::Synced));
            }
            Act::ToggleManage => {
                self.screen.managing = !self.screen.managing;
                self.sync_drafts_from_status();
            }
            Act::OpenSettings => {
                let island = cx.service::<IslandV1>();
                cx.send(async move {
                    island
                        .settings(Caller::default(), IslandSettings::new().with_plugin(String::new()))
                        .await
                });
            }
            Act::PickBackendTab => {
                let picked: Vec<String> = cx.value().unwrap_or_default();
                self.screen.local_error = None;
                match picked.first().map(String::as_str) {
                    Some("webdav") => self.screen.draft_backend = SyncBackendKind::Webdav,
                    Some("lan") => {
                        self.screen.draft_backend = SyncBackendKind::Lan;
                        self.update_config_async(
                            cx,
                            |cfg| {
                                cfg.backend = Some(SyncBackendKind::Lan);
                                Ok(())
                            },
                            None,
                            false,
                        );
                    }
                    _ => self.screen.draft_backend = SyncBackendKind::Folder,
                }
            }
            Act::BackendForm => {
                let Some(row) = cx.row() else { return };
                match row {
                    "folderPath" => {
                        let path = cx.value::<String>().unwrap_or_default();
                        let clean = path.trim().replace('\\', "/");
                        if clean.is_empty() {
                            self.screen.draft_folder = None;
                            self.update_config_async(
                                cx,
                                |cfg| {
                                    cfg.backend = Some(SyncBackendKind::Off);
                                    cfg.folder = None;
                                    Ok(())
                                },
                                Some(NoticeKind::Stopped),
                                false,
                            );
                        } else {
                            self.screen.draft_folder = Some(clean.clone());
                            let notice = NoticeKind::FolderSaved(clean.clone());
                            self.update_config_async(
                                cx,
                                move |cfg| {
                                    cfg.backend = Some(SyncBackendKind::Folder);
                                    cfg.folder = Some(clean);
                                    Ok(())
                                },
                                Some(notice),
                                true,
                            );
                        }
                    }
                    "webdavUrl" => {
                        self.screen.draft_webdav_url = cx.value::<String>().unwrap_or_default();
                        self.screen.local_error = None;
                    }
                    "webdavUser" => {
                        self.screen.draft_webdav_user = cx.value::<String>().unwrap_or_default();
                        self.screen.local_error = None;
                    }
                    "webdavPassword" => {
                        self.screen.draft_webdav_pass = cx.value::<String>().unwrap_or_default();
                        self.screen.local_error = None;
                    }
                    _ => {}
                }
            }
            Act::RevealFolder => {
                if let Some(path) = self.status.folder.clone() {
                    let shell = cx.service::<ShellIntegrationV1>();
                    cx.send(async move {
                        shell.reveal(Caller::default(), Reveal::new(vec![path])).await
                    });
                }
            }
            Act::StopSync => {
                self.screen.managing = false;
                self.update_config_async(
                    cx,
                    |cfg| {
                        cfg.backend = Some(SyncBackendKind::Off);
                        Ok(())
                    },
                    Some(NoticeKind::Stopped),
                    false,
                );
            }
            Act::TestWebdav => self.test_webdav(cx),
            Act::SaveWebdav => self.save_webdav(cx),
            Act::ForgetWebdav => {
                self.screen.draft_webdav_pass.clear();
                let fs = cx.service::<FsV1>();
                let secrets = cx.service::<SecretsV1>();
                let now_ms = cx.now_ms();
                cx.run(
                    async move {
                        let _ = remove_secret_val(&*secrets, WEBDAV_PASSWORD_SECRET).await;
                        let mut current = match load_config(&*fs).await {
                            Ok(cfg) => cfg,
                            Err(LoadProblem::Unreadable(_)) => {
                                return Err(ErrorInfo::ConfigUnreadable);
                            }
                            Err(LoadProblem::Damaged(_)) | Err(LoadProblem::TooLarge(_)) => {
                                set_aside_file(&*fs, CONFIG_FILE, &format!("bad-{now_ms}")).await;
                                SyncConfig::default()
                            }
                        };
                        let prev_target = current.target_key();
                        current.backend = Some(SyncBackendKind::Off);
                        current.webdav = None;
                        let normalized = current.normalized();
                        let _ = leave_target(&*fs, prev_target.as_deref(), None, now_ms).await;
                        let _ = enter_target(&*fs, None, None, now_ms).await;
                        save_config(&*fs, &normalized)
                            .await
                            .map_err(|why| ErrorInfo::IoFailed { why })?;
                        Ok((normalized, Some(NoticeKind::Stopped), false))
                    },
                    Act::BackendSaved,
                );
            }
            Act::ApproveConfirm => {
                let Some(confirm) = self.status.confirm.as_ref() else { return };
                let opts = match confirm.reason {
                    ConfirmReason::ManyDeletions => RoundOptions {
                        allow_deletions: true,
                        ..RoundOptions::default()
                    },
                    ConfirmReason::RemoteCleared => RoundOptions {
                        allow_reset: true,
                        ..RoundOptions::default()
                    },
                    ConfirmReason::EncryptionRemoved => RoundOptions {
                        allow_plain: true,
                        ..RoundOptions::default()
                    },
                };
                self.trigger_round(cx, opts, Some(NoticeKind::Synced));
            }
            Act::DraftUnlock => {
                self.screen.unlock_secret = cx.value::<String>().unwrap_or_default();
                self.screen.local_error = None;
            }
            Act::SubmitUnlock => {
                let secret = cx
                    .value::<String>()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| self.screen.unlock_secret.clone());
                if secret.trim().is_empty() {
                    self.screen.local_error = Some(ErrorInfo::BadPassphrase);
                    return;
                }
                self.screen.busy = true;
                self.screen.local_error = None;
                self.clear_crypto_inputs(cx);
                let deps = self.e2ee_deps(cx);
                let now_ms = cx.now_ms();
                let budget = self.screen.budget.clone();
                cx.run(
                    async move {
                        let keys = Arc::clone(&deps.keys);
                        let done = unlock_encryption(deps, secret, now_ms, budget).await;
                        keys.release().await;
                        let next_budget = done?;
                        Ok((next_budget, NoticeKind::EncUnlocked))
                    },
                    Act::CryptoFinished,
                );
            }
            Act::OpenCryptoPanel(panel) => {
                self.screen.crypto_panel = panel;
                self.screen.local_error = None;
                self.clear_crypto_inputs(cx);
            }
            Act::DraftCryptoCurrent => {
                self.screen.crypto_current = cx.value::<String>().unwrap_or_default();
                self.screen.local_error = None;
            }
            Act::DraftCryptoPass => {
                self.screen.crypto_pass = cx.value::<String>().unwrap_or_default();
                self.screen.local_error = None;
            }
            Act::DraftCryptoConfirm => {
                self.screen.crypto_confirm = cx.value::<String>().unwrap_or_default();
                self.screen.local_error = None;
            }
            Act::SubmitEnableCrypto => {
                let confirm = cx
                    .value::<String>()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| self.screen.crypto_confirm.clone());
                let pass = self.screen.crypto_pass.clone();
                if check_passphrase_strength(&pass).is_err() {
                    self.screen.local_error =
                        Some(ErrorInfo::PassphraseShort { min: MIN_PASSPHRASE_CHARS });
                    return;
                }
                if pass.trim() != confirm.trim() {
                    self.screen.local_error = Some(ErrorInfo::PassphraseMismatch);
                    return;
                }
                self.screen.busy = true;
                self.screen.local_error = None;
                self.clear_crypto_inputs(cx);
                let deps = self.e2ee_deps(cx);
                let now_ms = cx.now_ms();
                let budget = self.screen.budget.clone();
                cx.run(
                    async move {
                        let keys = Arc::clone(&deps.keys);
                        let done = enable_encryption(deps, pass, KdfStrength::default(), now_ms, budget)
                                .await;
                        keys.release().await;
                        let next_budget = done?;
                        Ok((next_budget, NoticeKind::EncEnabled))
                    },
                    Act::CryptoFinished,
                );
            }
            Act::SubmitChangePassphrase => {
                let confirm = cx
                    .value::<String>()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| self.screen.crypto_confirm.clone());
                let current = self.screen.crypto_current.clone();
                let pass = self.screen.crypto_pass.clone();
                if check_passphrase_strength(&pass).is_err() {
                    self.screen.local_error =
                        Some(ErrorInfo::PassphraseShort { min: MIN_PASSPHRASE_CHARS });
                    return;
                }
                if pass.trim() != confirm.trim() {
                    self.screen.local_error = Some(ErrorInfo::PassphraseMismatch);
                    return;
                }
                self.screen.busy = true;
                self.screen.local_error = None;
                self.clear_crypto_inputs(cx);
                let deps = self.e2ee_deps(cx);
                let now_ms = cx.now_ms();
                let budget = self.screen.budget.clone();
                cx.run(
                    async move {
                        let keys = Arc::clone(&deps.keys);
                        let done = change_passphrase(
                            deps,
                            current,
                            pass,
                            KdfStrength::default(),
                            now_ms,
                            budget,
                        )
                        .await;
                        keys.release().await;
                        let next_budget = done?;
                        Ok((next_budget, NoticeKind::EncChanged))
                    },
                    Act::CryptoFinished,
                );
            }
            Act::SubmitDisableCrypto => {
                let current = cx
                    .value::<String>()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| self.screen.crypto_current.clone());
                self.screen.busy = true;
                self.screen.local_error = None;
                self.clear_crypto_inputs(cx);
                let deps = self.e2ee_deps(cx);
                let now_ms = cx.now_ms();
                let budget = self.screen.budget.clone();
                cx.run(
                    async move {
                        let keys = Arc::clone(&deps.keys);
                        let done = disable_encryption(deps, current, now_ms, budget).await;
                        keys.release().await;
                        let next_budget = done?;
                        Ok((next_budget, NoticeKind::EncDisabled))
                    },
                    Act::CryptoFinished,
                );
            }
            Act::SubmitResetRemote => {
                let pass = cx
                    .value::<String>()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| self.screen.crypto_pass.clone());
                let opt_pass = (!pass.trim().is_empty()).then_some(pass);
                if let Some(p) = &opt_pass
                    && check_passphrase_strength(p).is_err()
                {
                    self.screen.local_error =
                        Some(ErrorInfo::PassphraseShort { min: MIN_PASSPHRASE_CHARS });
                    return;
                }
                self.screen.busy = true;
                self.screen.local_error = None;
                self.clear_crypto_inputs(cx);
                let deps = self.e2ee_deps(cx);
                let now_ms = cx.now_ms();
                let budget = self.screen.budget.clone();
                cx.run(
                    async move {
                        let keys = Arc::clone(&deps.keys);
                        let done = reset_remote(deps, opt_pass, KdfStrength::default(), now_ms, budget)
                                .await;
                        keys.release().await;
                        let next_budget = done?;
                        Ok((next_budget, NoticeKind::RemoteReset))
                    },
                    Act::CryptoFinished,
                );
            }
            Act::CopyRecovery => {
                let keys = Arc::new(Keys::new(cx.service::<CryptoV1>()));
                let clipboard = cx.service::<ClipboardV1>();
                cx.run(
                    async move {
                        let done = copy_recovery_key(Arc::clone(&keys), clipboard).await;
                        keys.release().await;
                        done
                    },
                    Act::RecoveryCopied,
                );
            }
            Act::SaveRecovery => {
                let fs = cx.service::<FsV1>();
                let keys = Arc::new(Keys::new(cx.service::<CryptoV1>()));
                let now_ms = cx.now_ms();
                cx.run(
                    async move {
                        let done = save_recovery_key_file(fs, Arc::clone(&keys), now_ms).await;
                        keys.release().await;
                        done
                    },
                    Act::RecoverySaved,
                );
            }
            Act::ToggleCategory(cat) => {
                let on = cx.value::<bool>().unwrap_or(false);
                self.update_config_async(
                    cx,
                    move |cfg| {
                        if cat == SyncCategory::PluginSecrets {
                            cfg.plugin_secrets = on;
                        } else if on {
                            if !cfg.categories.contains(&cat) {
                                cfg.categories.push(cat);
                            }
                        } else {
                            cfg.categories.retain(|c| *c != cat);
                        }
                        Ok(())
                    },
                    None,
                    true,
                );
            }
            Act::LocalChanged => {
                if matches!(
                    self.status.backend,
                    SyncBackendKind::Folder | SyncBackendKind::Webdav
                ) {
                    self.schedule_after(cx, PUSH_TIMER, PUSH_DEBOUNCE_MS);
                }
            }
            Act::Woke => {
                if matches!(
                    self.status.backend,
                    SyncBackendKind::Folder | SyncBackendKind::Webdav
                ) {
                    self.trigger_round(cx, RoundOptions::default(), None);
                }
            }
            Act::Due(due) => match due.id.as_str() {
                crate::feed::GATHER_TIMER => self.gathered(cx),
                STARTUP_TIMER | PUSH_TIMER | PULL_TIMER | RETRY_TIMER => {
                    self.trigger_round(cx, RoundOptions::default(), None);
                }
                CLEAR_RECOVERY_TIMER => {
                    if let Some(digest) = self.screen.recovery_digest.take() {
                        let clipboard = cx.service::<ClipboardV1>();
                        cx.run(
                            async move { clear_recovery_clipboard(clipboard, digest).await },
                            |()| Act::RecoveryCleared,
                        );
                    }
                }
                _ => {}
            },
            Act::Gathered => self.gathered(cx),
            Act::Fed(writes) => {
                let ask = crate::feed::lock(&self.feed).ask();
                for (store, entries) in writes {
                    cx.publish(SyncDataV1::asked(), &Asked::Write(Write::new(ask, store, entries)));
                }
            }
            Act::OldImported(res) => {
                self.screen.importing = false;
                if let Err(why) = res {
                    self.screen.loaded = true;
                    self.screen.local_error = Some(ErrorInfo::IoFailed { why });
                    self.screen.failures = self.screen.failures.saturating_add(1);
                    let delay = retry_after(self.screen.failures);
                    self.schedule_after(cx, RETRY_TIMER, delay);
                } else {
                    self.imported = true;
                    self.trigger_overview_refresh(cx);
                }
            }
            Act::Refreshed((next_status, retry)) => {
                self.screen.loaded = true;
                self.status = next_status;
                self.sync_drafts_from_status();
                self.refresh_slots(cx);
                if retry {
                    self.screen.failures = self.screen.failures.saturating_add(1);
                    let delay = retry_after(self.screen.failures);
                    self.schedule_after(cx, RETRY_TIMER, delay);
                }
            }
            Act::RoundFinished(output, notice) => {
                self.screen.busy = false;
                let got = std::mem::take(&mut self.screen.got);
                if !got.is_empty() {
                    let fs = cx.service::<FsV1>();
                    cx.run(crate::feed::to_write(fs, got), Act::Fed);
                }
                self.status = output.status;
                self.clock = output.clock;
                self.screen.budget = output.budget;
                self.sync_drafts_from_status();
                if self.status.error.is_none()
                    && let Some(n) = notice
                {
                    self.screen.notice = Some(n);
                }
                if output.retry_needed {
                    self.screen.failures = self.screen.failures.saturating_add(1);
                    let delay = retry_after(self.screen.failures);
                    self.schedule_after(cx, RETRY_TIMER, delay);
                } else {
                    self.screen.failures = 0;
                    self.cancel_timer(cx, RETRY_TIMER);
                }
                self.refresh_slots(cx);
                if let Some(pending) = self.screen.pending_round.take() {
                    self.trigger_round(cx, pending, None);
                }
            }
            Act::BackendSaved(res) => match res {
                Ok((cfg, notice, should_sync)) => {
                    self.screen.local_error = None;
                    if let Some(n) = notice.clone() {
                        self.screen.notice = Some(n);
                    }
                    self.screen.draft_backend = match cfg.active_backend() {
                        SyncBackendKind::Off => SyncBackendKind::Folder,
                        other => other,
                    };
                    self.screen.draft_folder.clone_from(&cfg.folder);
                    if let Some(w) = &cfg.webdav {
                        self.screen.draft_webdav_url.clone_from(&w.url);
                        self.screen.draft_webdav_user.clone_from(&w.username);
                    } else {
                        self.screen.draft_webdav_url.clear();
                        self.screen.draft_webdav_user.clear();
                    }
                    if should_sync && cfg.active_backend() != SyncBackendKind::Off {
                        self.trigger_round(cx, RoundOptions::default(), notice);
                    } else {
                        self.trigger_overview_refresh(cx);
                    }
                }
                Err(err) => self.screen.local_error = Some(err),
            },
            Act::WebdavTested(res) => {
                self.screen.testing_webdav = false;
                match res {
                    Ok(next_budget) => {
                        self.screen.budget = next_budget;
                        self.screen.local_error = None;
                        self.screen.notice = Some(NoticeKind::WebdavTested);
                    }
                    Err(err) => self.screen.local_error = Some(err),
                }
            }
            Act::CryptoFinished(res) => {
                self.screen.busy = false;
                cx.start_afresh(true);
                match res {
                    Ok((next_budget, notice)) => {
                        self.screen.budget = next_budget;
                        self.screen.crypto_panel = CryptoPanel::None;
                        self.screen.local_error = None;
                        self.screen.notice = Some(notice.clone());
                        self.trigger_round(cx, RoundOptions::default(), Some(notice));
                    }
                    Err(err) => self.screen.local_error = Some(err),
                }
            }
            Act::RecoveryCopied(res) => match res {
                Ok(digest) => {
                    self.screen.recovery_digest = Some(digest);
                    self.screen.local_error = None;
                    self.screen.notice = Some(NoticeKind::RecoveryCopied);
                    self.schedule_after(cx, CLEAR_RECOVERY_TIMER, RECOVERY_CLEAR_MS);
                }
                Err(err) => self.screen.local_error = Some(err),
            },
            Act::RecoverySaved(res) => match res {
                Ok(path) => {
                    self.screen.local_error = None;
                    self.screen.notice = Some(NoticeKind::RecoverySaved(path));
                }
                Err(err) => self.screen.local_error = Some(err),
            },
            Act::RecoveryCleared => {}
        }
    }
}
