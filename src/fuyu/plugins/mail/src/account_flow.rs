use fuyu_contracts_island::Open as OpenPage;
use fuyu_contracts_messages::Opened;
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::{Cx, Point, Surface};
use fuyu_system_machine::secrets::Remove as SecretRemove;

use crate::address::{
    MAX_ACCOUNTS, account_key, apply_preset_domain, normalize_email, resolve_host,
    validate_auth_code,
};
use crate::backend::BackendSyncReply;
use crate::health::{AccountHealth, MailError};
use crate::old::LegacyImportOutcome;
use crate::services::{IslandCalls, NetCalls, SecretsCalls};
use crate::tasks::connect_account_task;
use crate::{
    ACCOUNTS_PAGE, AccountStatus, Act, HEALTH_BANNER, Mail, NEW_BANNER, ONBOARDING_STEP, PAGE,
    SavedAccount, UNREAD_TRAIL, ViewMode,
};

impl Mail {
    pub(crate) fn ensure_active_email(&mut self) {
        if !self.accounts.iter().any(|a| a.email == self.active_email) {
            self.active_email = self
                .accounts
                .first()
                .map_or_else(String::new, |a| a.email.clone());
        }
    }

    pub(crate) fn open_island_page(&self, cx: &mut Cx<Act>) {
        let island = cx.service::<IslandCalls>();
        cx.send(async move {
            island
                .open(
                    Caller::default(),
                    OpenPage {
                        page: PAGE.to_owned(),
                    },
                )
                .await
        });
    }

    pub(crate) fn edit_account_inputs(&self, cx: &mut Cx<Act>) {
        for surface in [
            Surface::page(PAGE),
            Surface::new(Point::Settings, ACCOUNTS_PAGE),
            Surface::new(Point::Onboarding, ONBOARDING_STEP),
        ] {
            cx.edit(&surface, "account-email", Edit::Set(self.form.email.clone()));
            cx.edit(&surface, "account-code", Edit::Set(self.form.code.clone()));
            cx.edit(&surface, "account-host", Edit::Set(self.form.host.clone()));
        }
    }

    pub(crate) fn handle_legacy_imported(&mut self, outcome: LegacyImportOutcome, cx: &mut Cx<Act>) {
        if outcome.complete {
            self.imported = true;
        }
        for imp in outcome.accounts {
            if self.accounts.len() >= MAX_ACCOUNTS
                || self.accounts.iter().any(|a| a.email == imp.email)
            {
                continue;
            }
            self.accounts.push(SavedAccount {
                email: imp.email.clone(),
                imap_host: imp.imap_host,
                enabled: imp.enabled && imp.has_secret,
                uid_validity: None,
                high_water: None,
            });
            if !imp.has_secret {
                let rt = self.runtime.entry(imp.email).or_default();
                rt.status = AccountStatus::AuthRequired;
                rt.error = Some(MailError::key("error.codeMissing"));
            } else if imp.enabled {
                self.trigger_account_sync(&imp.email, cx);
            } else {
                let rt = self.runtime.entry(imp.email).or_default();
                rt.status = AccountStatus::Paused;
            }
        }
        self.ensure_active_email();
        self.refresh_trail(cx);
    }

    pub(crate) fn handle_message_opened(&mut self, opened: Opened, cx: &mut Cx<Act>) {
        if let Some(source_key) = opened.source.strip_prefix("@fuyu/mail/")
            && let Some(email) = self
                .accounts
                .iter()
                .find(|a| account_key(&a.email) == source_key)
                .map(|a| a.email.clone())
        {
            self.open_reader_for(&email, &opened.id, cx);
            self.open_island_page(cx);
        }
    }

    pub(crate) fn handle_pick_preset(&mut self, suffix: &str, cx: &mut Cx<Act>) {
        self.form.email = apply_preset_domain(&self.form.email, suffix);
        self.form.error = None;
        self.edit_account_inputs(cx);
    }

