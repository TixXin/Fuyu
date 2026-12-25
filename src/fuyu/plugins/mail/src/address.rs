use fuyu_system_legacy::secret_name;

pub const MAX_ACCOUNTS: usize = 5;
pub const MAX_CODE_BYTES: usize = 256;
pub const DEFAULT_IMAP_PORT: u16 = 993;
pub const DEFAULT_SMTP_PORT: u16 = 465;
pub const PRESET_DOMAINS: [&str; 4] = ["@qq.com", "@163.com", "@gmail.com", "@outlook.com"];
pub const QQ_AUTH_HELP_URL: &str = "https://service.mail.qq.com/detail/0/75";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailProvider {
    Qq,
    Netease,
    Gmail,
    Outlook,
}

pub fn is_domain(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 253
        && value.contains('.')
        && value.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

pub fn normalize_email(raw: &str) -> Result<String, &'static str> {
    if raw.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err("error.address");
    }
    let email = raw.trim().to_ascii_lowercase();
    let valid = email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty()
            && local.len() <= 64
            && !local.contains('@')
            && local
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._+-".contains(&byte))
            && is_domain(domain)
    });
    if valid {
        Ok(email)
    } else {
        Err("error.address")
    }
}

pub fn validate_auth_code(code: &str) -> Result<&str, &'static str> {
    if code.is_empty()
        || code.len() > MAX_CODE_BYTES
        || code.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return Err("error.needCode");
    }
    Ok(code)
}

pub fn imap_host(email: &str) -> String {
    let domain = email.split_once('@').map_or(email, |(_, domain)| domain);
    format!("imap.{domain}")
}

pub fn resolve_host(email: &str, host: Option<&str>) -> Result<String, &'static str> {
    let raw = match host.map(str::trim).filter(|h| !h.is_empty()) {
        Some(h) => {
            if h.bytes().any(|b| b < 0x20 || b == 0x7f) {
                return Err("error.imapServer");
            }
            h.to_ascii_lowercase()
        }
        None => imap_host(email),
    };
    let (name, port) = match raw.split_once(':') {
        Some((name, port)) => {
            let parsed = port
                .parse::<u16>()
                .ok()
                .filter(|&p| p > 0)
                .ok_or("error.imapServer")?;
            (name, parsed)
        }
        None => (raw.as_str(), DEFAULT_IMAP_PORT),
    };
    if !is_domain(name) {
        return Err("error.imapServer");
    }
    if port == DEFAULT_IMAP_PORT {
        Ok(name.to_owned())
    } else {
        Ok(format!("{name}:{port}"))
    }
}

pub fn server_address(server: &str) -> (&str, u16) {
    match server.split_once(':') {
        Some((name, port)) => (name, port.parse().unwrap_or(DEFAULT_IMAP_PORT)),
        None => (server, DEFAULT_IMAP_PORT),
    }
}

pub fn smtp_server(email: &str, imap_server: &str) -> (String, u16) {
    let (host, _) = server_address(imap_server);
    let smtp_host = if let Some(rest) = host.strip_prefix("imap.") {
        format!("smtp.{rest}")
    } else {
        let domain = email.split_once('@').map_or(host, |(_, d)| d);
        format!("smtp.{domain}")
    };
    (smtp_host, DEFAULT_SMTP_PORT)
}

pub fn domain_of(email: &str) -> Option<String> {
    let (_, domain) = email.trim().split_once('@')?;
    let lower = domain.to_ascii_lowercase();
    is_domain(&lower).then_some(lower)
}

pub fn provider_of(email: &str) -> Option<MailProvider> {
    let domain = domain_of(email)?;
    match domain.as_str() {
        "qq.com" | "vip.qq.com" | "foxmail.com" => Some(MailProvider::Qq),
        "163.com" | "vip.163.com" | "126.com" | "vip.126.com" | "yeah.net" | "188.com" => {
            Some(MailProvider::Netease)
        }
        "gmail.com" | "googlemail.com" => Some(MailProvider::Gmail),
        "msn.com" => Some(MailProvider::Outlook),
        other => {
            let is_outlook = ["outlook.", "hotmail.", "live."]
                .iter()
                .any(|prefix| other.starts_with(prefix) && other[prefix.len()..].bytes().all(|b| b.is_ascii_lowercase() || b == b'.'));
            is_outlook.then_some(MailProvider::Outlook)
        }
    }
}

pub fn is_qq_domain(domain: &str) -> bool {
    matches!(domain, "qq.com" | "foxmail.com" | "vip.qq.com")
}

pub fn web_url(email: Option<&str>) -> String {
    let Some(domain) = email.and_then(domain_of) else {
        return "https://mail.qq.com/".to_owned();
    };
    if is_qq_domain(&domain) {
        "https://mail.qq.com/".to_owned()
    } else {
        format!("https://mail.{domain}/")
    }
}

pub fn has_qq_help(email: &str) -> bool {
    match domain_of(email) {
        None => true,
        Some(domain) => is_qq_domain(&domain),
    }
}

pub fn apply_preset_domain(current: &str, suffix: &str) -> String {
    let trimmed = current.trim();
    let local = trimmed.split('@').next().unwrap_or_default();
    format!("{local}{suffix}")
}

pub fn account_key(email: &str) -> String {
    secret_name(&email.trim().to_ascii_lowercase())
}

pub fn format_message_id(uid_validity: u32, uid: u32) -> String {
    format!("{uid_validity}:{uid}")
}

pub fn parse_message_id(id: &str) -> Result<(u32, u32), &'static str> {
    let (left, right) = id.split_once(':').ok_or("error.badId")?;
    if left.is_empty()
        || right.is_empty()
        || !left.bytes().all(|b| b.is_ascii_digit())
        || !right.bytes().all(|b| b.is_ascii_digit())
    {
        return Err("error.badId");
    }
    let validity = left.parse::<u32>().ok().filter(|&v| v > 0).ok_or("error.badId")?;
    let uid = right.parse::<u32>().ok().filter(|&v| v > 0).ok_or("error.badId")?;
    Ok((validity, uid))
}

pub fn valid_part(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= 32
        && part.split('.').all(|seg| {
            !seg.is_empty()
                && seg.bytes().all(|b| b.is_ascii_digit())
                && seg.parse::<u32>().is_ok_and(|n| n > 0)
        })
}
