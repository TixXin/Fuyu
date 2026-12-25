use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::address::{format_message_id, valid_part};
use crate::html::{
    MAX_INLINE_IMAGE_BYTES, MAX_INLINE_IMAGES, MAX_INLINE_TOTAL_BYTES, normalize_cid,
};
use crate::mime::{decode_rfc2231_filename, parse_headers};
use crate::otp::find_otp;

pub const MAX_INBOX_ITEMS: usize = 20;
pub const MAX_ATTACHMENTS: usize = 50;
pub const MARK_READ_BATCH: usize = 500;
pub const ID_COMMAND: &str = "ID (\"name\" \"fuyu\" \"version\" \"1.0\" \"vendor\" \"fuyu\")";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailItem {
    pub id: String,
    pub uid: u32,
    pub sender: String,
    pub subject: String,
    pub received_at_ms: Option<i64>,
    pub unread: bool,
    pub otp: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentMeta {
    pub part: String,
    pub name: String,
    pub mime_type: String,
    pub encoding: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlinePartSpec {
    pub part: String,
    pub cid: String,
    pub mime_type: String,
    pub encoding: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedBodyPart {
    pub part: Option<String>,
    pub is_multipart: bool,
    pub is_html: bool,
    pub charset: String,
    pub encoding: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SelectedMailParts {
    pub body: Option<SelectedBodyPart>,
    pub inline_parts: Vec<InlinePartSpec>,
    pub attachments: Vec<AttachmentMeta>,
}

pub fn server_supports_id(capabilities: &[String]) -> bool {
    capabilities.iter().any(|cap| cap.eq_ignore_ascii_case("ID"))
}

pub fn server_supports_idle(capabilities: &[String]) -> bool {
    capabilities.iter().any(|cap| cap.eq_ignore_ascii_case("IDLE"))
}

pub fn format_id_command(tag: &str) -> String {
    format!("{tag} {ID_COMMAND}")
}

pub fn examine_inbox_command(tag: &str) -> String {
    format!("{tag} EXAMINE \"INBOX\"")
}

pub fn select_inbox_command(tag: &str) -> String {
    format!("{tag} SELECT \"INBOX\"")
}

pub fn status_unseen_command(tag: &str) -> String {
    format!("{tag} STATUS \"INBOX\" (UNSEEN)")
}

pub fn consume_id_reply(tag: &str, lines: &[String]) -> Result<(usize, Vec<String>), String> {
    let mut kept_untagged = Vec::new();
    let tag_prefix = format!("{tag} ");
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.len() >= 4 && trimmed[..4].eq_ignore_ascii_case("* ID") {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix(&tag_prefix) {
            let status = rest.split_whitespace().next().unwrap_or_default();
            if status.eq_ignore_ascii_case("OK")
                || status.eq_ignore_ascii_case("NO")
                || status.eq_ignore_ascii_case("BAD")
            {
                return Ok((idx + 1, kept_untagged));
            }
            return Err(format!("IMAP ID: {trimmed}"));
        }
        kept_untagged.push(trimmed.to_owned());
    }
    Err("IMAP ID: incomplete server response".to_owned())
}

pub fn header_section_for_part(part: Option<&str>, is_multipart: bool) -> String {
    match part.filter(|_| is_multipart) {
        Some(p) => format!("BODY.PEEK[{p}.MIME]"),
        None => "BODY.PEEK[HEADER]".to_owned(),
    }
}

pub fn body_section_for_part(part: Option<&str>) -> String {
    match part {
        Some(p) => format!("BODY.PEEK[{p}]"),
        None => "BODY.PEEK[TEXT]".to_owned(),
    }
}

pub fn store_seen_batches(uids: &[u32]) -> Vec<Vec<u32>> {
    let mut unique: Vec<u32> = uids.iter().copied().filter(|&u| u > 0).collect();
    unique.sort_unstable();
    unique.dedup();
    unique.chunks(MARK_READ_BATCH).map(<[u32]>::to_vec).collect()
}

pub fn format_store_seen_command(tag: &str, batch: &[u32]) -> String {
    let seq = batch
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!("{tag} UID STORE {seq} +FLAGS.SILENT (\\Seen)")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchFragment {
    pub uid: Option<u32>,
    pub section: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergedFetch {
    pub sections: BTreeMap<String, Vec<u8>>,
}

pub fn merge_fetch_fragments(target_uid: u32, fragments: &[FetchFragment]) -> MergedFetch {
    let mut sections = BTreeMap::new();
    let mut active = false;
    for frag in fragments {
        match frag.uid {
            Some(uid) if uid == target_uid => {
                active = true;
            }
            Some(_) => {
                active = false;
                continue;
            }
            None if !active => {
                active = fragments.iter().all(|f| f.uid.is_none() || f.uid == Some(target_uid));
                if !active {
                    continue;
                }
            }
            None => {}
        }
        let key = frag.section.trim().to_ascii_uppercase();
        sections
            .entry(key)
            .and_modify(|buf: &mut Vec<u8>| buf.extend_from_slice(&frag.data))
            .or_insert_with(|| frag.data.clone());
    }
    MergedFetch { sections }
}

pub fn missing_inline_parts(inline_specs: &[InlinePartSpec], merged: &MergedFetch) -> Vec<String> {
    inline_specs
        .iter()
        .filter_map(|spec| {
            let key_body = format!("BODY[{}]", spec.part.to_ascii_uppercase());
            let key_peek = format!("BODY.PEEK[{}]", spec.part.to_ascii_uppercase());
            let present = merged.sections.contains_key(&key_body)
                || merged.sections.contains_key(&key_peek)
                || merged.sections.contains_key(&spec.part.to_ascii_uppercase());
            (!present).then(|| spec.part.clone())
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Sexp {
    List(Vec<Sexp>),
    Atom(String),
    Nil,
}

impl Sexp {
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Atom(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_u64(&self) -> Option<u64> {
        self.as_str()?.parse().ok()
    }

    fn as_list(&self) -> Option<&[Sexp]> {
        match self {
            Self::List(items) => Some(items.as_slice()),
            _ => None,
        }
    }
}

fn parse_sexp(input: &str) -> Option<Sexp> {
    let bytes = input.as_bytes();
    let mut pos = 0usize;
    parse_sexp_at(bytes, &mut pos)
}

fn skip_ws(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
}

fn parse_sexp_at(bytes: &[u8], pos: &mut usize) -> Option<Sexp> {
    skip_ws(bytes, pos);
    if *pos >= bytes.len() {
        return None;
    }
    match bytes[*pos] {
        b'(' => {
            *pos += 1;
            let mut items = Vec::new();
            loop {
                skip_ws(bytes, pos);
                if *pos >= bytes.len() {
                    return None;
                }
                if bytes[*pos] == b')' {
                    *pos += 1;
                    return Some(Sexp::List(items));
                }
                items.push(parse_sexp_at(bytes, pos)?);
            }
        }
        b'"' => {
            *pos += 1;
            let mut out = Vec::new();
            while *pos < bytes.len() {
                let b = bytes[*pos];
                *pos += 1;
                if b == b'"' {
                    return Some(Sexp::Atom(String::from_utf8_lossy(&out).into_owned()));
                }
                if b == b'\\' && *pos < bytes.len() {
                    out.push(bytes[*pos]);
                    *pos += 1;
                } else {
                    out.push(b);
                }
            }
            None
        }
        b'{' => {
            *pos += 1;
            let start = *pos;
            while *pos < bytes.len() && bytes[*pos].is_ascii_digit() {
                *pos += 1;
            }
            let len: usize = std::str::from_utf8(&bytes[start..*pos]).ok()?.parse().ok()?;
            if *pos >= bytes.len() || bytes[*pos] != b'}' {
                return None;
            }
            *pos += 1;
            if *pos < bytes.len() && bytes[*pos] == b'\r' {
                *pos += 1;
            }
            if *pos < bytes.len() && bytes[*pos] == b'\n' {
                *pos += 1;
            }
            if *pos + len > bytes.len() {
                return None;
            }
            let s = String::from_utf8_lossy(&bytes[*pos..*pos + len]).into_owned();
            *pos += len;
            Some(Sexp::Atom(s))
        }
        _ => {
            let start = *pos;
            while *pos < bytes.len()
                && !bytes[*pos].is_ascii_whitespace()
                && !matches!(bytes[*pos], b'(' | b')' | b'"' | b'{')
            {
                *pos += 1;
            }
            let token = String::from_utf8_lossy(&bytes[start..*pos]).into_owned();
            if token.eq_ignore_ascii_case("NIL") {
                Some(Sexp::Nil)
            } else {
                Some(Sexp::Atom(token))
            }
        }
    }
}

fn parse_kv_pairs(node: &Sexp) -> Vec<(String, String)> {
    let Some(items) = node.as_list() else {
        return Vec::new();
    };
    let mut pairs = Vec::new();
    let mut idx = 0;
    while idx + 1 < items.len() {
        if let (Some(k), Some(v)) = (items[idx].as_str(), items[idx + 1].as_str()) {
            pairs.push((k.to_ascii_lowercase(), v.to_owned()));
        }
        idx += 2;
    }
    pairs
}

fn extract_filename_from_params(params: &[(String, String)]) -> Option<String> {
    for key in ["filename*", "name*"] {
        if let Some((_, val)) = params.iter().find(|(k, _)| k == key) {
            let decoded = decode_rfc2231_filename(val);
            if !decoded.is_empty() {
                return Some(decoded);
            }
        }
    }
    let mut numbered: Vec<(u32, bool, &str)> = params
        .iter()
        .filter_map(|(k, v)| {
            let rest = k.strip_prefix("filename*").or_else(|| k.strip_prefix("name*"))?;
            let (num_str, encoded) = match rest.strip_suffix('*') {
                Some(n) => (n, true),
                None => (rest, false),
            };
            let idx: u32 = num_str.parse().ok()?;
            Some((idx, encoded, v.as_str()))
        })
        .collect();
    if !numbered.is_empty() {
        numbered.sort_by_key(|(idx, _, _)| *idx);
        let joined: String = numbered.iter().map(|(_, _, v)| *v).collect();
        let decoded = decode_rfc2231_filename(&joined);
        if !decoded.is_empty() {
            return Some(decoded);
        }
    }
    for key in ["filename", "name"] {
        if let Some((_, val)) = params.iter().find(|(k, _)| k == key) {
            let decoded = decode_rfc2231_filename(val);
            if !decoded.is_empty() {
                return Some(decoded);
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
struct FlatPart {
    part: String,
    is_multipart_leaf: bool,
    media_type: String,
    subtype: String,
    params: Vec<(String, String)>,
    content_id: Option<String>,
    encoding: String,
    size_bytes: u64,
    disposition: Option<String>,
    disposition_params: Vec<(String, String)>,
}

fn flatten_sexp(node: &Sexp, prefix: &str, is_root: bool, out: &mut Vec<FlatPart>) {
    let Some(items) = node.as_list() else {
        return;
    };
    if items.is_empty() {
        return;
    }
    if matches!(items[0], Sexp::List(_)) {
        let mut child_idx = 0usize;
        for item in items {
            if matches!(item, Sexp::List(_)) {
                child_idx += 1;
                let child_part = if prefix.is_empty() {
                    child_idx.to_string()
                } else {
                    format!("{prefix}.{child_idx}")
                };
                flatten_sexp(item, &child_part, false, out);
            } else {
                break;
            }
        }
        return;
    }
    let media_type = items.first().and_then(Sexp::as_str).unwrap_or("application").to_ascii_lowercase();
    let subtype = items.get(1).and_then(Sexp::as_str).unwrap_or("octet-stream").to_ascii_lowercase();
    let params = items.get(2).map_or_else(Vec::new, parse_kv_pairs);
    let content_id = items
        .get(3)
        .and_then(Sexp::as_str)
        .map(normalize_cid)
        .filter(|s| !s.is_empty());
    let encoding = items.get(5).and_then(Sexp::as_str).unwrap_or("7bit").to_ascii_lowercase();
    let size_bytes = items.get(6).and_then(Sexp::as_u64).unwrap_or(0);

    let disp_index = if media_type == "text" {
        8
    } else if media_type == "message" && subtype == "rfc822" {
        10
    } else {
        7
    };
    let mut disposition = None;
    let mut disposition_params = Vec::new();
    for candidate in items.iter().skip(disp_index) {
        if let Some(dlist) = candidate.as_list()
            && let Some(dtype) = dlist.first().and_then(Sexp::as_str)
        {
            let lower = dtype.to_ascii_lowercase();
            if matches!(lower.as_str(), "attachment" | "inline") {
                disposition = Some(lower);
                if let Some(dp) = dlist.get(1) {
                    disposition_params = parse_kv_pairs(dp);
                }
                break;
            }
        }
    }

    let part = if prefix.is_empty() { "1".to_owned() } else { prefix.to_owned() };
    out.push(FlatPart {
        part,
        is_multipart_leaf: !is_root,
        media_type,
        subtype,
        params,
        content_id,
        encoding,
        size_bytes,
        disposition,
        disposition_params,
    });
}

pub fn select_parts_from_bodystructure(raw: &str) -> Option<SelectedMailParts> {
    let sexp = parse_sexp(raw)?;
    let mut flat = Vec::new();
    flatten_sexp(&sexp, "", true, &mut flat);
    if flat.is_empty() {
        return None;
    }

    let mut html_candidate: Option<SelectedBodyPart> = None;
    let mut plain_candidate: Option<SelectedBodyPart> = None;
    let mut inline_parts = Vec::new();
    let mut inline_bytes = 0u64;
    let mut attachments = Vec::new();

    for p in &flat {
        if !valid_part(&p.part) {
            continue;
        }
        let disp_is_attachment = p.disposition.as_deref() == Some("attachment");
        let filename = extract_filename_from_params(&p.disposition_params)
            .or_else(|| extract_filename_from_params(&p.params));

        let is_text_body = p.media_type == "text"
            && matches!(p.subtype.as_str(), "html" | "plain")
            && !disp_is_attachment;

        if is_text_body {
            let charset = p
                .params
                .iter()
                .find(|(k, _)| k == "charset")
                .map_or_else(|| "utf-8".to_owned(), |(_, v)| v.clone());
            let spec = SelectedBodyPart {
                part: p.is_multipart_leaf.then(|| p.part.clone()),
                is_multipart: p.is_multipart_leaf,
                is_html: p.subtype == "html",
                charset,
                encoding: p.encoding.clone(),
                size_bytes: p.size_bytes,
            };
            if p.subtype == "html" && html_candidate.is_none() {
                html_candidate = Some(spec);
                continue;
            }
            if p.subtype == "plain" && plain_candidate.is_none() {
                plain_candidate = Some(spec);
                continue;
            }
        }

        if let Some(ref cid) = p.content_id
            && p.media_type == "image"
            && !disp_is_attachment
        {
            if inline_parts.len() < MAX_INLINE_IMAGES
                && p.size_bytes <= MAX_INLINE_IMAGE_BYTES
                && inline_bytes.saturating_add(p.size_bytes) <= MAX_INLINE_TOTAL_BYTES
            {
                inline_bytes = inline_bytes.saturating_add(p.size_bytes);
                inline_parts.push(InlinePartSpec {
                    part: p.part.clone(),
                    cid: cid.clone(),
                    mime_type: format!("{}/{}", p.media_type, p.subtype),
                    encoding: p.encoding.clone(),
                    size_bytes: p.size_bytes,
                });
            }
            continue;
        }

        if (disp_is_attachment || filename.is_some()) && attachments.len() < MAX_ATTACHMENTS {
            attachments.push(AttachmentMeta {
                part: p.part.clone(),
                name: filename.unwrap_or_else(|| format!("part-{}", p.part)),
                mime_type: format!("{}/{}", p.media_type, p.subtype),
                encoding: p.encoding.clone(),
                size_bytes: p.size_bytes,
            });
        }
    }

    Some(SelectedMailParts {
        body: html_candidate.or(plain_candidate),
        inline_parts,
        attachments,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawUidSummary {
    pub uid: u32,
    pub seen: bool,
    pub internal_date_ms: Option<i64>,
    pub raw_headers: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncPlan {
    pub top_uids: Vec<u32>,
    pub flag_only_uids: Vec<u32>,
    pub fetch_header_uids: Vec<u32>,
}

pub fn plan_incremental_sync(
    prev_uid_validity: Option<u32>,
    cached: &[MailItem],
    server_uid_validity: u32,
    server_uids: &[u32],
) -> SyncPlan {
    let mut top_uids: Vec<u32> = server_uids.iter().copied().filter(|&u| u > 0).collect();
    top_uids.sort_unstable_by(|a, b| b.cmp(a));
    top_uids.dedup();
    top_uids.truncate(MAX_INBOX_ITEMS);

    let same_validity = prev_uid_validity == Some(server_uid_validity);
    let cached_uids: BTreeSet<u32> = if same_validity {
        cached.iter().map(|item| item.uid).collect()
    } else {
        BTreeSet::new()
    };

    let mut flag_only_uids = Vec::new();
    let mut fetch_header_uids = Vec::new();
    for &uid in &top_uids {
        if cached_uids.contains(&uid) {
            flag_only_uids.push(uid);
        } else {
            fetch_header_uids.push(uid);
        }
    }
    SyncPlan {
        top_uids,
        flag_only_uids,
        fetch_header_uids,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedSync {
    pub uid_validity: u32,
    pub high_water: u32,
    pub items: Vec<MailItem>,
    pub alert_item: Option<MailItem>,
    pub extra_new_unread: usize,
}

#[allow(clippy::too_many_arguments)]
pub fn apply_incremental_sync(
    had_baseline: bool,
    prev_uid_validity: Option<u32>,
    prev_high_water: Option<u32>,
    cached: &[MailItem],
    server_uid_validity: u32,
    all_max_uid: u32,
    fetched: &[RawUidSummary],
    otp_enabled: bool,
) -> Result<AppliedSync, &'static str> {
    if server_uid_validity == 0 {
        return Err("error.badId");
    }
    let same_validity = prev_uid_validity == Some(server_uid_validity);
    let cached_by_uid: BTreeMap<u32, &MailItem> = if same_validity {
        cached.iter().map(|m| (m.uid, m)).collect()
    } else {
        BTreeMap::new()
    };

    let mut by_uid: BTreeMap<u32, &RawUidSummary> = BTreeMap::new();
    for entry in fetched {
        if entry.uid > 0 {
            by_uid.insert(entry.uid, entry);
        }
    }

    let mut items = Vec::with_capacity(by_uid.len().min(MAX_INBOX_ITEMS));
    for (&uid, entry) in by_uid.iter().rev().take(MAX_INBOX_ITEMS) {
        let item = if let Some(prev) = cached_by_uid.get(&uid)
            && entry.raw_headers.is_none()
        {
            MailItem {
                id: format_message_id(server_uid_validity, uid),
                uid,
                sender: prev.sender.clone(),
                subject: prev.subject.clone(),
                received_at_ms: entry.internal_date_ms.or(prev.received_at_ms),
                unread: !entry.seen,
                otp: if otp_enabled {
                    prev.otp.clone().or_else(|| find_otp(&prev.subject, ""))
                } else {
                    None
                },
            }
        } else {
            let raw = entry.raw_headers.as_deref().ok_or("error.bodyPartial")?;
            let parsed = parse_headers(raw);
            let otp = otp_enabled.then(|| find_otp(&parsed.subject, "")).flatten();
            MailItem {
                id: format_message_id(server_uid_validity, uid),
                uid,
                sender: parsed.from,
                subject: parsed.subject,
                received_at_ms: entry.internal_date_ms.or(parsed.date_ms),
                unread: !entry.seen,
                otp,
            }
        };
        items.push(item);
    }

    let top_item_uid = items.first().map_or(0, |m| m.uid);
    let observed_max = all_max_uid.max(top_item_uid);

    if !had_baseline || !same_validity {
        return Ok(AppliedSync {
            uid_validity: server_uid_validity,
            high_water: observed_max,
            items,
            alert_item: None,
            extra_new_unread: 0,
        });
    }

    let floor = prev_high_water.unwrap_or(0);
    let new_unread: Vec<&MailItem> = items
        .iter()
        .filter(|m| m.uid > floor && m.unread)
        .collect();
    let alert_item = new_unread.first().map(|m| (*m).clone());
    let extra_new_unread = new_unread.len().saturating_sub(1);
    let high_water = floor.max(observed_max);

    Ok(AppliedSync {
        uid_validity: server_uid_validity,
        high_water,
        items,
        alert_item,
        extra_new_unread,
    })
}