    pub(crate) fn handle_start_reauth(&mut self, email: &str, cx: &mut Cx<Act>) {
        if let Some(acc) = self.accounts.iter().find(|a| a.email == email) {
            let em = acc.email.clone();
            let host = acc.imap_host.clone();
            self.set_island_hold(false, cx);
            self.compose = None;
            self.reader = None;
            self.form.reauth_email = Some(em.clone());
            self.form.email = em;
            self.form.host = host;
            self.form.code.clear();
            self.form.error = None;
            self.mode = ViewMode::Accounts;
            self.edit_account_inputs(cx);
        }
    }

    pub(crate) fn handle_cancel_reauth(&mut self, cx: &mut Cx<Act>) {
        self.form.reauth_email = None;
        self.form.code.clear();
        self.form.error = None;
        self.edit_account_inputs(cx);
    }

    pub(crate) fn handle_submit_connect(&mut self, cx: &mut Cx<Act>) {
        if !self.mail_enabled(cx) {
            self.form.error = Some(MailError::key("error.off"));
            return;
        }
        let raw_email = self
            .form
            .reauth_email
            .clone()
            .unwrap_or_else(|| self.form.email.clone());
        let email = match normalize_email(&raw_email) {
            Ok(e) => e,
            Err(k) => {
                self.form.error = Some(MailError::key(k));
                return;
            }
        };
        let code = match validate_auth_code(&self.form.code) {
            Ok(c) => c.to_owned(),
            Err(k) => {
                self.form.error = Some(MailError::key(k));
                return;
            }
        };
        let host = match resolve_host(&email, Some(&self.form.host)) {
            Ok(h) => h,
            Err(k) => {
                self.form.error = Some(MailError::key(k));
                return;
            }
        };
        let had_existing = self.accounts.iter().any(|a| a.email == email);
        if !had_existing && self.accounts.len() >= MAX_ACCOUNTS {
            self.form.error = Some(MailError::key("error.tooMany"));
            return;
        }

        self.form.code.clear();
        for surface in [
            Surface::page(PAGE),
            Surface::new(Point::Settings, ACCOUNTS_PAGE),
            Surface::new(Point::Onboarding, ONBOARDING_STEP),
        ] {
            cx.edit(&surface, "account-code", Edit::Clear);
        }
        self.form.connecting = true;
        self.form.error = None;
        self.form.generation = self.form.generation.wrapping_add(1);
        let generation = self.form.generation;

        let secrets = cx.service::<SecretsCalls>();
        let net = cx.service::<NetCalls>();
        let backend = self.backend.clone();
        let em_clone = email.clone();
        let host_clone = host.clone();
        cx.run(
            async move {
                connect_account_task(
                    secrets,
                    net,
                    backend,
                    em_clone,
                    host_clone,
                    code,
                    had_existing,
                )
                .await
            },
            move |result| Act::ConnectFinished {
                generation,
                email,
                imap_host: host,
                had_existing,
                result,
            },
        );
    }

    pub(crate) fn handle_connect_finished(
        &mut self,
        generation: u64,
        email: String,
        imap_host: String,
        had_existing: bool,
        result: Result<BackendSyncReply, MailError>,
        cx: &mut Cx<Act>,
    ) {
        if self.form.generation != generation {
            return;
        }
        self.form.connecting = false;
        match result {
            Ok(reply) => {
                if let Some(existing) = self.accounts.iter_mut().find(|a| a.email == email) {
                    existing.imap_host = imap_host;
                    existing.enabled = true;
                } else if self.accounts.len() < MAX_ACCOUNTS {
                    self.accounts.push(SavedAccount {
                        email: email.clone(),
                        imap_host,
                        enabled: true,
                        uid_validity: None,
                        high_water: None,
                    });
                }
                self.active_email = email.clone();
                let rt = self.runtime.entry(email.clone()).or_default();
                rt.generation = rt.generation.wrapping_add(1);
                rt.baseline_synced = false;
                if let Err(err) = self.apply_sync_reply(&email, reply, cx) {
                    self.record_sync_error(&email, err, cx);
                }
                self.form.email.clear();
                self.form.host.clear();
                self.form.code.clear();
                self.form.reauth_email = None;
                self.form.error = None;
                self.edit_account_inputs(cx);
                if self.mode == ViewMode::Accounts {
                    self.mode = ViewMode::Inbox;
                }
            }
            Err(err) => {
                if !had_existing {
                    self.accounts.retain(|a| a.email != email);
                    self.runtime.remove(&email);
                }
                self.form.error = Some(err);
            }
        }
        self.ensure_active_email();
        self.refresh_trail(cx);
        self.refresh_health_banner(cx);
    }

