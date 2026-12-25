use std::collections::BTreeMap;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{Id as BlobId, Read as BlobRead, Save as BlobSave};
use fuyu_system_data::fs::{Stat as FsStat, State as FsState};
use fuyu_system_integration::shell::Reveal;
use fuyu_system_machine::secrets::{Get as SecretGet, Remove as SecretRemove, Set as SecretSet};
use serde::{Deserialize, Serialize};

use crate::address::{
    account_key, parse_message_id, server_address, smtp_server, valid_part,
};
use crate::backend::{
    AccountEndpoint, AttachmentRequest, BackendBodyReply, BackendFailure, BackendSlot,
    BackendSyncReply, BodyRequest, InlineRequest, MarkSeenRequest, ReplyHeadersRequest,
    SearchUnseenRequest, SmtpSendRequest, StoreSeenBatchRequest, SyncRequest,
};
use crate::compose::{PreparedMail, ReplyDraft, reply_draft_from_headers};
use crate::health::{
    MailError, check_proxy_supported, classify_error, pick_best_attempt_error,
};
use crate::html::{
    MAX_ATTACHMENT_BYTES, MAX_BODY_BYTES, MAX_INLINE_IMAGE_BYTES, MAX_INLINE_IMAGES,
    MAX_INLINE_TOTAL_BYTES, SanitizedBody, cid_references, normalize_cid, render_plain_body,
    sanitize_html,
};
use crate::imap::{
    AttachmentMeta, InlinePartSpec, consume_id_reply, merge_fetch_fragments, missing_inline_parts,
    select_parts_from_bodystructure, server_supports_id, store_seen_batches,
};
use crate::mime::{
    decode_transfer_encoding, numbered_file_name, parse_headers, safe_file_name,
};
use crate::otp::find_otp;
use crate::services::{Blob, Fs, Net, Pacer, Secrets, Shell, Timer};

const CHUNK_READ_BYTES: u64 = 128 * 1024;
const MAX_NAME_ATTEMPTS: usize = 999;
const STAT_BATCH_SIZE: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadedBody {
    pub raw_html: Option<String>,
    pub cid_map: BTreeMap<String, String>,
    pub body: SanitizedBody,
    pub attachments: Vec<AttachmentMeta>,
    pub is_multipart: bool,
    pub found_otp: Option<String>,
}

fn map_failure(
    failure: BackendFailure,
    imap_or_smtp_server: &str,
    default_port: u16,
    via_proxy: bool,
    is_smtp: bool,
    secret: &str,
) -> MailError {
    let (host, parsed_port) = server_address(imap_or_smtp_server);
    let port = if is_smtp { default_port } else { parsed_port };
    match failure {
        BackendFailure::Classified(err) => err,
        BackendFailure::Attempts(list) => pick_best_attempt_error(&list),
        BackendFailure::Raw {
            step,
            message,
            via_proxy: vp,
        } => classify_error(
            &step,
            &message,
            host,
            port,
            via_proxy || vp,
            is_smtp,
            &[secret],
        ),
    }
}

async fn read_secret_and_proxy(
    secrets: &Arc<dyn Secrets>,
    net: &Arc<dyn Net>,
    email: &str,
    imap_server: &str,
) -> Result<AccountEndpoint, MailError> {
    let key = account_key(email);
    let secret = match secrets
        .get(
            Caller::default(),
            SecretGet {
                name: key,
                plugin: None,
            },
        )
        .await
    {
        Ok(found) => found.value,
        Err(err) if err.code == Failure::NOT_FOUND => return Err(MailError::key("error.codeMissing")),
        Err(_) => return Err(MailError::key("error.readCode")),
    };
    let (host, _) = server_address(imap_server);
    let proxy = net
        .proxy_for(Caller::default(), format!("https://{host}"))
        .await
        .ok()
        .flatten();
    check_proxy_supported(proxy.as_deref())?;
    Ok(AccountEndpoint {
        email: email.to_owned(),
        imap_server: imap_server.to_owned(),
        secret,
        proxy,
    })
}

