#[cfg(test)]
mod tests;

use fuyu_base::user_error::UserError;
use serde::Serialize;

const REDACTED: &str = "[redacted]";

const SENSITIVE_QUERY_KEYS: &[&str] = &[
    "token",
    "access_token",
    "auth_token",
    "id_token",
    "refresh_token",
    "key",
    "api_key",
    "apikey",
    "password",
    "passwd",
    "pwd",
    "secret",
    "auth",
    "sig",
    "signature",
    "code",
    "cookie",
    "session",
    "jwt",
    "credential",
    "private_key",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum IntegrationHealthStatus {
    #[default]
    Ok,
    AuthFailed,
    NetworkFailed,
    RateLimited,
    ConfigError,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationHealth {
    pub status: IntegrationHealthStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_success_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_failure_at: Option<i64>,
    pub consecutive_failures: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HealthTracker {
    health: IntegrationHealth,
}

impl HealthTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_success(&mut self, now_ms: i64) {
        self.health.status = IntegrationHealthStatus::Ok;
        self.health.last_success_at = Some(now_ms);
        self.health.first_failure_at = None;
        self.health.consecutive_failures = 0;
        self.health.error_code = None;
    }

    pub fn record_failure(
        &mut self,
        now_ms: i64,
        status: IntegrationHealthStatus,
        error_code: impl Into<String>,
    ) {
        let normalized = match status {
            IntegrationHealthStatus::Ok => IntegrationHealthStatus::NetworkFailed,
            other => other,
        };
        if self.health.first_failure_at.is_none() {
            self.health.first_failure_at = Some(now_ms);
        }
        self.health.status = normalized;
        self.health.consecutive_failures = self.health.consecutive_failures.saturating_add(1);
        let code = error_code.into();
        self.health.error_code = (!code.is_empty()).then_some(code);
    }

    pub fn record_user_error(&mut self, now_ms: i64, error: &UserError) {
        let code = error.code();
        self.record_failure(now_ms, classify_error_code(code), code);
    }

    pub fn record_while_offline(&mut self, now_ms: i64, error: &UserError) {
        self.record_user_error(now_ms, error);
        self.health.first_failure_at = Some(now_ms);
        self.health.consecutive_failures = 1;
    }

    pub fn reset_failures(&mut self) {
        self.health.status = IntegrationHealthStatus::Ok;
        self.health.first_failure_at = None;
        self.health.consecutive_failures = 0;
        self.health.error_code = None;
    }

    pub fn set_last_success(&mut self, at_ms: Option<i64>) {
        self.health.last_success_at = at_ms;
    }

    pub fn snapshot(&self) -> IntegrationHealth {
        self.health.clone()
    }
}

pub fn classify_error_code(code: &str) -> IntegrationHealthStatus {
    match code {
        "calendar.rateLimited" | "mail.rateLimited" => IntegrationHealthStatus::RateLimited,
        "calendar.login"
        | "calendar.linkExpired"
        | "calendar.secretMissing"
        | "mail.imapRefused"
        | "mail.smtpRefused"
        | "mail.codeMissing"
        | "mail.readCode"
        | "mail.needCode"
        | "mail.proxyAuth"
        | "mail.proxyAuthDomain"
        | "credential.open"
        | "credential.read"
        | "credential.save"
        | "credential.delete"
        | "credential.staleApp"
        | "im.permissionDenied"
        | "im.permissionRequired"
        | "qq.accessFailed"
        | "qq.disabledByPolicy"
        | "qq.disabledForApp"
        | "qq.disabledForUser" => IntegrationHealthStatus::AuthFailed,
        "calendar.address"
        | "calendar.https"
        | "calendar.link"
        | "calendar.linkScheme"
        | "calendar.needAccount"
        | "calendar.needLink"
        | "calendar.needPassword"
        | "calendar.noCalendars"
        | "calendar.notCalendar"
        | "calendar.notIcs"
        | "calendar.sourcesUnreadable"
        | "calendar.tooMany"
        | "mail.address"
        | "mail.imapServer"
        | "mail.noSender"
        | "mail.recipient"
        | "mail.connect"
        | "mail.connectAndEnable"
        | "mail.connectThis"
        | "mail.tooMany"
        | "qq.notInstalled"
        | "qq.unsupportedInstall"
        | "net.proxy"
        | "net.proxyHostRequired"
        | "net.proxyPort" => IntegrationHealthStatus::ConfigError,
        _ => IntegrationHealthStatus::NetworkFailed,
    }
}

pub fn sanitize_user_error(error: UserError, secrets: &[&str]) -> UserError {
    error.sanitize_with(|text| redact_sensitive_text(text, secrets))
}

pub fn redact_sensitive_text(text: &str, secrets: &[&str]) -> String {
    let output = redact_url_userinfo(text);
    let output = redact_query_secrets(&output);
    let output = redact_auth_schemes(&output);
    let mut output = redact_emails(&output);
    let mut ordered: Vec<&str> = secrets
        .iter()
        .copied()
        .map(str::trim)
        .filter(|secret| !secret.is_empty())
        .collect();
    ordered.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    for secret in ordered {
        if output.contains(secret) {
            output = output.replace(secret, REDACTED);
        }
    }
    output
}

fn redact_url_userinfo(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    while let Some(rel) = text[cursor..].find("://") {
        let after_scheme = cursor + rel + 3;
        out.push_str(&text[cursor..after_scheme]);
        let rest = &text[after_scheme..];
        if let Some(after_redacted) = rest.strip_prefix(REDACTED) {
            if after_redacted.starts_with('@') {
                out.push_str(REDACTED);
                out.push('@');
                cursor = after_scheme + REDACTED.len() + 1;
                continue;
            }
        }
        let auth_end = rest
            .find(|ch: char| matches!(ch, '/' | '?' | '#' | '"' | '\'' | '<' | '>' | ')') || ch.is_whitespace())
            .unwrap_or(rest.len());
        let authority = &rest[..auth_end];
        if let Some(at_pos) = authority.rfind('@') {
            out.push_str(REDACTED);
            out.push_str(&authority[at_pos..]);
            cursor = after_scheme + auth_end;
        } else {
            cursor = after_scheme;
        }
    }
    out.push_str(&text[cursor..]);
    out
}

fn is_param_value_stop(ch: char) -> bool {
    matches!(ch, '&' | '#' | ';' | '"' | '\'' | ')' | ']' | '>' | ',' | ' ') || ch.is_whitespace()
}

fn redact_query_secrets(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        let is_delim = matches!(bytes[index], b'?' | b'&' | b';');
        if !is_delim {
            let ch = text[index..].chars().next().unwrap_or('\0');
            out.push(ch);
            index += ch.len_utf8();
            continue;
        }
        out.push(bytes[index] as char);
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            out.push(bytes[index] as char);
            index += 1;
        }
        let key_start = index;
        while index < bytes.len()
            && (bytes[index].is_ascii_alphanumeric() || matches!(bytes[index], b'_' | b'-' | b'.'))
        {
            index += 1;
        }
        let key = &text[key_start..index];
        out.push_str(key);
        if index < bytes.len() && bytes[index] == b'=' {
            out.push('=');
            index += 1;
            let lower = key.to_ascii_lowercase();
            if SENSITIVE_QUERY_KEYS.contains(&lower.as_str()) {
                let value_rest = &text[index..];
                if value_rest.starts_with(REDACTED) {
                    out.push_str(REDACTED);
                    index += REDACTED.len();
                } else {
                    let value_len = value_rest
                        .find(is_param_value_stop)
                        .unwrap_or(value_rest.len());
                    if value_len > 0 {
                        out.push_str(REDACTED);
                        index += value_len;
                    }
                }
            }
        }
    }
    out
}

