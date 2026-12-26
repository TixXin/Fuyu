use fuyu_system_net::tls::{Decode, Kept};

use super::Wire;
use super::session::{Fetched, Reply, Said, Session, numbered, refuse, untagged};
use super::words::in_utf8;
use crate::backend::{BackendBodyReply, BackendSyncReply, SyncRequest};
use crate::html::{MAX_ATTACHMENT_BYTES, MAX_BODY_BYTES};
use crate::imap::{
    FetchFragment, MAX_INBOX_ITEMS, RawUidSummary, SelectedMailParts, Sexp, body_section_for_part,
    select_parts, uid_set,
};
use crate::mime::parse_mail_date;

const HEADER: &str = "BODY.PEEK[HEADER]<0.65536>";

fn how(encoding: &str) -> Decode {
    match encoding.trim().to_ascii_lowercase().as_str() {
        "base64" => Decode::Base64,
        "quoted-printable" => Decode::QuotedPrintable,
        _ => Decode::None,
    }
}

async fn fetched(wire: &Wire, replies: Vec<Reply>) -> Vec<Fetched> {
    let mut pacer = wire.pacer();
    let mut found = Vec::new();
    for reply in replies {
        if !matches!(numbered(&reply.text), Some((_, word, _)) if word == "FETCH") {
            continue;
        }
        pacer.spend(reply.text.len()).await;
        found.extend(Fetched::read(&in_utf8(&wire.charset, reply.text).await));
    }
    found
}

fn summary(message: &Fetched) -> RawUidSummary {
    let text = |name: &str| message.item(name).and_then(Sexp::as_str);
    RawUidSummary {
        uid: message.uid,
        seen: message.seen(),
        internal_date_ms: text("INTERNALDATE").and_then(parse_mail_date),
        raw_headers: text("BODY[").map(str::to_owned),
    }
}

fn moved(replies: &[Reply], exists: u32) -> bool {
    replies.iter().any(|reply| match numbered(&reply.text) {
        Some((count, word, _)) => word == "EXPUNGE" || (word == "EXISTS" && count != exists),
        None => false,
    })
}

pub async fn sync(
    session: &mut Session,
    wire: &Wire,
    request: &SyncRequest,
) -> Said<(BackendSyncReply, u32)> {
    let inbox = session.open_inbox(false, None).await?;
    let unseen_count = session.unseen().await?;
    let same = request.cached_uid_validity == Some(inbox.validity);
    let mut changed = false;
    let mut found: Vec<RawUidSummary> = Vec::new();
    if inbox.exists > 0 {
        let first = inbox.exists.saturating_sub(MAX_INBOX_ITEMS as u32 - 1).max(1);
        let header = if same { "" } else { HEADER };
        let what = format!("(UID FLAGS INTERNALDATE {header}").trim_end().to_owned();
        let command = format!("FETCH {first}:{} {what})", inbox.exists);
        let replies = session.command("FETCH", &command).await?;
        changed |= moved(&replies, inbox.exists);
        found = fetched(wire, replies).await.iter().map(summary).collect();
        let known = |uid: &u32| request.cached_uids.contains(uid);
        let missing = found.iter().map(|message| message.uid);
        let missing: Vec<u32> = missing.filter(|uid| same && !known(uid)).collect();
        if !missing.is_empty() {
            let command = format!("UID FETCH {} ({HEADER} UID FLAGS INTERNALDATE)", uid_set(&missing));
            let replies = session.command("UID FETCH", &command).await?;
            changed |= moved(&replies, inbox.exists);
            let more: Vec<_> = fetched(wire, replies).await.iter().map(summary).collect();
            found.retain(|message| known(&message.uid));
            found.extend(more.into_iter().filter(|message| message.raw_headers.is_some()));
        }
        found.sort_by_key(|message| std::cmp::Reverse(message.uid));
        found.dedup_by_key(|message| message.uid);
        let expected = inbox.exists.min(MAX_INBOX_ITEMS as u32) as usize;
        if found.len() < expected && !changed {
            return refuse("error.bodyPartial");
        }
    }
    let reply = BackendSyncReply {
        capabilities: session.capabilities.clone(),
        id_reply_lines: Vec::new(),
        uid_validity: inbox.validity,
        all_uids: found.iter().map(|message| message.uid).collect(),
        unseen_count,
        fetched: found,
        idle_rejected: false,
        changed_during_sync: changed,
    };
    Ok((reply, inbox.exists))
}

async fn parts(session: &mut Session, wire: &Wire, uid: u32) -> Said<SelectedMailParts> {
    let command = format!("UID FETCH {uid} (UID BODYSTRUCTURE)");
    let replies = session.command("BODYSTRUCTURE", &command).await?;
    let found = fetched(wire, replies).await;
    let Some(message) = found.iter().find(|message| message.uid == uid) else {
        return refuse("error.removed");
    };
    match message.item("BODYSTRUCTURE").and_then(select_parts) {
        Some(parts) => Ok(parts),
        None => refuse("error.noText"),
    }
}

enum Section {
    Kept(Kept),
    Given(Vec<u8>),
}