pub async fn connect_account_task(
    secrets: Arc<dyn Secrets>,
    net: Arc<dyn Net>,
    backend: BackendSlot,
    email: String,
    imap_server: String,
    code: String,
    had_existing_account: bool,
) -> Result<BackendSyncReply, MailError> {
    let key = account_key(&email);
    if secrets
        .set(
            Caller::default(),
            SecretSet {
                name: key.clone(),
                value: code.clone(),
            },
        )
        .await
        .is_err()
    {
        return Err(MailError::key("error.saveCode"));
    }

    let cleanup_on_first_fail = |secrets: Arc<dyn Secrets>, key: String| async move {
        if !had_existing_account {
            let _ = secrets.remove(Caller::default(), SecretRemove { name: key }).await;
        }
    };

    let (host, _) = server_address(&imap_server);
    let proxy = net
        .proxy_for(Caller::default(), format!("https://{host}"))
        .await
        .ok()
        .flatten();
    if let Err(err) = check_proxy_supported(proxy.as_deref()) {
        cleanup_on_first_fail(secrets, key).await;
        return Err(err);
    }

    let Some(driver) = backend.get() else {
        cleanup_on_first_fail(secrets, key).await;
        return Err(MailError::key("error.transportMissing"));
    };

    let via_proxy = proxy.is_some();
    let req = SyncRequest {
        endpoint: AccountEndpoint {
            email,
            imap_server: imap_server.clone(),
            secret: code.clone(),
            proxy,
        },
        cached_uid_validity: None,
        cached_uids: Vec::new(),
    };
    match driver.sync(req) {
        Ok(reply) => {
            if server_supports_id(&reply.capabilities)
                && !reply.id_reply_lines.is_empty()
                && let Err(raw_id_err) = consume_id_reply("A1", &reply.id_reply_lines)
            {
                cleanup_on_first_fail(secrets, key).await;
                let (h, p) = server_address(&imap_server);
                return Err(classify_error("IMAP ID", &raw_id_err, h, p, via_proxy, false, &[&code]));
            }
            Ok(reply)
        }
        Err(fail) => {
            cleanup_on_first_fail(secrets, key).await;
            Err(map_failure(fail, &imap_server, 993, via_proxy, false, &code))
        }
    }
}

pub async fn sync_account_task(
    secrets: Arc<dyn Secrets>,
    net: Arc<dyn Net>,
    backend: BackendSlot,
    email: String,
    imap_server: String,
    cached_uid_validity: Option<u32>,
    cached_uids: Vec<u32>,
) -> Result<BackendSyncReply, MailError> {
    let endpoint = read_secret_and_proxy(&secrets, &net, &email, &imap_server).await?;
    let Some(driver) = backend.get() else {
        return Err(MailError::key("error.transportMissing"));
    };
    let via_proxy = endpoint.proxy.is_some();
    let secret = endpoint.secret.clone();
    let reply = driver
        .sync(SyncRequest {
            endpoint,
            cached_uid_validity,
            cached_uids,
        })
        .map_err(|f| map_failure(f, &imap_server, 993, via_proxy, false, &secret))?;
    if server_supports_id(&reply.capabilities)
        && !reply.id_reply_lines.is_empty()
        && let Err(raw_id_err) = consume_id_reply("A1", &reply.id_reply_lines)
    {
        let (h, p) = server_address(&imap_server);
        return Err(classify_error("IMAP ID", &raw_id_err, h, p, via_proxy, false, &[&secret]));
    }
    Ok(reply)
}