fn redact_auth_schemes(text: &str) -> String {
    let mut current = text.to_string();
    for scheme in ["bearer ", "basic "] {
        let mut out = String::with_capacity(current.len());
        let lower = current.to_ascii_lowercase();
        let mut cursor = 0;
        while let Some(rel) = lower[cursor..].find(scheme) {
            let start = cursor + rel;
            let boundary_ok = start == 0
                || !current[..start]
                    .chars()
                    .next_back()
                    .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_');
            let prefix_end = start + scheme.len();
            if !boundary_ok {
                out.push_str(&current[cursor..prefix_end]);
                cursor = prefix_end;
                continue;
            }
            out.push_str(&current[cursor..prefix_end]);
            let rest = &current[prefix_end..];
            if rest.starts_with(REDACTED) {
                out.push_str(REDACTED);
                cursor = prefix_end + REDACTED.len();
            } else {
                let token_len = rest
                    .find(|ch: char| ch.is_whitespace() || matches!(ch, '"' | '\'' | ',' | ';' | ')' | ']' | '}'))
                    .unwrap_or(rest.len());
                if token_len > 0 {
                    out.push_str(REDACTED);
                    cursor = prefix_end + token_len;
                } else {
                    cursor = prefix_end;
                }
            }
        }
        out.push_str(&current[cursor..]);
        current = out;
    }
    current
}

fn is_email_local(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'%' | b'+' | b'-')
}

fn is_email_domain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-')
}

fn looks_like_domain(domain: &str) -> bool {
    let trimmed = domain.trim_matches('.');
    let Some((head, tld)) = trimmed.rsplit_once('.') else {
        return false;
    };
    !head.is_empty() && tld.len() >= 2 && tld.bytes().all(|byte| byte.is_ascii_alphabetic())
}

fn redact_emails(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut scan = 0;
    while scan < bytes.len() {
        if bytes[scan] != b'@' {
            scan += 1;
            continue;
        }
        let mut local_start = scan;
        while local_start > cursor && is_email_local(bytes[local_start - 1]) {
            local_start -= 1;
        }
        let mut domain_end = scan + 1;
        while domain_end < bytes.len() && is_email_domain(bytes[domain_end]) {
            domain_end += 1;
        }
        let local = &text[local_start..scan];
        let domain = &text[scan + 1..domain_end].trim_end_matches('.');
        let actual_domain_end = scan + 1 + domain.len();
        let after_redacted_userinfo = text[..scan].ends_with(REDACTED);
        if !after_redacted_userinfo && !local.is_empty() && looks_like_domain(domain) {
            out.push_str(&text[cursor..local_start]);
            out.push_str(REDACTED);
            cursor = actual_domain_end;
            scan = actual_domain_end;
        } else {
            scan += 1;
        }
    }
    out.push_str(&text[cursor..]);
    out
}
