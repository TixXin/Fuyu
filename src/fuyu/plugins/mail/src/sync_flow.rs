use fuyu_contracts_island::Hold;
use fuyu_contracts_messages::{Post, Which};
use fuyu_plugin::Cx;
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Banner, IconSource, Level, Tone, Trail, button};
use fuyu_system_base::timer::{After, Cancel};

use crate::address::account_key;
use crate::backend::BackendSyncReply;
use crate::health::{
    HealthCategory, MailError, POLL_FALLBACK_MS, retry_delay_ms, sync_interval_ms,
};
use crate::imap::{
    AppliedSync, MailItem, apply_incremental_sync, plan_incremental_sync, server_supports_idle,
};
use crate::otp::has_verification_clue;
use crate::services::{
    BlobCalls, IslandCalls, MessagesCalls, NetCalls, SecretsCalls, TimerCalls,
};
use crate::tasks::{load_mail_body_task, sync_account_task, wait_for_news_task};
use crate::view_page::{display_sender, display_subject};
use crate::wire::Waited;
use crate::{
    AccountStatus, Act, HEALTH_BANNER, Mail, NEW_BANNER, NewBannerState, PAGE, PLUGIN_ID,
    UNREAD_TRAIL,
};

pub fn sync_timer_id(email: &str) -> String {
    format!("sync:{}", account_key(email))
}

impl Mail {
    pub(crate) fn set_island_hold(&mut self, hold: bool, cx: &mut Cx<Act>) {
        if self.island_held == hold {
            return;
        }
        self.island_held = hold;
        let island = cx.service::<IslandCalls>();
        cx.send(async move {
            island
                .hold(
                    Caller::default(),
                    Hold {
                        page: PAGE.to_owned(),
                        held: hold,
                    },
                )
                .await
        });
    }

    pub(crate) fn refresh_trail(&self, cx: &mut Cx<Act>) {
        let total = self.total_enabled_unread();
        if self.mail_enabled(cx) && self.show_in_bar(cx) && total > 0 {
            let trail = Trail {
                icon: Some(IconSource::Asset("assets/icon.svg".to_owned())),
                text: total.to_string(),
                tone: Tone::Accent,
                level: Level::Active,
                name: cx.tf("page.unread", &[("count", &total)]),
                ..Trail::default()
            };
            cx.trail(UNREAD_TRAIL, &trail);
        } else {
            cx.hide_trail(UNREAD_TRAIL);
        }
    }

    pub(crate) fn refresh_new_banner(&self, cx: &mut Cx<Act>) {
        if !self.mail_enabled(cx) || !self.banner_enabled(cx) {
            cx.hide_banner(NEW_BANNER);
            return;
        }
        let Some(ref nb) = self.new_banner else {
            cx.hide_banner(NEW_BANNER);
            return;
        };
        let banner = if self.screen_locked {
            let count = nb.more_count + 1;
            Banner {
                title: cx.t("banner.newMail").to_owned(),
                body: cx.tf("banner.lockedCount", &[("count", &count)]),
                icon: Some(IconSource::Asset("assets/icon.svg".to_owned())),
                level: Level::Active,
                buttons: vec![button(cx.t("banner.read")).primary().on(Act::OpenBannerMail)],
                ..Banner::default()
            }
        } else {
            let sender = display_sender(&nb.item.sender, cx).to_owned();
            let raw_subj = display_subject(&nb.item.subject, cx);
            let body = if nb.more_count > 0 {
                cx.tf(
                    "banner.withMore",
                    &[("text", &raw_subj), ("more", &nb.more_count)],
                )
            } else {
                raw_subj.to_owned()
            };
            let mut buttons = vec![button(cx.t("banner.read")).primary().on(Act::OpenBannerMail)];
            if self.otp_enabled(cx)
                && let Some(ref code) = nb.item.otp
            {
                buttons.push(
                    button(cx.tf("reader.copyCode", &[("code", code)]))
                        .on(Act::CopyOtp(code.clone())),
                );
            }
            Banner {
                title: sender,
                body,
                icon: Some(IconSource::Asset("assets/icon.svg".to_owned())),
                level: Level::Active,
                buttons,
                ..Banner::default()
            }
        };
        cx.banner(NEW_BANNER, &banner);
    }