async fn section(
    session: &mut Session,
    uid: u32,
    part: Option<&str>,
    encoding: &str,
) -> Said<Section> {
    let command = format!("UID FETCH {uid} (UID {})", body_section_for_part(part));
    let replies = session.command_keeping("BODY", &command, how(encoding)).await?;
    let mut given = None;
    for reply in replies {
        if let Some(kept) = reply.kept {
            return Ok(Section::Kept(kept));
        }
        let text = String::from_utf8_lossy(&reply.text);
        if let Some(message) = Fetched::read(&text).filter(|message| message.uid == uid) {
            let data = message.item("BODY[").and_then(Sexp::as_str).unwrap_or_default();
            given = Some(data.as_bytes().to_vec());
        }
    }
    match given {
        Some(given) => Ok(Section::Given(given)),
        None => refuse("error.removed"),
    }
}

pub async fn body(
    session: &mut Session,
    wire: &Wire,
    validity: u32,
    uid: u32,
) -> Said<BackendBodyReply> {
    session.open_inbox(false, Some(validity)).await?;
    let parts = parts(session, wire, uid).await?;
    let mut reply = BackendBodyReply {
        bodystructure: None,
        body_blob_id: None,
        is_html: false,
        charset: String::new(),
        transfer_encoding: String::new(),
        fragments: Vec::new(),
        inline_specs: Vec::new(),
        inline_blobs: Vec::new(),
        attachments: parts.attachments,
    };
    let given = |data: Vec<u8>| FetchFragment {
        uid: Some(uid),
        section: "BODY[TEXT]".to_owned(),
        data,
    };
    let Some(body) = parts.body else {
        if reply.attachments.is_empty() {
            return refuse("error.noText");
        }
        reply.fragments.push(given(Vec::new()));
        return Ok(reply);
    };
    if body.size_bytes > MAX_BODY_BYTES * 3 {
        return refuse("error.bodyOver");
    }
    reply.is_html = body.is_html;
    reply.charset = body.charset;
    match section(session, uid, body.part.as_deref(), &body.encoding).await? {
        Section::Kept(kept) => {
            reply.body_blob_id = Some(kept.blob);
            reply.transfer_encoding = "8bit".to_owned();
        }
        Section::Given(data) => {
            reply.fragments.push(given(data));
            reply.transfer_encoding = body.encoding;
        }
    }
    for image in parts.inline_parts.into_iter().filter(|_| body.is_html) {
        let part = section(session, uid, Some(&image.part), &image.encoding).await?;
        if let Section::Kept(kept) = part {
            reply.inline_blobs.push((image.cid, image.mime_type, kept.blob));
        }
    }
    Ok(reply)
}

pub async fn part(
    session: &mut Session,
    wire: &Wire,
    validity: u32,
    uid: u32,
    wanted: &str,
) -> Said<(String, u64)> {
    session.open_inbox(false, Some(validity)).await?;
    let parts = parts(session, wire, uid).await?;
    let listed = parts.attachments.into_iter();
    let listed = listed.map(|file| (file.part, file.mime_type, file.encoding, file.size_bytes));
    let images = parts.inline_parts.into_iter();
    let images = images.map(|image| (image.part, image.mime_type, image.encoding, image.size_bytes));
    let Some((part, mime, encoding, size)) = listed.chain(images).find(|(part, ..)| part == wanted)
    else {
        return refuse("error.noAttachment");
    };
    let packed = how(&encoding) != Decode::None;
    if size > MAX_ATTACHMENT_BYTES * if packed { 3 } else { 2 } / 2 {
        return refuse("error.attachmentLarge");
    }
    let part = (parts.body.is_some() || part.contains('.') || part != "1").then_some(part);
    match section(session, uid, Some(part.as_deref().unwrap_or("1")), &encoding).await? {
        Section::Kept(kept) => Ok((mime, kept.blob)),
        Section::Given(_) => refuse("error.attachmentDecode"),
    }
}

pub async fn headers(
    session: &mut Session,
    wire: &Wire,
    validity: u32,
    uid: u32,
) -> Said<String> {
    session.open_inbox(false, Some(validity)).await?;
    let command = format!("UID FETCH {uid} (UID {HEADER})");
    let replies = session.command("HEADER", &command).await?;
    let found = fetched(wire, replies).await;
    let mine = found.iter().find(|message| message.uid == uid);
    match mine.and_then(|message| message.item("BODY[")).and_then(Sexp::as_str) {
        Some(headers) => Ok(headers.to_owned()),
        None => refuse("error.removed"),
    }
}

pub async fn unseen(session: &mut Session, validity: u32) -> Said<Vec<u32>> {
    session.open_inbox(false, Some(validity)).await?;
    let mut uids = Vec::new();
    for reply in session.command("SEARCH", "UID SEARCH UNSEEN").await? {
        if let Some(found) = untagged(&reply.text, "SEARCH") {
            let found = String::from_utf8_lossy(found);
            uids.extend(found.split_whitespace().filter_map(|uid| uid.parse::<u32>().ok()));
        }
    }
    Ok(uids)
}

pub async fn mark_seen(session: &mut Session, validity: u32, uids: &[u32]) -> Said<()> {
    session.open_inbox(true, Some(validity)).await?;
    let command = format!("UID STORE {} +FLAGS.SILENT (\\Seen)", uid_set(uids));
    session.command("STORE", &command).await.map(drop)
}
