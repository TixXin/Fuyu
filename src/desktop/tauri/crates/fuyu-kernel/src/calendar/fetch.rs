use std::time::Duration;

use chrono::{DateTime, Utc};
use fuyu_base::user_error::UserError;

use super::{
    caldav, graph,
    ics::{events_between, events_between_for, CalendarEvent},
    sources::{self, CalendarSource, SourceKind, SubCalendar},
};
use crate::integration_health::sanitize_user_error;

const MAX_ICS_BYTES: usize = 16 * 1024 * 1024;

pub fn http_error(error: UserError, cause: reqwest::Error) -> UserError {
    error.detail(cause.without_url())
}

pub async fn fetch_ics(link: &str) -> Result<String, UserError> {
    let url = sources::ics_url(link)?;
    let shown = url.to_string();
    download(url)
        .await
        .map_err(|error| sanitize_user_error(error.redact(&shown).redact(link.trim()), &[&shown, link.trim()]))
}

fn is_public_holiday_url(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.host_str().is_some_and(super::snapshot::is_holiday_host)
        && url.path().starts_with("/holidays/")
        && url.query().is_none()
        && url.fragment().is_none()
}

fn should_retry_direct(url: &reqwest::Url, error: &UserError) -> bool {
    is_public_holiday_url(url)
        && matches!(
            error.code(),
            "calendar.unreachable" | "calendar.read" | "http.client" | "calendar.status" | "calendar.linkExpired"
        )
}

async fn download(url: reqwest::Url) -> Result<String, UserError> {
    let error = match fetch_ics_once(&url, false, Duration::from_secs(15)).await {
        Ok(text) => return Ok(text),
        Err(error) => error,
    };
    let host = url.host_str().unwrap_or_default();
    let port = url.port_or_known_default().unwrap_or(443);
    if should_retry_direct(&url, &error) && crate::system::proxy::should_use_proxy_for(host, port) {
        if let Ok(text) = fetch_ics_once(&url, true, Duration::from_secs(10)).await {
            return Ok(text);
        }
    }
    Err(error)
}

async fn fetch_ics_once(url: &reqwest::Url, direct: bool, timeout: Duration) -> Result<String, UserError> {
    let builder = reqwest::Client::builder()
        .timeout(timeout)
        .user_agent(concat!("Fuyu/", env!("CARGO_PKG_VERSION")));
    let client = (if direct {
        Ok(builder.no_proxy())
    } else {
        super::host::apply_proxy(builder)
    })?
    .build()
    .map_err(|error| http_error(UserError::new("http.client", "Could not set up the connection."), error))?;
    let response = client.get(url.clone()).send().await.map_err(|error| http_error(UserError::new("calendar.unreachable", "Could not reach the calendar."), error))?;
    match response.status().as_u16() {
        401 | 403 | 404 => return Err(UserError::new("calendar.linkExpired", "The subscription link has expired, or does not allow access.")),
        429 => return Err(UserError::new("calendar.rateLimited", "The calendar service is rate-limiting requests; try again later.")),
        status if !(200..300).contains(&status) => return Err(UserError::new("calendar.status", format!("The calendar answered {status}.")).arg("status", status)),
        _ => {}
    }
    let bytes = response.bytes().await.map_err(|error| http_error(UserError::new("calendar.read", "Could not read the calendar."), error))?;
    if bytes.len() > MAX_ICS_BYTES {
        return Err(UserError::new("calendar.tooLarge", "The calendar is too large."));
    }
    let text = String::from_utf8_lossy(&ungzip(&bytes)?).to_string();
    if !text.contains("BEGIN:VCALENDAR") {
        return Err(UserError::new("calendar.notIcs", "This link is not a calendar (iCalendar)."));
    }
    Ok(text)
}

pub fn ungzip(bytes: &[u8]) -> Result<Vec<u8>, UserError> {
    use std::io::Read;
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        return Ok(bytes.to_vec());
    }
    let mut unpacked = Vec::new();
    flate2::read::GzDecoder::new(bytes)
        .take(MAX_ICS_BYTES as u64 + 1)
        .read_to_end(&mut unpacked)
        .map_err(|_| UserError::new("calendar.corrupt", "The calendar is damaged."))?;
    if unpacked.len() > MAX_ICS_BYTES {
        return Err(UserError::new("calendar.tooLarge", "The calendar is too large."));
    }
    Ok(unpacked)
}

pub fn events_from_feeds(source: &CalendarSource, feeds: &[caldav::CalendarFeed], from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<CalendarEvent> {
    let custom_ics_name = source.kind == SourceKind::Ics && !source.name.trim().is_empty() && source.name != source.host;
    let mut events = Vec::new();
    for feed in feeds {
        let sub_name = feed.displayname.as_deref().map(str::trim).filter(|name| !name.is_empty());
        for text in &feed.texts {
            let parsed = match source.kind {
                SourceKind::Ics => events_between(text, from, to),
                SourceKind::Caldav => events_between_for(text, from, to, Some(&source.username)),
                SourceKind::MicrosoftGraph => Vec::new(),
            };
            for mut event in parsed {
                if let Some(name) = sub_name {
                    event.calendar = name.to_string();
                } else if custom_ics_name {
                    event.calendar = source.name.clone();
                }
                if event.calendar.trim().is_empty() {
                    event.calendar = source.name.clone();
                }
                events.push(event);
            }
        }
    }
    events
}

pub fn discovered_sub_calendars(source: &CalendarSource, feeds: &[caldav::CalendarFeed]) -> Vec<SubCalendar> {
    if source.kind != SourceKind::Caldav {
        return Vec::new();
    }
    let mut found: Vec<SubCalendar> = Vec::new();
    for feed in feeds {
        let name = feed
            .displayname
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(source.name.as_str())
            .to_string();
        if name.is_empty() {
            continue;
        }
        if let Some(existing) = found.iter_mut().find(|item| item.name == name) {
            if existing.color.is_none() && feed.color.is_some() {
                existing.color.clone_from(&feed.color);
            }
        } else {
            found.push(SubCalendar { name, color: feed.color.clone() });
        }
    }
    found
}

pub async fn read_source(
    source: &CalendarSource,
    secret: &str,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<(Vec<CalendarEvent>, Vec<SubCalendar>), UserError> {
    let feeds = match source.kind {
        SourceKind::MicrosoftGraph => {
            return graph::read(source, secret, from, to)
                .await
                .map_err(|error| sanitize_user_error(error, &[secret, &source.username]));
        }
        SourceKind::Ics => vec![caldav::CalendarFeed {
            displayname: None,
            color: None,
            texts: vec![fetch_ics(secret).await.map_err(|error| sanitize_user_error(error, &[secret]))?],
        }],
        SourceKind::Caldav => {
            let account = caldav::Account { url: &source.url, username: &source.username, password: secret };
            caldav::fetch(&account, from, to)
                .await
                .map_err(|error| sanitize_user_error(error, &[secret, &source.username, &source.url]))?
        }
    };
    let calendars = discovered_sub_calendars(source, &feeds);
    Ok((events_from_feeds(source, &feeds, from, to), calendars))
}
