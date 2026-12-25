use fuyu_plugin::Env;
use serde::{Deserialize, Serialize};

use crate::mime::cut_utf8;

pub const BACKOFF_MS: [u64; 6] = [5_000, 15_000, 30_000, 60_000, 120_000, 300_000];
pub const IDLE_RECHECK_MS: u64 = 60_000;
pub const POLL_FALLBACK_MS: u64 = 5_000;
pub const NETWORK_ALERT_FAILURES: u32 = 8;
pub const OTHER_ALERT_FAILURES: u32 = 3;
pub const ALERT_WINDOW_MS: u64 = 30 * 60 * 1_000;
pub const MAX_SYNC_DETAIL_CHARS: usize = 200;

pub fn retry_delay_ms(consecutive_failures: u32) -> u64 {
    let idx = consecutive_failures.saturating_sub(1) as usize;
    BACKOFF_MS[idx.min(BACKOFF_MS.len() - 1)]
}

pub fn sync_interval_ms(supports_idle: bool, idle_rejected: bool) -> u64 {
    if supports_idle && !idle_rejected {
        IDLE_RECHECK_MS
    } else {
        POLL_FALLBACK_MS
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MailError {
    Key(String),
    Host { key: String, host: String },
    Port { key: String, port: u16 },
    HostPort { key: String, host: String, port: u16 },
    Recipient(String),
    Sync { detail: String },
}

impl MailError {
    pub fn key(k: &str) -> Self {
        Self::Key(k.to_owned())
    }

    pub fn code_key(&self) -> &str {
        match self {
            Self::Key(k)
            | Self::Host { key: k, .. }
            | Self::Port { key: k, .. }
            | Self::HostPort { key: k, .. } => k.as_str(),
            Self::Recipient(_) => "error.recipient",
            Self::Sync { .. } => "error.sync",
        }
    }

    pub fn is_auth_failure(&self) -> bool {
        matches!(
            self.code_key(),
            "error.imapRefused" | "error.codeMissing" | "error.readCode"
        )
    }

    pub fn is_offline(&self) -> bool {
        self.code_key() == "error.offline"
    }

    pub fn health_category(&self) -> Option<HealthCategory> {
        if self.is_offline() || self.code_key() == "error.transportMissing" {
            return None;
        }
        if self.is_auth_failure() {
            return Some(HealthCategory::Auth);
        }
        match self.code_key() {
            "error.rateLimited" => Some(HealthCategory::Rate),
            "error.imapServer" | "error.address" | "error.proxyTls" | "error.proxyAuthDomain" => {
                Some(HealthCategory::Config)
            }
            _ => Some(HealthCategory::Network),
        }
    }

    pub fn render(&self, env: &Env) -> String {
        match self {
            Self::Key(k) => env.t(k).trim().to_owned(),
            Self::Host { key, host } => env.tf(key, &[("host", host)]).trim().to_owned(),
            Self::Port { key, port } => env.tf(key, &[("port", port)]).trim().to_owned(),
            Self::HostPort { key, host, port } => {
                env.tf(key, &[("host", host), ("port", port)]).trim().to_owned()
            }
            Self::Recipient(addr) => env.tf("error.recipient", &[("address", addr)]).trim().to_owned(),
            Self::Sync { detail } => {
                let base = env.t("error.sync").trim();
                let clean = detail.trim();
                if clean.is_empty() {
                    base.to_owned()
                } else {
                    format!("{base} ({clean})")
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HealthCategory {
    Auth,
    Network,
    Rate,
    Config,
}

impl HealthCategory {
    pub fn text_key(self) -> &'static str {
        match self {
            Self::Auth => "banner.healthAuth",
            Self::Network => "banner.healthNetwork",
            Self::Rate => "banner.healthRate",
            Self::Config => "banner.healthConfig",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountHealth {
    pub consecutive_failures: u32,
    pub first_failed_ms: Option<u64>,
    pub category: Option<HealthCategory>,
    pub notified_category: Option<HealthCategory>,
    pub alert_active: bool,
}

impl AccountHealth {
    pub fn record_failure(&mut self, error: &MailError, now_ms: u64) -> bool {
        let Some(cat) = error.health_category() else {
            return false;
        };
        if self.category != Some(cat) {
            self.category = Some(cat);
            self.notified_category = None;
        }
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        let since = *self.first_failed_ms.get_or_insert(now_ms);
        let elapsed = now_ms.saturating_sub(since);

        let due = match cat {
            HealthCategory::Auth => self.consecutive_failures >= 1,
            HealthCategory::Network => {
                self.consecutive_failures >= NETWORK_ALERT_FAILURES && elapsed >= ALERT_WINDOW_MS
            }
            HealthCategory::Rate | HealthCategory::Config => {
                self.consecutive_failures >= OTHER_ALERT_FAILURES || elapsed >= ALERT_WINDOW_MS
            }
        };

        if due && self.notified_category != Some(cat) {
            self.notified_category = Some(cat);
            self.alert_active = true;
            return true;
        }
        false
    }

    pub fn record_success(&mut self) -> bool {
        let was_active = self.alert_active;
        *self = Self::default();
        was_active
    }
}

pub fn check_proxy_supported(proxy: Option<&str>) -> Result<(), MailError> {
    let Some(raw) = proxy.map(str::trim).filter(|p| !p.is_empty()) else {
        return Ok(());
    };
    if raw.len() >= 8 && raw[..8].eq_ignore_ascii_case("https://") {
        return Err(MailError::key("error.proxyTls"));
    }
    Ok(())
}

pub fn scrub_sensitive(raw: &str, secrets: &[&str]) -> String {
    let mut text = raw.to_owned();
    for secret in secrets {
        let s = secret.trim();
        if !s.is_empty() {
            text = text.replace(s, "[redacted]");
        }
    }
    let mut folded = String::with_capacity(text.len());
    let mut prev_space = false;
    for ch in text.chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !folded.is_empty() && !prev_space {
                folded.push(' ');
                prev_space = true;
            }
        } else {
            prev_space = false;
            folded.push(ch);
        }
    }
    let tokens: Vec<String> = folded.split(' ').map(scrub_token).collect();
    cut_utf8(tokens.join(" ").trim(), MAX_SYNC_DETAIL_CHARS)
}

fn scrub_token(token: &str) -> String {
    if let Some(scheme_pos) = token.find("://") {
        let after = &token[scheme_pos + 3..];
        let path_pos = after.find('/').unwrap_or(after.len());
        let authority = &after[..path_pos];
        if let Some(at_pos) = authority.rfind('@') {
            let redacted_url = format!(
                "{}://[redacted]@{}",
                &token[..scheme_pos],
                &after[at_pos + 1..]
            );
            return scrub_query(&redacted_url);
        }
        return scrub_query(token);
    }
    if token.contains('=') {
        return scrub_query(token);
    }
    let trimmed = token.trim_matches(|c: char| "<>()[],;\"'".contains(c));
    if let Some((local, domain)) = trimmed.split_once('@')
        && !local.is_empty()
        && domain.contains('.')
        && domain.len() >= 3
    {
        return "[email]".to_owned();
    }
    token.to_owned()
}

fn scrub_query(input: &str) -> String {
    const SENSITIVE_KEYS: [&str; 10] = [
        "password",
        "passwd",
        "pass",
        "secret",
        "token",
        "access_token",
        "refresh_token",
        "auth",
        "code",
        "key",
    ];
    let (head, query) = match input.split_once('?') {
        Some((h, q)) => (Some(h), q),
        None => (None, input),
    };
    let rebuilt: Vec<String> = query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((k, _)) if SENSITIVE_KEYS.iter().any(|sk| k.eq_ignore_ascii_case(sk)) => {
                format!("{k}=[redacted]")
            }
            _ => pair.to_owned(),
        })
        .collect();
    match head {
        Some(h) => format!("{h}?{}", rebuilt.join("&")),
        None => rebuilt.join("&"),
    }
}

pub fn scrub_auth_schemes(input: &str, secrets: &[&str]) -> String {
    let base = scrub_sensitive(input, secrets);
    let words: Vec<&str> = base.split(' ').collect();
    let mut out = Vec::with_capacity(words.len());
    let mut skip_next = false;
    for word in words {
        if skip_next {
            out.push("[redacted]");
            skip_next = false;
            continue;
        }
        let clean = word.trim_end_matches(':');
        if clean.eq_ignore_ascii_case("bearer") || clean.eq_ignore_ascii_case("basic") {
            out.push(word);
            skip_next = true;
        } else {
            out.push(word);
        }
    }
    cut_utf8(&out.join(" "), MAX_SYNC_DETAIL_CHARS)
}

pub fn classify_error(
    step: &str,
    raw_message: &str,
    host: &str,
    port: u16,
    via_proxy: bool,
    is_smtp: bool,
    secrets: &[&str],
) -> MailError {
    let lower = raw_message.to_ascii_lowercase();
    if lower.contains("https_proxy_unsupported") || lower.contains("https proxy") {
        return MailError::key("error.proxyTls");
    }
    if lower.contains("network is unreachable")
        || lower.contains("computer_offline")
        || lower == "offline"
        || lower.contains("no internet")
    {
        return MailError::key("error.offline");
    }
    if lower.contains("rate limit")
        || lower.contains("too many")
        || lower.contains("frequency")
        || lower.contains("throttle")
        || lower.contains("try again later")
        || lower.contains("system busy")
        || lower.contains("over quota")
        || lower.contains(" 421 ")
        || lower.contains(" 451 ")
        || raw_message.contains("频率")
        || raw_message.contains("频繁")
    {
        return MailError::key("error.rateLimited");
    }
    if lower.contains("authenticationfailed")
        || lower.contains("invalid credentials")
        || lower.contains("auth failed")
        || lower.contains("login failed")
        || lower.contains("username or password")
        || lower.contains("bad credentials")
        || lower.contains("535 ")
        || raw_message.contains("授权码")
    {
        return MailError::key(if is_smtp {
            "error.smtpRefused"
        } else {
            "error.imapRefused"
        });
    }
    if via_proxy {
        if lower.contains("ntlm") || lower.contains("negotiate") || lower.contains("kerberos") {
            return MailError::key("error.proxyAuthDomain");
        }
        if lower.contains("407") || lower.contains("proxy auth") {
            return MailError::key("error.proxyAuth");
        }
        if lower.contains("403") || lower.contains("port blocked") || lower.contains("forbidden") {
            return MailError::Port {
                key: "error.proxyPortBlocked".to_owned(),
                port,
            };
        }
        if lower.contains("502") || lower.contains("504") || lower.contains("bad gateway") || lower.contains("upstream") {
            return MailError::HostPort {
                key: "error.proxyUpstream".to_owned(),
                host: host.to_owned(),
                port,
            };
        }
        if lower.contains("proxy_unreachable") || lower.contains("connect to proxy") {
            return MailError::key("error.proxyUnreachable");
        }
        if lower.contains("handshake") || lower.contains("eof during tls") || lower.contains("proxy_closed") {
            return MailError::Port {
                key: "error.proxyClosed".to_owned(),
                port,
            };
        }
        if lower.contains("bad proxy") || lower.contains("invalid proxy response") {
            return MailError::key("error.proxyBadReply");
        }
    }
    if lower.contains("certificate") || lower.contains("cert") || lower.contains("unknown issuer") {
        return MailError::key("error.tlsCert");
    }
    if lower.contains("dns")
        || lower.contains("no such host")
        || lower.contains("name or service not known")
        || lower.contains("nxdomain")
    {
        return MailError::Host {
            key: "error.dns".to_owned(),
            host: host.to_owned(),
        };
    }
    if lower.contains("timed out") || lower.contains("timeout") {
        return MailError::key("error.timeout");
    }
    if lower.contains("handshake") || lower.contains("connection reset") || lower.contains("unexpected eof") {
        return MailError::HostPort {
            key: "error.resetDirect".to_owned(),
            host: host.to_owned(),
            port,
        };
    }
    if lower.contains("connection refused") || lower.contains("port_blocked") {
        return MailError::HostPort {
            key: "error.portBlocked".to_owned(),
            host: host.to_owned(),
            port,
        };
    }

    let cleaned = scrub_auth_schemes(raw_message, secrets);
    let step_clean = step.trim();
    let detail = if step_clean.is_empty() {
        cleaned
    } else if cleaned.is_empty() {
        step_clean.to_owned()
    } else {
        cut_utf8(&format!("{step_clean}: {cleaned}"), MAX_SYNC_DETAIL_CHARS)
    };
    MailError::Sync { detail }
}

#[derive(Debug, Clone)]
pub struct ConnectionAttempt {
    pub skipped_https_proxy: bool,
    pub ipv6_unreachable: bool,
    pub error: MailError,
}

fn error_rank(attempt: &ConnectionAttempt) -> u8 {
    if attempt.skipped_https_proxy {
        return 1;
    }
    if attempt.ipv6_unreachable {
        return 2;
    }
    match attempt.error.code_key() {
        "error.offline" => 3,
        "error.proxyUnreachable" | "error.proxyBadReply" => 4,
        "error.dns" => 5,
        "error.portBlocked" | "error.resetDirect" | "error.proxyUpstream" | "error.proxyClosed" => 6,
        "error.timeout" => 7,
        "error.proxyPortBlocked" | "error.proxyAuth" | "error.proxyAuthDomain" | "error.tlsCert" => 8,
        "error.rateLimited" | "error.imapRefused" | "error.smtpRefused" => 9,
        _ => 6,
    }
}

pub fn pick_best_attempt_error(attempts: &[ConnectionAttempt]) -> MailError {
    attempts
        .iter()
        .max_by_key(|a| error_rank(a))
        .map_or_else(|| MailError::key("error.sync"), |a| a.error.clone())
}