    pub(crate) fn handle_toggle_account(&mut self, email: String, cx: &mut Cx<Act>) {
        let Some(idx) = self.accounts.iter().position(|a| a.email == email) else {
            return;
        };
        let new_enabled = !self.accounts[idx].enabled;
        self.accounts[idx].enabled = new_enabled;
        let rt = self.runtime.entry(email.clone()).or_default();
        rt.generation = rt.generation.wrapping_add(1);
        rt.syncing = false;
        rt.needs_refresh = false;
        rt.error = None;
        rt.health = AccountHealth::default();

        if new_enabled {
            rt.baseline_synced = false;
            rt.status = AccountStatus::Connecting;
            self.trigger_account_sync(&email, cx);
        } else {
            rt.status = AccountStatus::Paused;
            self.cancel_sync_timer(&email, cx);
            self.clear_messages_source(&email, cx);
            if self.new_banner.as_ref().is_some_and(|b| b.email == email) {
                self.new_banner = None;
                self.refresh_new_banner(cx);
            }
        }
        self.refresh_trail(cx);
        self.refresh_health_banner(cx);
    }

    pub(crate) fn handle_disconnect_account(&mut self, email: String, cx: &mut Cx<Act>) {
        let Some(idx) = self.accounts.iter().position(|a| a.email == email) else {
            return;
        };
        self.accounts[idx].enabled = false;
        if let Some(rt) = self.runtime.get_mut(&email) {
            rt.generation = rt.generation.wrapping_add(1);
            rt.syncing = false;
            rt.needs_refresh = false;
            rt.status = AccountStatus::Paused;
            rt.health = AccountHealth::default();
        }
        self.cancel_sync_timer(&email, cx);
        self.clear_messages_source(&email, cx);
        if self.new_banner.as_ref().is_some_and(|b| b.email == email) {
            self.new_banner = None;
            self.refresh_new_banner(cx);
        }
        self.refresh_health_banner(cx);
        self.refresh_trail(cx);

        let secrets = cx.service::<SecretsCalls>();
        let key = account_key(&email);
        cx.run(
            async move {
                secrets
                    .remove(Caller::default(), SecretRemove { name: key })
                    .await
                    .is_ok()
            },
            move |removed_ok| Act::DisconnectFinished { email, removed_ok },
        );
    }

    pub(crate) fn handle_disconnect_finished(
        &mut self,
        email: String,
        removed_ok: bool,
        cx: &mut Cx<Act>,
    ) {
        if removed_ok {
            self.accounts.retain(|a| a.email != email);
            self.runtime.remove(&email);
            if self.reader.as_ref().is_some_and(|r| r.email == email) {
                self.reader = None;
                self.mode = ViewMode::Inbox;
            }
            if self.compose.as_ref().is_some_and(|c| c.from == email) {
                self.compose = None;
                self.set_island_hold(false, cx);
                self.mode = ViewMode::Inbox;
            }
            if self.form.reauth_email.as_deref() == Some(email.as_str()) {
                self.form.reauth_email = None;
            }
            self.ensure_active_email();
        } else {
            let rt = self.runtime.entry(email).or_default();
            rt.status = AccountStatus::Paused;
            rt.error = Some(MailError::key("error.disconnectCredential"));
        }
        self.refresh_trail(cx);
        self.refresh_health_banner(cx);
    }

