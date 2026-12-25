use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::address::normalize_email;
use crate::mime::{ParsedHeaders, begins_with, cut_utf8};

const MAX_PACKED_LINE: usize = 76;
pub const MAX_RECIPIENTS: usize = 20;
pub const MAX_SUBJECT_CHARS: usize = 500;
pub const MAX_COMPOSE_BODY_BYTES: usize = 200 * 1024;
pub const MAX_THREAD_BYTES: usize = 998;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReplyThread {
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComposeForm {
    pub from: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub body: String,
    pub is_reply: bool,
    pub reply_for_id: Option<String>,
    pub thread: Option<ReplyThread>,
    pub sending: bool,
    pub error_key: Option<&'static str>,
    pub error_arg: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyDraft {
    pub to: String,
    pub subject: String,
    pub thread: ReplyThread,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedMail {
    pub from: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub subject: String,
    pub rfc822: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComposeError {
    Key(&'static str),
    BadRecipient(String),
}

pub fn split_recipients(raw: &str) -> Vec<String> {
    raw.split(|ch: char| matches!(ch, ',' | ';' | '，' | '；') || ch.is_whitespace())
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn extract_email_address(header_value: &str) -> Option<String> {
    if let Some(lt) = header_value.rfind('<')
        && let Some(gt_rel) = header_value[lt + 1..].find('>')
    {
        let candidate = &header_value[lt + 1..lt + 1 + gt_rel];
        if let Ok(norm) = normalize_email(candidate) {
            return Some(norm);
        }
    }
    for token in header_value.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | ',' | ';' | '"')) {
        if token.contains('@')
            && let Ok(norm) = normalize_email(token)
        {
            return Some(norm);
        }
    }
    None
}

pub fn reply_subject(original: &str) -> String {
    let trimmed = original.trim();
    if trimmed.is_empty() {
        return "Re: ".to_owned();
    }
    let already_re = begins_with(trimmed, "re:")
        || trimmed.starts_with("回复:")
        || trimmed.starts_with("回复：");
    let built = if already_re {
        trimmed.to_owned()
    } else {
        format!("Re: {trimmed}")
    };
    cut_utf8(&built, MAX_SUBJECT_CHARS)
}

pub fn clean_thread_header(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_THREAD_BYTES
        || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return None;
    }
    Some(trimmed.to_owned())
}

pub fn reply_draft_from_headers(headers: &ParsedHeaders) -> Result<ReplyDraft, &'static str> {
    let to = extract_email_address(&headers.reply_to)
        .or_else(|| extract_email_address(&headers.from))
        .ok_or("error.noSender")?;
    let subject = reply_subject(&headers.subject);
    let in_reply_to = clean_thread_header(&headers.message_id);
    let mut ref_tokens: Vec<String> = headers
        .references
        .split_whitespace()
        .filter_map(clean_thread_header)
        .collect();
    if let Some(ref msg_id) = in_reply_to
        && !ref_tokens.contains(msg_id)
    {
        ref_tokens.push(msg_id.clone());
    }
    let references = if ref_tokens.is_empty() {
        None
    } else {
        let joined = ref_tokens.join(" ");
        clean_thread_header(&joined).or_else(|| in_reply_to.clone())
    };
    Ok(ReplyDraft {
        to,
        subject,
        thread: ReplyThread {
            in_reply_to,
            references,
        },
    })
}

fn encode_subject_header(subject: &str) -> String {
    if subject.is_ascii() {
        subject.to_owned()
    } else {
        format!("=?UTF-8?B?{}?=", STANDARD.encode(subject.as_bytes()))
    }
}

pub fn validate_and_build_rfc822(from_raw: &str, form: &ComposeForm) -> Result<PreparedMail, ComposeError> {
    let from = normalize_email(from_raw).map_err(ComposeError::Key)?;
    let raw_to = split_recipients(&form.to);
    let raw_cc = split_recipients(&form.cc);
    if raw_to.is_empty() {
        return Err(ComposeError::Key("error.needRecipient"));
    }
    if raw_to.len() + raw_cc.len() > MAX_RECIPIENTS {
        return Err(ComposeError::Key("error.tooManyRecipients"));
    }
    let mut to = Vec::with_capacity(raw_to.len());
    for addr in raw_to {
        match normalize_email(&addr) {
            Ok(valid) => to.push(valid),
            Err(_) => return Err(ComposeError::BadRecipient(addr)),
        }
    }
    let mut cc = Vec::with_capacity(raw_cc.len());
    for addr in raw_cc {
        match normalize_email(&addr) {
            Ok(valid) => cc.push(valid),
            Err(_) => return Err(ComposeError::BadRecipient(addr)),
        }
    }
    let subject = form.subject.trim();
    if subject.contains('\r')
        || subject.contains('\n')
        || subject.bytes().any(|b| b < 0x20 || b == 0x7f)
        || subject.chars().count() > MAX_SUBJECT_CHARS
    {
        return Err(ComposeError::Key("error.subject"));
    }
    if form.body.len() > MAX_COMPOSE_BODY_BYTES {
        return Err(ComposeError::Key("error.bodyLong"));
    }

    let mut lines = Vec::with_capacity(10);
    lines.push(format!("From: {from}"));
    lines.push(format!("To: {}", to.join(", ")));
    if !cc.is_empty() {
        lines.push(format!("Cc: {}", cc.join(", ")));
    }
    lines.push(format!("Subject: {}", encode_subject_header(subject)));
    if let Some(ref thread) = form.thread {
        if let Some(ref irt) = thread.in_reply_to.as_deref().and_then(clean_thread_header) {
            lines.push(format!("In-Reply-To: {irt}"));
        }
        if let Some(ref refs) = thread.references.as_deref().and_then(clean_thread_header) {
            lines.push(format!("References: {refs}"));
        }
    }
    lines.push("MIME-Version: 1.0".to_owned());
    lines.push("Content-Type: text/plain; charset=UTF-8".to_owned());
    lines.push("Content-Transfer-Encoding: base64".to_owned());

    let normalized_body = form.body.replace("\r\n", "\n").replace('\r', "\n").replace('\n', "\r\n");
    lines.push(String::new());
    let packed = STANDARD.encode(normalized_body);
    let mut rest = packed.as_str();
    while !rest.is_empty() {
        let (line, more) = rest.split_at(rest.len().min(MAX_PACKED_LINE));
        lines.push(line.to_owned());
        rest = more;
    }
    let rfc822 = lines.join("\r\n");
    Ok(PreparedMail {
        from,
        to,
        cc,
        subject: subject.to_owned(),
        rfc822,
    })
}