    pub(crate) fn refresh_health_banner(&mut self, cx: &mut Cx<Act>) {
        if !self.mail_enabled(cx) {
            self.health_banner_email = None;
            cx.hide_banner(HEALTH_BANNER);
            return;
        }
        if let Some(ref current_email) = self.health_banner_email {
            let still_valid = self
                .accounts
                .iter()
                .find(|a| &a.email == current_email)
                .is_some_and(|acc| {
                    (acc.enabled || self.effective_status(acc) == AccountStatus::AuthRequired)
                        && self
                            .runtime
                            .get(&acc.email)
                            .is_some_and(|rt| rt.health.alert_active)
                });
            if !still_valid {
                self.health_banner_email = None;
            }
        }
        if self.health_banner_email.is_none() {
            self.health_banner_email = self
                .accounts
                .iter()
                .find(|acc| {
                    (acc.enabled || self.effective_status(acc) == AccountStatus::AuthRequired)
                        && self
                            .runtime
                            .get(&acc.email)
                            .is_some_and(|rt| rt.health.alert_active)
                })
                .map(|a| a.email.clone());
        }
        let Some(ref email) = self.health_banner_email else {
            cx.hide_banner(HEALTH_BANNER);
            return;
        };
        let Some(rt) = self.runtime.get(email) else {
            cx.hide_banner(HEALTH_BANNER);
            return;
        };
        let Some(cat) = rt.health.category else {
            cx.hide_banner(HEALTH_BANNER);
            return;
        };
        let status_word = cx.t(cat.text_key());
        let tone = if cat == HealthCategory::Auth {
            Tone::Danger
        } else {
            Tone::Warn
        };
        let banner = Banner {
            title: cx.tf("banner.healthTitle", &[("email", email)]),
            body: cx.tf(
                "banner.healthDetail",
                &[
                    ("status", &status_word),
                    ("count", &rt.health.consecutive_failures),
                ],
            ),
            icon: Some(IconSource::Asset("assets/icon.svg".to_owned())),
            tone,
            level: Level::Active,
            buttons: vec![
                button(cx.t("banner.openSettings")).on(Act::OpenHealthAccount(email.clone())),
            ],
            ..Banner::default()
        };
        cx.banner(HEALTH_BANNER, &banner);
    }

    pub(crate) fn cancel_sync_timer(&self, email: &str, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerCalls>();
        let id = sync_timer_id(email);
        let hung_up = self.backend.hang_up(email);
        cx.send(async move {
            if let Some(hung_up) = hung_up {
                hung_up.await;
            }
            let _ = timer.cancel(Caller::default(), Cancel { id }).await;
            Ok(())
        });
    }

    pub(crate) fn schedule_sync_timer(&self, email: &str, millis: u64, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerCalls>();
        let id = sync_timer_id(email);
        cx.send(async move {
            timer
                .after(
                    Caller::default(),
                    After {
                        id,
                        millis,
                        notice: None,
                    },
                )
                .await
        });
    }

    pub(crate) fn clear_messages_source(&self, email: &str, cx: &mut Cx<Act>) {
        let messages = cx.service::<MessagesCalls>();
        let full_source = format!("{PLUGIN_ID}/{}", account_key(email));
        cx.send(async move {
            let _ = messages
                .clear(
                    Caller::default(),
                    Which {
                        source: Some(full_source),
                    },
                )
                .await;
            Ok(())
        });
    }

    pub(crate) fn post_items_to_messages(
        &self,
        email: &str,
        items: &[MailItem],
        alert_id: Option<&str>,
        cx: &mut Cx<Act>,
    ) {
        let messages = cx.service::<MessagesCalls>();
        let source = account_key(email);
        let name = email.to_owned();
        let posts: Vec<Post> = items
            .iter()
            .rev()
            .map(|item| {
                let title = display_sender(&item.sender, cx).to_owned();
                let mut body = display_subject(&item.subject, cx).to_owned();
                if self.otp_enabled(cx)
                    && let Some(ref code) = item.otp
                    && !body.contains(code)
                {
                    body = format!("{body} ({}: {code})", cx.t("reader.codeLabel"));
                }
                let is_alert = alert_id == Some(item.id.as_str()) && item.unread;
                Post {
                    source: source.clone(),
                    name: name.clone(),
                    id: item.id.clone(),
                    title,
                    body,
                    at_ms: item.received_at_ms.unwrap_or(0),
                    quiet: !is_alert,
                }
            })
            .collect();
        if posts.is_empty() {
            return;
        }
        cx.send(async move {
            for post in posts {
                if messages.post(Caller::default(), post).await.is_err() {
                    break;
                }
            }
            Ok(())
        });
    }

