use std::collections::BTreeSet;

use fuyu_contracts_messages::Which;
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::{Cx, Surface};
use fuyu_system_input::clipboard::{Content as ClipContent, Write as ClipWrite};
use fuyu_system_integration::shell::Open as ShellOpen;

use crate::address::{account_key, parse_message_id, valid_part, web_url};
use crate::compose::{ComposeError, ComposeForm, ReplyDraft, validate_and_build_rfc822};
use crate::health::MailError;
use crate::services::{
    BlobCalls, ClipboardCalls, FsCalls, MessagesCalls, NetCalls, SecretsCalls, ShellCalls,
    TimerCalls,
};
use crate::tasks::{
    LoadedBody, fetch_reply_draft_task, load_mail_body_task, mark_all_seen_task,
    mark_single_seen_task, resanitize_html_task, save_attachment_task, send_mail_task,
};
use crate::{Act, Mail, PAGE, PLUGIN_ID, ReaderState, SavedAccount, ViewMode};

impl Mail {
    pub(crate) fn open_reader_for(&mut self, email: &str, id: &str, cx: &mut Cx<Act>) {
        if self.accounts.iter().any(|a| a.email == email) {
            self.active_email = email.to_owned();
        }
        let Some(acc) = self.current_account().cloned() else {
            return;
        };
        let rt = self.runtime.entry(acc.email.clone()).or_default();
        let generation = rt.generation;
        let item_opt = rt.items.iter().find(|m| m.id == id).cloned();

        self.set_island_hold(false, cx);
        self.compose = None;
        self.notice_key = None;
        self.mode = ViewMode::Reader;

        let allow_remote = self.remote_images_default(cx);
        let Some(item) = item_opt else {
            let err_key = if parse_message_id(id).is_err() {
                "error.badId"
            } else {
                "error.notRecent"
            };
            self.reader = Some(ReaderState {
                email: acc.email,
                id: id.to_owned(),
                sender: String::new(),
                subject: String::new(),
                received_at_ms: None,
                unread: false,
                otp: None,
                allow_remote_images: allow_remote,
                loading: false,
                reply_loading: false,
                copied: false,
                generation,
                error: Some(MailError::key(err_key)),
                action_error: None,
                saved_notice: None,
                saving_parts: BTreeSet::new(),
                saved_parts: BTreeSet::new(),
                loaded: None,
            });
            return;
        };

        self.reader = Some(ReaderState {
            email: acc.email.clone(),
            id: item.id.clone(),
            sender: item.sender.clone(),
            subject: item.subject.clone(),
            received_at_ms: item.received_at_ms,
            unread: item.unread,
            otp: item.otp.clone(),
            allow_remote_images: allow_remote,
            loading: true,
            reply_loading: false,
            copied: false,
            generation,
            error: None,
            action_error: None,
            saved_notice: None,
            saving_parts: BTreeSet::new(),
            saved_parts: BTreeSet::new(),
            loaded: None,
        });

        self.spawn_reader_load(&acc, &item.id, &item.subject, allow_remote, generation, cx);
    }

    pub(crate) fn spawn_reader_load(
        &self,
        acc: &SavedAccount,
        id: &str,
        subject: &str,
        allow_remote: bool,
        generation: u64,
        cx: &mut Cx<Act>,
    ) {
        let secrets = cx.service::<SecretsCalls>();
        let net = cx.service::<NetCalls>();
        let blob = cx.service::<BlobCalls>();
        let timer = cx.service::<TimerCalls>();
        let backend = self.backend.clone();
        let email = acc.email.clone();
        let email_task = email.clone();
        let host = acc.imap_host.clone();
        let val = acc.uid_validity;
        let mid = id.to_owned();
        let mid_task = mid.clone();
        let subj = subject.to_owned();
        let otp_on = self.otp_enabled(cx);
        cx.run(
            async move {
                load_mail_body_task(
                    secrets,
                    net,
                    blob,
                    timer,
                    backend,
                    email_task,
                    host,
                    val,
                    mid_task,
                    subj,
                    allow_remote,
                    otp_on,
                )
                .await
            },
            move |result| Act::BodyLoaded {
                email,
                id: mid,
                generation,
                result,
            },
        );
    }

    pub(crate) fn start_compose(
        &mut self,
        from_email: &str,
        reply_for: Option<String>,
        cx: &mut Cx<Act>,
    ) {
        self.notice_key = None;
        self.mode = ViewMode::Compose;
        self.compose = Some(ComposeForm {
            from: from_email.to_owned(),
            is_reply: reply_for.is_some(),
            reply_for_id: reply_for,
            ..ComposeForm::default()
        });
        self.set_island_hold(true, cx);
    }

