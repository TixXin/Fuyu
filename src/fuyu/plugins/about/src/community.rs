use std::collections::BTreeMap;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const RAW_BASE_URL: &str = "https://raw.githubusercontent.com/TixXin/fuyu/main/docs/assets/community/";
pub const API_BASE_URL: &str = "https://api.github.com/repos/TixXin/fuyu/contents/docs/assets/community/";
pub const SITE_BASE_URL: &str = "https://fuyu.tix.xin/lists/community/";
pub const COMMUNITY_PAGE_URL: &str = "https://github.com/TixXin/fuyu/tree/main/docs/assets/community";
pub const COMMUNITY_COPY_KEY: &str = "fuyu-community-copy";
pub const COMMUNITY_SWITCH_MS: u32 = 3_000;
pub const COMMUNITY_TIMEOUT_MS: u32 = 6_000;
pub const MAX_COMMUNITY_JSON_BYTES: usize = 1024 * 1024;
pub const MAX_QR_IMAGE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_LEGACY_IMAGE_CHARS: usize = 300 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommunityPlatform {
    Wechat,
    Qq,
    Discord,
    Telegram,
    Other,
}

impl CommunityPlatform {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "wechat" => Self::Wechat,
            "qq" => Self::Qq,
            "discord" => Self::Discord,
            "telegram" => Self::Telegram,
            _ => Self::Other,
        }
    }

    pub fn text_key(self) -> &'static str {
        match self {
            Self::Wechat => "community.platformWechat",
            Self::Qq => "community.platformQq",
            Self::Discord => "community.platformDiscord",
            Self::Telegram => "community.platformTelegram",
            Self::Other => "community.platformOther",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommunitySource {
    Raw,
    Api,
    Site,
}

pub const COMMUNITY_SOURCES: [CommunitySource; 3] = [
    CommunitySource::Raw,
    CommunitySource::Api,
    CommunitySource::Site,
];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Localized {
    #[serde(rename = "zh-CN")]
    pub zh: String,
    pub en: String,
}

impl Localized {
    pub fn pick(&self, locale: &str) -> &str {
        if is_zh(locale) {
            if self.zh.is_empty() { &self.en } else { &self.zh }
        } else if self.en.is_empty() {
            &self.zh
        } else {
            &self.en
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityGroup {
    pub id: String,
    pub platform: CommunityPlatform,
    pub name: Localized,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<Localized>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locales: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageKind {
    Png,
    Jpeg,
    Webp,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CachedImage {
    pub file: String,
    pub expires_at: Option<String>,
    pub saved_at: u64,
    pub kind: ImageKind,
}

impl Default for CachedImage {
    fn default() -> Self {
        Self { file: String::new(), expires_at: None, saved_at: 0, kind: ImageKind::Png }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CommunityCache {
    pub saved_at: u64,
    pub groups: Vec<CommunityGroup>,
    pub images: BTreeMap<String, CachedImage>,
}

impl CommunityCache {
    pub fn image_for(&self, group: &CommunityGroup) -> Option<&CachedImage> {
        let file = group.qr.as_deref()?;
        let cached = self.images.get(file)?;
        (cached.expires_at == group.expires_at).then_some(cached)
    }

    pub fn update_groups(&mut self, groups: Vec<CommunityGroup>, saved_at: u64) -> Vec<String> {
        let mut removed = Vec::new();
        self.images.retain(|file, image| {
            let keep = groups.iter().any(|group| {
                group.qr.as_deref() == Some(file.as_str()) && group.expires_at == image.expires_at
            });
            if !keep {
                removed.push(file.clone());
            }
            keep
        });
        self.saved_at = saved_at;
        self.groups = groups;
        removed
    }

    pub fn put_image(&mut self, group: &CommunityGroup, saved_at: u64, kind: ImageKind) -> bool {
        let Some(file) = group.qr.as_ref() else {
            return false;
        };
        let known = self.groups.iter().any(|item| {
            item.qr.as_deref() == Some(file.as_str()) && item.expires_at == group.expires_at
        });
        if !known {
            return false;
        }
        self.images.insert(
            file.clone(),
            CachedImage {
                file: file.clone(),
                expires_at: group.expires_at.clone(),
                saved_at,
                kind,
            },
        );
        true
    }
}

pub struct LegacyCommunityCopy {
    pub cache: CommunityCache,
    pub files: Vec<(String, Vec<u8>)>,
}

pub fn is_zh(locale: &str) -> bool {
    locale.starts_with("zh")
}

pub fn canonical_locale(locale: &str) -> &'static str {
    if is_zh(locale) { "zh-CN" } else { "en" }
}

pub fn community_url(source: CommunitySource, file: &str) -> String {
    match source {
        CommunitySource::Raw => format!("{RAW_BASE_URL}{file}"),
        CommunitySource::Api => format!("{API_BASE_URL}{file}?ref=main"),
        CommunitySource::Site => format!("{SITE_BASE_URL}{file}"),
    }
}

pub fn qr_rel_path(file: &str) -> String {
    format!("qr/{file}")
}

pub fn qr_asset(file: &str) -> String {
    format!("data:qr/{file}")
}

pub fn is_valid_image_name(raw: &str) -> bool {
    let Some((stem, ext)) = raw.rsplit_once('.') else {
        return false;
    };
    if !matches!(ext, "png" | "jpg" | "jpeg" | "webp") {
        return false;
    }
    let mut chars = stem.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

pub fn is_valid_number(raw: &str) -> bool {
    (1..=32).contains(&raw.len())
        && raw.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn parse_https_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let rest = trimmed.strip_prefix("https://")?;
    if rest.is_empty() || trimmed.bytes().any(|b| b.is_ascii_whitespace() || b.is_ascii_control()) {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || host.contains('@') {
        return None;
    }
    Some(trimmed.to_owned())
}

pub fn parse_date(raw: &str) -> Option<(i32, u32, u32)> {
    let bytes = raw.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i32 = raw[0..4].parse().ok()?;
    let month: u32 = raw[5..7].parse().ok()?;
    let day: u32 = raw[8..10].parse().ok()?;
    if !(1..=12).contains(&month) {
        return None;
    }
    let max_day = days_in_month(year, month);
    if !(1..=max_day).contains(&day) {
        return None;
    }
    Some((year, month, day))
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

pub fn civil_from_local_ms(local_ms: u64) -> (i32, u32, u32, u32, u32) {
    let total_seconds = local_ms / 1_000;
    let days = (total_seconds / 86_400) as i64;
    let day_secs = total_seconds % 86_400;
    let hour = (day_secs / 3_600) as u32;
    let minute = ((day_secs % 3_600) / 60) as u32;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + i64::from(m <= 2)) as i32;
    (year, m as u32, d as u32, hour, minute)
}

pub fn format_local_datetime(local_ms: u64) -> String {
    let (year, month, day, hour, minute) = civil_from_local_ms(local_ms);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

pub fn is_expired(group: &CommunityGroup, local_ms: u64) -> bool {
    let Some(raw) = group.expires_at.as_deref() else {
        return false;
    };
    let Some(exp) = parse_date(raw) else {
        return false;
    };
    let (y, m, d, _, _) = civil_from_local_ms(local_ms);
    (y, m, d) > exp
}

pub fn groups_for_locale<'a>(groups: &'a [CommunityGroup], locale: &str) -> Vec<&'a CommunityGroup> {
    let code = canonical_locale(locale);
    groups
        .iter()
        .filter(|group| {
            group
                .locales
                .as_ref()
                .is_none_or(|locales| locales.iter().any(|item| item == code))
        })
        .collect()
}

pub fn detect_image_format(bytes: &[u8]) -> Option<ImageKind> {
    if bytes.len() >= 8 && bytes.starts_with(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some(ImageKind::Png)
    } else if bytes.len() >= 3 && bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(ImageKind::Jpeg)
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some(ImageKind::Webp)
    } else {
        None
    }
}

fn parse_localized(value: Option<&Value>) -> Option<Localized> {
    let value = value?;
    if let Some(raw) = value.as_str() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        return Some(Localized { zh: trimmed.to_owned(), en: trimmed.to_owned() });
    }
    let map = value.as_object()?;
    let zh = map.get("zh-CN").and_then(Value::as_str).map(str::trim).unwrap_or("");
    let en = map.get("en").and_then(Value::as_str).map(str::trim).unwrap_or("");
    if zh.is_empty() && en.is_empty() {
        return None;
    }
    Some(Localized {
        zh: if zh.is_empty() { en.to_owned() } else { zh.to_owned() },
        en: if en.is_empty() { zh.to_owned() } else { en.to_owned() },
    })
}

fn parse_group(value: &Value) -> Option<CommunityGroup> {
    let obj = value.as_object()?;
    let id = obj.get("id").and_then(Value::as_str)?.trim();
    if id.is_empty() {
        return None;
    }
    let name = parse_localized(obj.get("name"))?;
    let platform = obj
        .get("platform")
        .and_then(Value::as_str)
        .map(CommunityPlatform::parse)
        .unwrap_or(CommunityPlatform::Other);
    let qr = obj
        .get("qr")
        .and_then(Value::as_str)
        .filter(|raw| is_valid_image_name(raw))
        .map(str::to_owned);
    let number = obj
        .get("number")
        .and_then(Value::as_str)
        .filter(|raw| is_valid_number(raw))
        .map(str::to_owned);
    let link = obj
        .get("link")
        .and_then(Value::as_str)
        .and_then(parse_https_url);
    if qr.is_none() && number.is_none() && link.is_none() {
        return None;
    }
    let expires_at = obj
        .get("expiresAt")
        .and_then(Value::as_str)
        .filter(|raw| parse_date(raw).is_some())
        .map(str::to_owned);
    let locales = obj.get("locales").and_then(Value::as_array).and_then(|arr| {
        let mut out = Vec::new();
        for known in ["zh-CN", "en"] {
            if arr.iter().any(|item| item.as_str() == Some(known)) {
                out.push(known.to_owned());
            }
        }
        (!out.is_empty()).then_some(out)
    });
    Some(CommunityGroup {
        id: id.to_owned(),
        platform,
        name,
        note: parse_localized(obj.get("note")),
        qr,
        expires_at,
        number,
        link,
        locales,
    })
}

pub fn parse_community_list(raw: &Value) -> Option<Vec<CommunityGroup>> {
    let obj = raw.as_object()?;
    if obj.get("version").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    let items = obj.get("groups").and_then(Value::as_array)?;
    Some(items.iter().filter_map(parse_group).collect())
}

fn parse_data_image(raw: &str) -> Option<(ImageKind, Vec<u8>)> {
    if raw.len() > MAX_LEGACY_IMAGE_CHARS {
        return None;
    }
    let (prefix, encoded) = raw.split_once(";base64,")?;
    let declared = match prefix {
        "data:image/png" => ImageKind::Png,
        "data:image/jpeg" => ImageKind::Jpeg,
        "data:image/webp" => ImageKind::Webp,
        _ => return None,
    };
    let bytes = STANDARD.decode(encoded).ok()?;
    if bytes.len() > MAX_QR_IMAGE_BYTES {
        return None;
    }
    let detected = detect_image_format(&bytes)?;
    (detected == declared).then_some((detected, bytes))
}

pub fn parse_legacy_copy(raw: &str) -> Option<LegacyCommunityCopy> {
    let parsed: Value = serde_json::from_str(raw).ok()?;
    let obj = parsed.as_object()?;
    if obj.get("version").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    let saved_at = obj.get("savedAt").and_then(Value::as_u64).filter(|v| *v > 0)?;
    let groups = parse_community_list(obj.get("list")?)?;
    let mut cache = CommunityCache { saved_at, groups, images: BTreeMap::new() };
    let mut files = Vec::new();
    if let Some(images) = obj.get("images").and_then(Value::as_object) {
        for (file, entry) in images {
            if !is_valid_image_name(file) {
                continue;
            }
            let Some(entry_obj) = entry.as_object() else {
                continue;
            };
            let Some(data) = entry_obj.get("data").and_then(Value::as_str) else {
                continue;
            };
            let Some(img_saved_at) = entry_obj.get("savedAt").and_then(Value::as_u64).filter(|v| *v > 0) else {
                continue;
            };
            let expires_at = match entry_obj.get("expiresAt") {
                Some(Value::Null) | None => None,
                Some(Value::String(date)) if parse_date(date).is_some() => Some(date.clone()),
                _ => continue,
            };
            let Some(group) = cache.groups.iter().find(|g| g.qr.as_deref() == Some(file.as_str()) && g.expires_at == expires_at).cloned() else {
                continue;
            };
            let Some((kind, bytes)) = parse_data_image(data) else {
                continue;
            };
            if cache.put_image(&group, img_saved_at, kind) {
                files.push((file.clone(), bytes));
            }
        }
    }
    Some(LegacyCommunityCopy { cache, files })
}