    pub(crate) fn trigger_account_sync(&mut self, email: &str, cx: &mut Cx<Act>) {
        if !self.mail_enabled(cx) {
            return;
        }
        let Some(acc) = self.accounts.iter().find(|a| a.email == email).cloned() else {
            return;
        };
        if !acc.enabled {
            return;
        }
        let rt = self.runtime.entry(acc.email.clone()).or_default();
        if rt.syncing {
            rt.needs_refresh = true;
            return;
        }
        rt.syncing = true;
        rt.needs_refresh = false;
        if matches!(rt.status, AccountStatus::Disconnected | AccountStatus::Paused) {
            rt.status = AccountStatus::Connecting;
        }
        let generation = rt.generation;
        let cached_uids: Vec<u32> = rt.items.iter().map(|m| m.uid).collect();
        let secrets = cx.service::<SecretsCalls>();
        let net = cx.service::<NetCalls>();
        let backend = self.backend.clone();
        let email_owned = acc.email;
        let email_task = email_owned.clone();
        let host_owned = acc.imap_host;
        let prev_val = acc.uid_validity;
        cx.run(
            async move {
                sync_account_task(
                    secrets,
                    net,
                    backend,
                    email_task,
                    host_owned,
                    prev_val,
                    cached_uids,
                )
                .await
            },
            move |result| Act::SyncFinished {
                email: email_owned,
                generation,
                result,
            },
        );
    }

    pub(crate) fn apply_sync_reply(
        &mut self,
        email: &str,
        reply: BackendSyncReply,
        cx: &mut Cx<Act>,
    ) -> Result<(), MailError> {
        let otp_on = self.otp_enabled(cx);
        let Some(acc_idx) = self.accounts.iter().position(|a| a.email == email) else {
            return Ok(());
        };
        let prev_validity = self.accounts[acc_idx].uid_validity;
        let prev_hw = self.accounts[acc_idx].high_water;
        let rt = self.runtime.entry(email.to_owned()).or_default();
        let had_baseline = rt.baseline_synced;
        let all_max_uid = reply.all_uids.iter().copied().max().unwrap_or(0);

        let _plan = plan_incremental_sync(
            prev_validity,
            &rt.items,
            reply.uid_validity,
            &reply.all_uids,
        );

        let applied: AppliedSync = apply_incremental_sync(
            had_baseline,
            prev_validity,
            prev_hw,
            &rt.items,
            reply.uid_validity,
            all_max_uid,
            &reply.fetched,
            otp_on,
        )
        .map_err(MailError::key)?;

        self.accounts[acc_idx].uid_validity = Some(applied.uid_validity);
        self.accounts[acc_idx].high_water = Some(applied.high_water);

        let idle_ok = server_supports_idle(&reply.capabilities);
        rt.baseline_synced = true;
        rt.syncing = false;
        rt.status = AccountStatus::Connected;
        rt.supports_idle = idle_ok;
        rt.idle_rejected = reply.idle_rejected;
        rt.unread_count = Some(reply.unseen_count);
        rt.items = applied.items.clone();
        rt.last_synced_at = Some(cx.now_ms());
        rt.error = None;
        let withdrew_health = rt.health.record_success();
        let immediate_followup = rt.needs_refresh || reply.changed_during_sync;
        rt.needs_refresh = false;
        let generation = rt.generation;
        let interval = sync_interval_ms(idle_ok, reply.idle_rejected);

        if withdrew_health {
            self.refresh_health_banner(cx);
        }

        let alert_id = applied.alert_item.as_ref().map(|m| m.id.clone());
        self.post_items_to_messages(email, &applied.items, alert_id.as_deref(), cx);

        if let Some(alert_mail) = applied.alert_item {
            let need_body_otp = otp_on
                && !self.screen_locked
                && alert_mail.otp.is_none()
                && has_verification_clue(&alert_mail.sender, &alert_mail.subject);

            match &mut self.new_banner {
                Some(existing) => {
                    let prev_different =
                        existing.item.id != alert_mail.id || existing.email != email;
                    existing.email = email.to_owned();
                    existing.item = alert_mail.clone();
                    existing.more_count = existing
                        .more_count
                        .saturating_add(usize::from(prev_different) + applied.extra_new_unread);
                }
                None => {
                    self.new_banner = Some(NewBannerState {
                        email: email.to_owned(),
                        item: alert_mail.clone(),
                        more_count: applied.extra_new_unread,
                    });
                }
            }
            self.refresh_new_banner(cx);

            if need_body_otp {
                let secrets = cx.service::<SecretsCalls>();
                let net = cx.service::<NetCalls>();
                let blob = cx.service::<BlobCalls>();
                let timer = cx.service::<TimerCalls>();
                let backend = self.backend.clone();
                let em = email.to_owned();
                let em_task = em.clone();
                let host = self.accounts[acc_idx].imap_host.clone();
                let mid = alert_mail.id;
                let mid_task = mid.clone();
                let subj = alert_mail.subject;
                let val = Some(applied.uid_validity);
                cx.run(
                    async move {
                        load_mail_body_task(
                            secrets,
                            net,
                            blob,
                            timer,
                            backend,
                            em_task,
                            host,
                            val,
                            mid_task,
                            subj,
                            false,
                            true,
                        )
                        .await
                        .ok()
                        .and_then(|loaded| loaded.found_otp)
                    },
                    move |code| Act::OtpBodyPeeked {
                        email: em,
                        id: mid,
                        generation,
                        code,
                    },
                );
            }
        }

        self.refresh_trail(cx);

        if immediate_followup {
            self.trigger_account_sync(email, cx);
        } else if idle_ok && !reply.idle_rejected && self.backend.can_wait() {
            self.wait_for_news(email, cx);
        } else {
            self.schedule_sync_timer(email, interval, cx);
        }
        Ok(())
    }