    pub(crate) fn handle_body_loaded(
        &mut self,
        email: String,
        id: String,
        generation: u64,
        result: Result<LoadedBody, MailError>,
    ) {
        let matches_reader = self
            .reader
            .as_ref()
            .is_some_and(|r| r.email == email && r.id == id && r.generation == generation);
        if !matches_reader {
            return;
        }
        if let Some(ref mut reader) = self.reader {
            reader.loading = false;
            match result {
                Ok(loaded) => {
                    if reader.otp.is_none()
                        && let Some(ref found) = loaded.found_otp
                    {
                        reader.otp = Some(found.clone());
                        if let Some(rt) = self.runtime.get_mut(&email)
                            && let Some(item) = rt.items.iter_mut().find(|m| m.id == id)
                        {
                            item.otp = Some(found.clone());
                        }
                    }
                    reader.error = None;
                    reader.loaded = Some(loaded);
                }
                Err(err) => {
                    reader.error = Some(err);
                }
            }
        }
    }

    pub(crate) fn handle_set_reader_remote(&mut self, allow: bool, cx: &mut Cx<Act>) {
        let Some(ref mut reader) = self.reader else {
            return;
        };
        reader.allow_remote_images = allow;
        let Some(ref loaded) = reader.loaded else {
            return;
        };
        let Some(ref raw_html) = loaded.raw_html else {
            return;
        };
        let html_clone = raw_html.clone();
        let cid_clone = loaded.cid_map.clone();
        let id = reader.id.clone();
        let generation = reader.generation;
        let timer = cx.service::<TimerCalls>();
        cx.run(
            async move { resanitize_html_task(timer, html_clone, cid_clone, allow).await },
            move |body| Act::BodyResanitized {
                id,
                generation,
                allow_remote: allow,
                body,
            },
        );
    }

    pub(crate) fn handle_mark_item_read(&mut self, id: String, cx: &mut Cx<Act>) {
        let Some(acc) = self.current_account().cloned() else {
            return;
        };
        let generation = self.runtime.get(&acc.email).map_or(0, |r| r.generation);
        let secrets = cx.service::<SecretsCalls>();
        let net = cx.service::<NetCalls>();
        let backend = self.backend.clone();
        let email = acc.email;
        let email_task = email.clone();
        let host = acc.imap_host;
        let mid = id.clone();
        cx.run(
            async move {
                mark_single_seen_task(secrets, net, backend, email_task, host, mid).await
            },
            move |result| Act::SingleMarkedRead {
                email,
                id,
                generation,
                result,
            },
        );
    }

    pub(crate) fn handle_single_marked_read(
        &mut self,
        email: String,
        id: String,
        generation: u64,
        result: Result<(), MailError>,
        cx: &mut Cx<Act>,
    ) {
        let valid = self
            .runtime
            .get(&email)
            .is_some_and(|rt| rt.generation == generation);
        if !valid {
            return;
        }
        match result {
            Ok(()) => {
                let mut updated_item = None;
                if let Some(rt) = self.runtime.get_mut(&email)
                    && let Some(item) = rt.items.iter_mut().find(|m| m.id == id)
                    && item.unread
                {
                    item.unread = false;
                    rt.unread_count = Some(rt.unread_count.unwrap_or(1).saturating_sub(1));
                    updated_item = Some(item.clone());
                }
                if let Some(ref mut reader) = self.reader
                    && reader.email == email
                    && reader.id == id
                {
                    reader.unread = false;
                    reader.action_error = None;
                }
                if let Some(item) = updated_item {
                    self.post_items_to_messages(&email, &[item], None, cx);
                }
                self.refresh_trail(cx);
            }
            Err(err) => {
                if let Some(ref mut reader) = self.reader
                    && reader.email == email
                    && reader.id == id
                {
                    reader.action_error = Some(err);
                } else if let Some(rt) = self.runtime.get_mut(&email) {
                    rt.error = Some(err);
                }
            }
        }
    }

    pub(crate) fn handle_mark_all_read(&mut self, cx: &mut Cx<Act>) {
        let Some(acc) = self.current_account().cloned() else {
            return;
        };
        if !acc.enabled {
            return;
        }
        let Some(uid_validity) = acc.uid_validity else {
            return;
        };
        let generation = self.runtime.get(&acc.email).map_or(0, |r| r.generation);
        let secrets = cx.service::<SecretsCalls>();
        let net = cx.service::<NetCalls>();
        let timer = cx.service::<TimerCalls>();
        let backend = self.backend.clone();
        let email = acc.email;
        let email_task = email.clone();
        let host = acc.imap_host;
        cx.run(
            async move {
                mark_all_seen_task(
                    secrets,
                    net,
                    timer,
                    backend,
                    email_task,
                    host,
                    uid_validity,
                )
                .await
            },
            move |result| Act::AllMarkedRead {
                email,
                generation,
                result,
            },
        );
    }