async fn read_blob_checked(
    blob: &Arc<dyn Blob>,
    pacer: &mut Pacer,
    blob_id: u64,
    limit: u64,
    over_key: &'static str,
) -> Result<Vec<u8>, MailError> {
    let size = match blob.size(Caller::default(), BlobId { id: blob_id }).await {
        Ok(sz) => sz,
        Err(_) => return Err(MailError::key("error.bodyDecode")),
    };
    if size > limit {
        let _ = blob.release(Caller::default(), BlobId { id: blob_id }).await;
        return Err(MailError::key(over_key));
    }
    let mut out = Vec::with_capacity(size as usize);
    let mut offset = 0u64;
    while offset < size {
        let piece = blob
            .read(
                Caller::default(),
                BlobRead {
                    id: blob_id,
                    offset,
                    length: Some(CHUNK_READ_BYTES),
                },
            )
            .await;
        let Ok(bytes) = piece else {
            let _ = blob.release(Caller::default(), BlobId { id: blob_id }).await;
            return Err(MailError::key("error.bodyPartial"));
        };
        if bytes.0.is_empty() {
            break;
        }
        pacer.spend(bytes.0.len()).await;
        offset = offset.saturating_add(bytes.0.len() as u64);
        out.extend_from_slice(&bytes.0);
    }
    let _ = blob.release(Caller::default(), BlobId { id: blob_id }).await;
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub async fn load_mail_body_task(
    secrets: Arc<dyn Secrets>,
    net: Arc<dyn Net>,
    blob: Arc<dyn Blob>,
    timer: Arc<dyn Timer>,
    backend: BackendSlot,
    email: String,
    imap_server: String,
    expected_uid_validity: Option<u32>,
    message_id: String,
    subject: String,
    allow_remote_images: bool,
    otp_enabled: bool,
) -> Result<LoadedBody, MailError> {
    let (uid_validity, uid) = parse_message_id(&message_id).map_err(MailError::key)?;
    if let Some(current_val) = expected_uid_validity
        && current_val != uid_validity
    {
        return Err(MailError::key("error.inboxChanged"));
    }
    let endpoint = read_secret_and_proxy(&secrets, &net, &email, &imap_server).await?;
    let Some(driver) = backend.get() else {
        return Err(MailError::key("error.transportMissing"));
    };
    let via_proxy = endpoint.proxy.is_some();
    let secret = endpoint.secret.clone();

    let reply: BackendBodyReply = driver
        .fetch_body(BodyRequest {
            endpoint: endpoint.clone(),
            uid_validity,
            uid,
        })
        .map_err(|f| map_failure(f, &imap_server, 993, via_proxy, false, &secret))?;

    let mut pacer = Pacer::new(timer);
    let parsed_structure = reply
        .bodystructure
        .as_deref()
        .and_then(select_parts_from_bodystructure);

    let mut is_html = reply.is_html;
    let mut transfer_encoding = reply.transfer_encoding.clone();
    let mut is_multipart = !reply.attachments.is_empty() || !reply.inline_specs.is_empty();
    let mut inline_specs: Vec<InlinePartSpec> = reply.inline_specs.clone();
    let mut attachments: Vec<AttachmentMeta> = reply.attachments.clone();

    if let Some(sel) = parsed_structure {
        if let Some(body_part) = sel.body {
            if body_part.size_bytes > MAX_BODY_BYTES {
                if let Some(bid) = reply.body_blob_id {
                    let _ = blob.release(Caller::default(), BlobId { id: bid }).await;
                }
                return Err(MailError::key("error.bodyOver"));
            }
            is_html = body_part.is_html;
            is_multipart = body_part.is_multipart;
            if transfer_encoding.is_empty() {
                transfer_encoding = body_part.encoding;
            }
        } else if reply.body_blob_id.is_none() && reply.fragments.is_empty() {
            return Err(MailError::key("error.noText"));
        }
        if inline_specs.is_empty() {
            inline_specs = sel.inline_parts;
        }
        if attachments.is_empty() {
            attachments = sel.attachments;
        }
    }
    attachments.truncate(crate::imap::MAX_ATTACHMENTS);

    let mut cid_map: BTreeMap<String, String> = BTreeMap::new();
    let mut inline_used = 0u64;

    let raw_body_bytes = if let Some(blob_id) = reply.body_blob_id {
        read_blob_checked(&blob, &mut pacer, blob_id, MAX_BODY_BYTES, "error.bodyOver").await?
    } else if !reply.fragments.is_empty() {
        let merged = merge_fetch_fragments(uid, &reply.fragments);
        let body_bytes = merged
            .sections
            .get("BODY[TEXT]")
            .or_else(|| merged.sections.get("BODY.PEEK[TEXT]"))
            .or_else(|| merged.sections.get("BODY[1]"))
            .or_else(|| merged.sections.get("BODY.PEEK[1]"))
            .or_else(|| merged.sections.values().next())
            .cloned()
            .ok_or_else(|| MailError::key("error.noText"))?;
        if (body_bytes.len() as u64) > MAX_BODY_BYTES {
            return Err(MailError::key("error.bodyOver"));
        }
        pacer.spend(body_bytes.len()).await;

        for spec in inline_specs.iter().take(MAX_INLINE_IMAGES) {
            let key_a = format!("BODY[{}]", spec.part.to_ascii_uppercase());
            let key_b = format!("BODY.PEEK[{}]", spec.part.to_ascii_uppercase());
            if let Some(raw_img) = merged.sections.get(&key_a).or_else(|| merged.sections.get(&key_b))
                && let Ok(decoded) = decode_transfer_encoding(&spec.encoding, raw_img)
                && (decoded.len() as u64) <= MAX_INLINE_IMAGE_BYTES
                && inline_used.saturating_add(decoded.len() as u64) <= MAX_INLINE_TOTAL_BYTES
            {
                inline_used = inline_used.saturating_add(decoded.len() as u64);
                let data_uri = format!("data:{};base64,{}", spec.mime_type, STANDARD.encode(&decoded));
                cid_map.insert(normalize_cid(&spec.cid), data_uri);
            }
        }

        for missing_part in missing_inline_parts(&inline_specs, &merged) {
            if cid_map.len() >= MAX_INLINE_IMAGES {
                break;
            }
            if let Some(spec) = inline_specs.iter().find(|s| s.part == missing_part)
                && let Ok((mime, bid)) = driver.fetch_inline(InlineRequest {
                    endpoint: endpoint.clone(),
                    uid_validity,
                    uid,
                    part: missing_part,
                })
                && let Ok(img_bytes) =
                    read_blob_checked(&blob, &mut pacer, bid, MAX_INLINE_IMAGE_BYTES, "error.bodyOver").await
                && inline_used.saturating_add(img_bytes.len() as u64) <= MAX_INLINE_TOTAL_BYTES
            {
                inline_used = inline_used.saturating_add(img_bytes.len() as u64);
                let m = if mime.is_empty() { &spec.mime_type } else { &mime };
                let data_uri = format!("data:{m};base64,{}", STANDARD.encode(&img_bytes));
                cid_map.insert(normalize_cid(&spec.cid), data_uri);
            }
        }

        body_bytes
    } else {
        for (_, _, bid) in &reply.inline_blobs {
            let _ = blob.release(Caller::default(), BlobId { id: *bid }).await;
        }
        return Err(MailError::key("error.noText"));
    };

    let decoded_bytes =
        decode_transfer_encoding(&transfer_encoding, &raw_body_bytes).map_err(MailError::key)?;
    let decoded_text = String::from_utf8_lossy(&decoded_bytes).into_owned();
    if decoded_text.trim().is_empty() && attachments.is_empty() {
        for (_, _, bid) in &reply.inline_blobs {
            let _ = blob.release(Caller::default(), BlobId { id: *bid }).await;
        }
        return Err(MailError::key("error.noText"));
    }

    let wanted_cids = if is_html {
        cid_references(&decoded_text)
    } else {
        Vec::new()
    };

    for (cid, mime, bid) in reply.inline_blobs {
        let norm = normalize_cid(&cid);
        if cid_map.len() >= MAX_INLINE_IMAGES
            || (!wanted_cids.is_empty() && !wanted_cids.contains(&norm))
        {
            let _ = blob.release(Caller::default(), BlobId { id: bid }).await;
            continue;
        }
        if let Ok(bytes) =
            read_blob_checked(&blob, &mut pacer, bid, MAX_INLINE_IMAGE_BYTES, "error.bodyOver").await
            && inline_used.saturating_add(bytes.len() as u64) <= MAX_INLINE_TOTAL_BYTES
        {
            inline_used = inline_used.saturating_add(bytes.len() as u64);
            let data_uri = format!("data:{mime};base64,{}", STANDARD.encode(&bytes));
            cid_map.insert(norm, data_uri);
        }
    }

    let (raw_html, sanitized) = if is_html {
        let body = sanitize_html(&decoded_text, allow_remote_images, &cid_map, &mut pacer).await;
        (Some(decoded_text), body)
    } else {
        (None, render_plain_body(&decoded_text))
    };

    let found_otp = otp_enabled
        .then(|| find_otp(&subject, &sanitized.plain_text))
        .flatten();

    Ok(LoadedBody {
        raw_html,
        cid_map,
        body: sanitized,
        attachments,
        is_multipart,
        found_otp,
    })
}

pub async fn resanitize_html_task(
    timer: Arc<dyn Timer>,
    raw_html: String,
    cid_map: BTreeMap<String, String>,
    allow_remote_images: bool,
) -> SanitizedBody {
    let mut pacer = Pacer::new(timer);
    sanitize_html(&raw_html, allow_remote_images, &cid_map, &mut pacer).await
}

#[allow(clippy::too_many_arguments)]
pub async fn save_attachment_task(
    secrets: Arc<dyn Secrets>,
    net: Arc<dyn Net>,
    blob: Arc<dyn Blob>,
    fs: Arc<dyn Fs>,
    shell: Arc<dyn Shell>,
    backend: BackendSlot,
    email: String,
    imap_server: String,
    message_id: String,
    part: String,
    raw_name: String,
    expected_size: u64,
) -> Result<String, MailError> {
    if !valid_part(&part) {
        return Err(MailError::key("error.badPart"));
    }
    if expected_size > MAX_ATTACHMENT_BYTES {
        return Err(MailError::key("error.attachmentLarge"));
    }
    let (uid_validity, uid) = parse_message_id(&message_id).map_err(MailError::key)?;
    let endpoint = read_secret_and_proxy(&secrets, &net, &email, &imap_server).await?;
    let Some(driver) = backend.get() else {
        return Err(MailError::key("error.transportMissing"));
    };
    let via_proxy = endpoint.proxy.is_some();
    let secret = endpoint.secret.clone();

    let blob_id = driver
        .fetch_attachment(AttachmentRequest {
            endpoint,
            uid_validity,
            uid,
            part,
        })
        .map_err(|f| map_failure(f, &imap_server, 993, via_proxy, false, &secret))?;

    let actual_size = match blob.size(Caller::default(), BlobId { id: blob_id }).await {
        Ok(sz) => sz,
        Err(_) => {
            let _ = blob.release(Caller::default(), BlobId { id: blob_id }).await;
            return Err(MailError::key("error.attachmentDecode"));
        }
    };
    if actual_size > MAX_ATTACHMENT_BYTES {
        let _ = blob.release(Caller::default(), BlobId { id: blob_id }).await;
        return Err(MailError::key("error.attachmentLarge"));
    }

    let dirs = fs
        .known_dirs(Caller::default(), ())
        .await
        .map_err(|_| MailError::key("error.noDownloads"))?;
    let Some(downloads_raw) = dirs.downloads.filter(|d| !d.trim().is_empty()) else {
        let _ = blob.release(Caller::default(), BlobId { id: blob_id }).await;
        return Err(MailError::key("error.noDownloads"));
    };
    let downloads = downloads_raw.replace('\\', "/").trim_end_matches('/').to_owned();
    let clean_name = safe_file_name(&raw_name);

    let mut chosen_path = None;
    let mut attempt = 1usize;
    while attempt <= MAX_NAME_ATTEMPTS && chosen_path.is_none() {
        let end = (attempt + STAT_BATCH_SIZE - 1).min(MAX_NAME_ATTEMPTS);
        let batch_paths: Vec<String> = (attempt..=end)
            .map(|n| format!("{downloads}/{}", numbered_file_name(&clean_name, n)))
            .collect();
        let statuses = match fs
            .stat(
                Caller::default(),
                FsStat {
                    paths: batch_paths.clone(),
                },
            )
            .await
        {
            Ok(st) => st,
            Err(_) => {
                let _ = blob.release(Caller::default(), BlobId { id: blob_id }).await;
                return Err(MailError::key("error.fileWrite"));
            }
        };
        for (path, status) in batch_paths.into_iter().zip(statuses) {
            if status.state == FsState::Missing {
                chosen_path = Some(path);
                break;
            }
        }
        attempt = end + 1;
    }

    let Some(target_path) = chosen_path else {
        let _ = blob.release(Caller::default(), BlobId { id: blob_id }).await;
        return Err(MailError::key("error.tooManyNames"));
    };

    let saved = match blob
        .save(
            Caller::default(),
            BlobSave {
                id: blob_id,
                path: target_path,
            },
        )
        .await
    {
        Ok(s) => s,
        Err(_) => {
            let _ = blob.release(Caller::default(), BlobId { id: blob_id }).await;
            return Err(MailError::key("error.fileWrite"));
        }
    };
    let _ = blob.release(Caller::default(), BlobId { id: blob_id }).await;
    let _ = shell
        .reveal(
            Caller::default(),
            Reveal {
                paths: vec![saved.path.clone()],
            },
        )
        .await;
    Ok(saved.path)
}

pub async fn fetch_reply_draft_task(
    secrets: Arc<dyn Secrets>,
    net: Arc<dyn Net>,
    backend: BackendSlot,
    email: String,
    imap_server: String,
    message_id: String,
    is_multipart: bool,
) -> Result<ReplyDraft, MailError> {
    let (uid_validity, uid) = parse_message_id(&message_id).map_err(MailError::key)?;
    let endpoint = read_secret_and_proxy(&secrets, &net, &email, &imap_server).await?;
    let Some(driver) = backend.get() else {
        return Err(MailError::key("error.transportMissing"));
    };
    let via_proxy = endpoint.proxy.is_some();
    let secret = endpoint.secret.clone();
    let raw_headers = driver
        .fetch_reply_headers(ReplyHeadersRequest {
            endpoint,
            uid_validity,
            uid,
            is_multipart,
        })
        .map_err(|f| map_failure(f, &imap_server, 993, via_proxy, false, &secret))?;
    let parsed = parse_headers(&raw_headers);
    reply_draft_from_headers(&parsed).map_err(MailError::key)
}

pub async fn mark_single_seen_task(
    secrets: Arc<dyn Secrets>,
    net: Arc<dyn Net>,
    backend: BackendSlot,
    email: String,
    imap_server: String,
    message_id: String,
) -> Result<(), MailError> {
    let (uid_validity, uid) = parse_message_id(&message_id).map_err(MailError::key)?;
    let endpoint = read_secret_and_proxy(&secrets, &net, &email, &imap_server).await?;
    let Some(driver) = backend.get() else {
        return Err(MailError::key("error.transportMissing"));
    };
    let via_proxy = endpoint.proxy.is_some();
    let secret = endpoint.secret.clone();
    driver
        .mark_seen(MarkSeenRequest {
            endpoint,
            uid_validity,
            uid,
        })
        .map_err(|f| map_failure(f, &imap_server, 993, via_proxy, false, &secret))
}

pub async fn mark_all_seen_task(
    secrets: Arc<dyn Secrets>,
    net: Arc<dyn Net>,
    timer: Arc<dyn Timer>,
    backend: BackendSlot,
    email: String,
    imap_server: String,
    uid_validity: u32,
) -> Result<Vec<u32>, MailError> {
    let endpoint = read_secret_and_proxy(&secrets, &net, &email, &imap_server).await?;
    let Some(driver) = backend.get() else {
        return Err(MailError::key("error.transportMissing"));
    };
    let via_proxy = endpoint.proxy.is_some();
    let secret = endpoint.secret.clone();
    let unseen_uids = driver
        .search_unseen(SearchUnseenRequest {
            endpoint: endpoint.clone(),
            uid_validity,
        })
        .map_err(|f| map_failure(f, &imap_server, 993, via_proxy, false, &secret))?;

    if unseen_uids.is_empty() {
        return Ok(Vec::new());
    }

    let mut pacer = Pacer::new(timer);
    let batches = store_seen_batches(&unseen_uids);
    let mut marked = Vec::with_capacity(unseen_uids.len());
    for batch in batches {
        driver
            .store_seen_batch(StoreSeenBatchRequest {
                endpoint: endpoint.clone(),
                uid_validity,
                uids: batch.clone(),
            })
            .map_err(|f| map_failure(f, &imap_server, 993, via_proxy, false, &secret))?;
        pacer.spend(batch.len().saturating_mul(64)).await;
        marked.extend_from_slice(&batch);
    }
    Ok(marked)
}

pub async fn send_mail_task(
    secrets: Arc<dyn Secrets>,
    net: Arc<dyn Net>,
    backend: BackendSlot,
    email: String,
    imap_server: String,
    prepared: PreparedMail,
) -> Result<(), MailError> {
    let (smtp_host, smtp_port) = smtp_server(&email, &imap_server);
    let key = account_key(&email);
    let secret = match secrets
        .get(
            Caller::default(),
            SecretGet {
                name: key,
                plugin: None,
            },
        )
        .await
    {
        Ok(found) => found.value,
        Err(err) if err.code == Failure::NOT_FOUND => return Err(MailError::key("error.codeMissing")),
        Err(_) => return Err(MailError::key("error.readCode")),
    };
    let proxy = net
        .proxy_for(Caller::default(), format!("https://{smtp_host}"))
        .await
        .ok()
        .flatten();
    check_proxy_supported(proxy.as_deref())?;

    let Some(driver) = backend.get() else {
        return Err(MailError::key("error.transportMissing"));
    };
    let via_proxy = proxy.is_some();
    let mut recipients = prepared.to;
    recipients.extend(prepared.cc);

    driver
        .send_smtp(SmtpSendRequest {
            endpoint: AccountEndpoint {
                email: email.clone(),
                imap_server,
                secret: secret.clone(),
                proxy,
            },
            smtp_host: smtp_host.clone(),
            smtp_port,
            from: prepared.from,
            recipients,
            rfc822: prepared.rfc822,
        })
        .map_err(|f| map_failure(f, &smtp_host, smtp_port, via_proxy, true, &secret))
}