    fn wait_for_news(&mut self, email: &str, cx: &mut Cx<Act>) {
        let Some(acc) = self.accounts.iter().find(|a| a.email == email) else {
            return;
        };
        let Some(rt) = self.runtime.get_mut(email) else {
            return;
        };
        let generation = rt.generation;
        if rt.waiting.replace(generation) == Some(generation) {
            return;
        }
        let secrets = cx.service::<SecretsCalls>();
        let net = cx.service::<NetCalls>();
        let backend = self.backend.clone();
        let (email, task_email) = (acc.email.clone(), acc.email.clone());
        let host = acc.imap_host.clone();
        cx.run(
            async move { wait_for_news_task(secrets, net, backend, task_email, host).await },
            move |waited| Act::Waited {
                email,
                generation,
                waited,
            },
        );
    }

    pub(crate) fn handle_waited(
        &mut self,
        email: &str,
        generation: u64,
        waited: Waited,
        cx: &mut Cx<Act>,
    ) {
        let enabled = self.mail_enabled(cx);
        let Some(rt) = self.runtime.get_mut(email) else {
            return;
        };
        if rt.waiting == Some(generation) {
            rt.waiting = None;
        }
        if rt.generation != generation || !enabled {
            return;
        }
        match waited {
            Waited::Changed | Waited::Quiet => self.trigger_account_sync(email, cx),
            Waited::Refused => {
                rt.idle_rejected = true;
                self.schedule_sync_timer(email, POLL_FALLBACK_MS, cx);
            }
            Waited::Broken => self.schedule_sync_timer(email, retry_delay_ms(1), cx),
        }
    }

    pub(crate) fn record_sync_error(&mut self, email: &str, err: MailError, cx: &mut Cx<Act>) {
        let is_auth = err.is_auth_failure();
        let now = cx.now_ms();
        let rt = self.runtime.entry(email.to_owned()).or_default();
        rt.syncing = false;
        rt.needs_refresh = false;
        rt.status = if is_auth {
            AccountStatus::AuthRequired
        } else {
            AccountStatus::Error
        };
        rt.error = Some(err.clone());
        let should_alert = rt.health.record_failure(&err, now);
        let failures = rt.health.consecutive_failures.max(1);
        if should_alert || rt.health.alert_active {
            self.refresh_health_banner(cx);
        }
        if is_auth {
            self.cancel_sync_timer(email, cx);
        } else {
            self.schedule_sync_timer(email, retry_delay_ms(failures), cx);
        }
    }
}