    pub(crate) fn handle_all_marked_read(
        &mut self,
        email: String,
        generation: u64,
        result: Result<Vec<u32>, MailError>,
        cx: &mut Cx<Act>,
    ) {
        let valid = self
            .runtime
            .get(&email)
            .is_some_and(|rt| rt.generation == generation);
        if !valid {
            return;
        }
        match result {
            Ok(marked_uids) => {
                let marked_set: BTreeSet<u32> = marked_uids.into_iter().collect();
                if let Some(rt) = self.runtime.get_mut(&email) {
                    let mut newly_marked = 0u32;
                    for item in &mut rt.items {
                        if item.unread && marked_set.contains(&item.uid) {
                            item.unread = false;
                            newly_marked += 1;
                        }
                    }
                    let dec = (marked_set.len() as u32).max(newly_marked);
                    rt.unread_count = Some(rt.unread_count.unwrap_or(0).saturating_sub(dec));
                }
                if let Some(ref mut reader) = self.reader
                    && reader.email == email
                    && let Ok((_, uid)) = parse_message_id(&reader.id)
                    && marked_set.contains(&uid)
                {
                    reader.unread = false;
                }
                let messages = cx.service::<MessagesCalls>();
                let full_source = format!("{PLUGIN_ID}/{}", account_key(&email));
                cx.send(async move {
                    let _ = messages
                        .seen(
                            Caller::default(),
                            Which {
                                source: Some(full_source),
                            },
                        )
                        .await;
                    Ok(())
                });
                self.refresh_trail(cx);
            }
            Err(err) => {
                if let Some(rt) = self.runtime.get_mut(&email) {
                    rt.error = Some(err);
                }
            }
        }
    }

    pub(crate) fn handle_copy_clipboard(
        &self,
        text_value: String,
        unrecorded: bool,
        for_reader_body: bool,
        cx: &mut Cx<Act>,
    ) {
        let clipboard = cx.service::<ClipboardCalls>();
        cx.run(
            async move {
                clipboard
                    .write(
                        Caller::default(),
                        ClipWrite {
                            content: ClipContent::text(text_value),
                            unrecorded,
                        },
                    )
                    .await
                    .is_ok()
            },
            move |ok| Act::ClipboardDone {
                for_reader_body,
                ok,
            },
        );
    }

    pub(crate) fn handle_save_attachment(&mut self, part: String, cx: &mut Cx<Act>) {
        let Some(acc) = self.current_account().cloned() else {
            return;
        };
        let Some(ref mut reader) = self.reader else {
            return;
        };
        if !valid_part(&part) {
            reader.action_error = Some(MailError::key("error.badPart"));
            return;
        }
        let Some(att) = reader
            .loaded
            .as_ref()
            .and_then(|l| l.attachments.iter().find(|a| a.part == part))
            .cloned()
        else {
            reader.action_error = Some(MailError::key("error.noAttachment"));
            return;
        };
        reader.action_error = None;
        reader.saved_notice = None;
        reader.saving_parts.insert(part.clone());
        let id = reader.id.clone();
        let generation = reader.generation;

        let secrets = cx.service::<SecretsCalls>();
        let net = cx.service::<NetCalls>();
        let blob = cx.service::<BlobCalls>();
        let fs = cx.service::<FsCalls>();
        let shell = cx.service::<ShellCalls>();
        let backend = self.backend.clone();
        let email = acc.email;
        let host = acc.imap_host;
        let mid = id.clone();
        let part_clone = part.clone();
        cx.run(
            async move {
                save_attachment_task(
                    secrets,
                    net,
                    blob,
                    fs,
                    shell,
                    backend,
                    email,
                    host,
                    mid,
                    part_clone,
                    att.name,
                    att.size_bytes,
                )
                .await
            },
            move |result| Act::AttachmentSaved {
                id,
                part,
                generation,
                result,
            },
        );
    }

    pub(crate) fn handle_open_url(&self, target: String, cx: &mut Cx<Act>) {
        let shell = cx.service::<ShellCalls>();
        cx.run(
            async move {
                shell
                    .open(Caller::default(), ShellOpen { target })
                    .await
                    .is_ok()
            },
            Act::ShellOpened,
        );
    }

    pub(crate) fn handle_open_webmail(&self, cx: &mut Cx<Act>) {
        let target = web_url(self.current_account().map(|a| a.email.as_str()));
        cx.post(Act::OpenUrl(target));
    }