    pub(crate) fn handle_settings_changed(&mut self, cx: &mut Cx<Act>) {
        if !self.mail_enabled(cx) {
            let emails: Vec<String> = self.accounts.iter().map(|a| a.email.clone()).collect();
            for email in emails {
                if let Some(rt) = self.runtime.get_mut(&email) {
                    rt.generation = rt.generation.wrapping_add(1);
                    rt.syncing = false;
                    rt.needs_refresh = false;
                    rt.health = AccountHealth::default();
                }
                self.cancel_sync_timer(&email, cx);
                self.clear_messages_source(&email, cx);
            }
            self.new_banner = None;
            self.health_banner_email = None;
            cx.hide_banner(NEW_BANNER);
            cx.hide_banner(HEALTH_BANNER);
            cx.hide_trail(UNREAD_TRAIL);
            self.set_island_hold(false, cx);
            return;
        }

        let emails: Vec<String> = self
            .accounts
            .iter()
            .filter(|a| a.enabled)
            .map(|a| a.email.clone())
            .collect();
        for email in emails {
            let idle = self
                .runtime
                .get(&email)
                .is_none_or(|rt| !rt.syncing && rt.last_synced_at.is_none());
            if idle {
                if let Some(rt) = self.runtime.get_mut(&email) {
                    rt.baseline_synced = false;
                }
                self.trigger_account_sync(&email, cx);
            }
        }
        self.refresh_trail(cx);
        self.refresh_new_banner(cx);
        self.refresh_health_banner(cx);
    }

    pub(crate) fn handle_sync_finished(
        &mut self,
        email: String,
        generation: u64,
        result: Result<BackendSyncReply, MailError>,
        cx: &mut Cx<Act>,
    ) {
        let valid = self
            .accounts
            .iter()
            .find(|a| a.email == email)
            .is_some_and(|a| a.enabled)
            && self
                .runtime
                .get(&email)
                .is_some_and(|rt| rt.generation == generation);
        if valid && self.mail_enabled(cx) {
            match result {
                Ok(reply) => {
                    if let Err(err) = self.apply_sync_reply(&email, reply, cx) {
                        self.record_sync_error(&email, err, cx);
                    }
                }
                Err(err) => self.record_sync_error(&email, err, cx),
            }
        }
    }

    pub(crate) fn handle_otp_peeked(
        &mut self,
        email: String,
        id: String,
        generation: u64,
        code: Option<String>,
        cx: &mut Cx<Act>,
    ) {
        let Some(found) = code else {
            return;
        };
        if !self.screen_locked
            && self.otp_enabled(cx)
            && self
                .runtime
                .get(&email)
                .is_some_and(|rt| rt.generation == generation)
        {
            if let Some(rt) = self.runtime.get_mut(&email)
                && let Some(item) = rt.items.iter_mut().find(|m| m.id == id)
            {
                item.otp = Some(found.clone());
            }
            if let Some(ref mut nb) = self.new_banner
                && nb.email == email
                && nb.item.id == id
            {
                nb.item.otp = Some(found);
                self.refresh_new_banner(cx);
            }
        }
    }

    pub(crate) fn handle_open_compose(&mut self, cx: &mut Cx<Act>) {
        if let Some(acc) = self
            .current_account()
            .filter(|a| a.enabled)
            .or_else(|| self.accounts.iter().find(|a| a.enabled))
            .cloned()
        {
            self.reader = None;
            self.start_compose(&acc.email, None, cx);
        } else if let Some(first) = self.current_account().map(|a| a.email.clone()) {
            let rt = self.runtime.entry(first).or_default();
            rt.error = Some(MailError::key("error.connectAndEnable"));
        }
    }

    pub(crate) fn handle_open_banner_mail(&mut self, cx: &mut Cx<Act>) {
        if let Some(nb) = self.new_banner.take() {
            cx.hide_banner(NEW_BANNER);
            self.open_reader_for(&nb.email, &nb.item.id, cx);
            self.open_island_page(cx);
        }
    }

    pub(crate) fn handle_open_health_account(&mut self, email: String, cx: &mut Cx<Act>) {
        if self.accounts.iter().any(|a| a.email == email) {
            self.active_email = email;
        }
        self.mode = ViewMode::Accounts;
        self.open_island_page(cx);
    }
}