    pub(crate) fn handle_start_reply(&mut self, cx: &mut Cx<Act>) {
        let Some(acc) = self.current_account().cloned() else {
            return;
        };
        let Some(ref mut reader) = self.reader else {
            return;
        };
        reader.reply_loading = true;
        reader.action_error = None;
        let id = reader.id.clone();
        let generation = reader.generation;
        let is_multipart = reader.loaded.as_ref().is_some_and(|l| l.is_multipart);
        let secrets = cx.service::<SecretsCalls>();
        let net = cx.service::<NetCalls>();
        let backend = self.backend.clone();
        let email = acc.email;
        let email_task = email.clone();
        let host = acc.imap_host;
        let mid = id.clone();
        cx.run(
            async move {
                fetch_reply_draft_task(
                    secrets,
                    net,
                    backend,
                    email_task,
                    host,
                    mid,
                    is_multipart,
                )
                .await
            },
            move |result| Act::ReplyDraftLoaded {
                email,
                id,
                generation,
                result,
            },
        );
    }

    pub(crate) fn handle_reply_draft_loaded(
        &mut self,
        email: String,
        id: String,
        generation: u64,
        result: Result<ReplyDraft, MailError>,
        cx: &mut Cx<Act>,
    ) {
        let still_on_that_mail = self.mode == ViewMode::Reader
            && self
                .reader
                .as_ref()
                .is_some_and(|r| r.email == email && r.id == id && r.generation == generation);
        if !still_on_that_mail {
            return;
        }
        if let Some(ref mut reader) = self.reader {
            reader.reply_loading = false;
        }
        match result {
            Ok(draft) => {
                self.mode = ViewMode::Compose;
                self.compose = Some(ComposeForm {
                    from: email,
                    to: draft.to.clone(),
                    cc: String::new(),
                    subject: draft.subject.clone(),
                    body: String::new(),
                    is_reply: true,
                    reply_for_id: Some(id),
                    thread: Some(draft.thread),
                    sending: false,
                    error_key: None,
                    error_arg: None,
                });
                self.set_island_hold(true, cx);
                let page = Surface::page(PAGE);
                cx.edit(&page, "compose-to", Edit::Set(draft.to));
                cx.edit(&page, "compose-subject", Edit::Set(draft.subject));
            }
            Err(err) => {
                if let Some(ref mut reader) = self.reader {
                    reader.action_error = Some(err);
                }
            }
        }
    }

    pub(crate) fn handle_submit_compose(&mut self, cx: &mut Cx<Act>) {
        let Some(ref mut compose) = self.compose else {
            return;
        };
        if compose.sending {
            return;
        }
        let from_email = compose.from.clone();
        let Some(acc) = self.accounts.iter().find(|a| a.email == from_email).cloned() else {
            compose.error_key = Some("error.connect");
            return;
        };
        let prepared = match validate_and_build_rfc822(&from_email, compose) {
            Ok(p) => p,
            Err(ComposeError::Key(k)) => {
                compose.error_key = Some(k);
                compose.error_arg = None;
                return;
            }
            Err(ComposeError::BadRecipient(bad)) => {
                compose.error_key = Some("error.recipient");
                compose.error_arg = Some(bad);
                return;
            }
        };
        compose.sending = true;
        compose.error_key = None;
        compose.error_arg = None;

        let secrets = cx.service::<SecretsCalls>();
        let net = cx.service::<NetCalls>();
        let backend = self.backend.clone();
        let host = acc.imap_host;
        let from_copy = from_email.clone();
        cx.run(
            async move { send_mail_task(secrets, net, backend, from_copy, host, prepared).await },
            move |result| Act::SendFinished {
                from: from_email,
                result,
            },
        );
    }

    pub(crate) fn handle_send_finished(
        &mut self,
        from: String,
        result: Result<(), MailError>,
        cx: &mut Cx<Act>,
    ) {
        let matches_compose = self
            .compose
            .as_ref()
            .is_some_and(|c| c.from == from && c.sending);
        if !matches_compose {
            return;
        }
        match result {
            Ok(()) => {
                self.compose = None;
                self.set_island_hold(false, cx);
                self.notice_key = Some("compose.sent");
                self.mode = if self.reader.is_some() {
                    ViewMode::Reader
                } else {
                    ViewMode::Inbox
                };
            }
            Err(err) => {
                if let Some(ref mut compose) = self.compose {
                    compose.sending = false;
                    compose.error_key = Some(match err.code_key() {
                        "error.smtpRefused" => "error.smtpRefused",
                        "error.codeMissing" => "error.codeMissing",
                        "error.readCode" => "error.readCode",
                        "error.rateLimited" => "error.rateLimited",
                        "error.proxyTls" => "error.proxyTls",
                        "error.timeout" => "error.timeout",
                        "error.offline" => "error.offline",
                        "error.transportMissing" => "error.transportMissing",
                        _ => "error.sendFailed",
                    });
                }
            }
        }
    }
}
