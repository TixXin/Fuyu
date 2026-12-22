use std::{future::Future, time::Duration};

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use reqwest::Url;
use serde_json::Value;

use super::{
    caldav::normalize_hex_color,
    graph_auth,
    ics::CalendarEvent,
    meeting_link::meeting_link,
    sources::{CalendarSource, SubCalendar},
};
use fuyu_base::user_error::UserError;

pub const GRAPH_BASE: &str = "https://graph.microsoft.com/v1.0";
const MAX_CALENDARS: usize = 20;
const MAX_EVENTS: usize = 1000;
const MAX_PAGES: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphCalendar {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

fn preset_color(name: &str) -> Option<String> {
    let hex = match name {
        "lightBlue" => "#5db4ee",
        "lightGreen" => "#7ac14a",
        "lightOrange" => "#f59b4b",
        "lightGray" => "#aab0b8",
        "lightYellow" => "#f4cc3a",
        "lightTeal" => "#4cc3b1",
        "lightPink" => "#f080b0",
        "lightBrown" => "#b8895d",
        "lightRed" => "#e8665f",
        _ => return None,
    };
    Some(hex.to_string())
}

pub fn account_of(profile: &Value) -> Option<String> {
    text(profile, "mail").or_else(|| text(profile, "userPrincipalName")).map(str::to_string)
}

pub fn calendars_of(list: &Value) -> Vec<GraphCalendar> {
    let mut found: Vec<GraphCalendar> = Vec::new();
    for item in list.get("value").and_then(Value::as_array).into_iter().flatten() {
        let (Some(id), Some(name)) = (text(item, "id"), text(item, "name")) else { continue };
        let color = text(item, "hexColor").and_then(normalize_hex_color).or_else(|| text(item, "color").and_then(preset_color));
        if found.len() < MAX_CALENDARS {
            found.push(GraphCalendar { id: id.to_string(), name: name.to_string(), color });
        }
    }
    found
}

pub fn sub_calendars(calendars: &[GraphCalendar]) -> Vec<SubCalendar> {
    let mut found: Vec<SubCalendar> = Vec::new();
    for calendar in calendars {
        match found.iter_mut().find(|item| item.name == calendar.name) {
            Some(existing) => {
                if existing.color.is_none() {
                    existing.color.clone_from(&calendar.color);
                }
            }
            None => found.push(SubCalendar { name: calendar.name.clone(), color: calendar.color.clone() }),
        }
    }
    found
}

fn naive_of(moment: &Value) -> Option<NaiveDateTime> {
    let raw = text(moment, "dateTime")?;
    NaiveDateTime::parse_from_str(raw.get(..19)?, "%Y-%m-%dT%H:%M:%S").ok()
}

fn local_midnight_ms(day: NaiveDate) -> Option<i64> {
    Local.from_local_datetime(&day.and_hms_opt(0, 0, 0)?).earliest().map(|at| at.timestamp_millis())
}

fn https_link(value: Option<&str>) -> Option<String> {
    value.filter(|link| link.starts_with("https://") && !link.contains(char::is_whitespace)).map(str::to_string)
}

fn event_of(item: &Value, calendar: &str) -> Option<CalendarEvent> {
    if item.get("isCancelled").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let all_day = item.get("isAllDay").and_then(Value::as_bool) == Some(true);
    let start = naive_of(item.get("start")?)?;
    let end = naive_of(item.get("end")?)?;
    let (start_ms, end_ms) = if all_day {
        (local_midnight_ms(start.date())?, local_midnight_ms(end.date().max(start.date().succ_opt()?))?)
    } else {
        (start.and_utc().timestamp_millis(), end.and_utc().timestamp_millis().max(start.and_utc().timestamp_millis()))
    };
    let location = item.get("location").and_then(|place| text(place, "displayName")).map(str::to_string);
    let joined = https_link(item.get("onlineMeeting").and_then(|meeting| text(meeting, "joinUrl"))).or_else(|| https_link(text(item, "onlineMeetingUrl")));
    let meeting = joined.or_else(|| meeting_link(&[location.as_deref(), text(item, "bodyPreview")]));
    let id = text(item, "id")?;
    Some(CalendarEvent {
        uid: text(item, "iCalUId").map_or_else(|| format!("graph:{id}"), str::to_string),
        title: text(item, "subject").unwrap_or_default().to_string(),
        start_ms,
        end_ms,
        all_day,
        location,
        meeting_link: meeting,
        calendar: calendar.to_string(),
        declined: item.get("responseStatus").and_then(|status| text(status, "response")) == Some("declined"),
        free: text(item, "showAs") == Some("free"),
    })
}

pub fn events_of(page: &Value, calendar: &str) -> (Vec<CalendarEvent>, Option<String>) {
    let events = page.get("value").and_then(Value::as_array).into_iter().flatten().filter_map(|item| event_of(item, calendar)).collect();
    (events, text(page, "@odata.nextLink").map(str::to_string))
}

pub fn follows(base: &str, next: &str) -> bool {
    match (Url::parse(base), Url::parse(next)) {
        (Ok(base), Ok(next)) => base.scheme() == next.scheme() && base.host_str() == next.host_str() && base.port() == next.port(),
        _ => false,
    }
}

fn api_url(base: &str, segments: &[&str], query: &[(&str, &str)]) -> Result<Url, UserError> {
    let mut url = Url::parse(base).map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?;
    url.path_segments_mut()
        .map_err(|()| UserError::new("internal", "Something went wrong inside the island."))?
        .pop_if_empty()
        .extend(segments);
    url.query_pairs_mut().extend_pairs(query);
    Ok(url)
}

fn client() -> Result<reqwest::Client, UserError> {
    let builder = reqwest::Client::builder().timeout(Duration::from_secs(20)).user_agent(concat!("Fuyu/", env!("CARGO_PKG_VERSION")));
    crate::system::proxy::apply_reqwest(builder)?
        .build()
        .map_err(|error| super::fetch::http_error(UserError::new("http.client", "Could not set up the connection."), error))
}

fn turned_away() -> UserError {
    UserError::new("calendar.status", "The calendar answered 401.").arg("status", 401)
}

async fn get(client: &reqwest::Client, url: Url, token: &str, id: &str) -> Result<Value, UserError> {
    let response = client
        .get(url)
        .bearer_auth(token)
        .header("Accept", "application/json")
        .header("Prefer", "outlook.timezone=\"UTC\"")
        .send()
        .await
        .map_err(|error| super::fetch::http_error(UserError::new("calendar.unreachable", "Could not reach the calendar."), error))?;
    match response.status().as_u16() {
        401 => {
            graph_auth::forget_access(id);
            return Err(turned_away());
        }
        403 => return Err(UserError::new("calendar.graphConsentRequired", "Microsoft did not allow reading this calendar; ask the organization's admin to approve it.")),
        429 => return Err(UserError::new("calendar.rateLimited", "The calendar service is rate-limiting requests; try again later.")),
        status if !(200..300).contains(&status) => return Err(UserError::new("calendar.status", format!("The calendar answered {status}.")).arg("status", status)),
        _ => {}
    }
    response.json::<Value>().await.map_err(|error| super::fetch::http_error(UserError::new("calendar.read", "Could not read the calendar."), error))
}

pub async fn profile(base: &str, token: &str) -> Result<(Value, Vec<GraphCalendar>), UserError> {
    let client = client()?;
    let me = get(&client, api_url(base, &["me"], &[("$select", "displayName,mail,userPrincipalName")])?, token, "").await?;
    let list = get(&client, api_url(base, &["me", "calendars"], &[("$select", "id,name,hexColor,color,isDefaultCalendar"), ("$top", "50")])?, token, "").await?;
    Ok((me, calendars_of(&list)))
}

pub async fn fetch(base: &str, token: &str, id: &str, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<(Vec<CalendarEvent>, Vec<SubCalendar>), UserError> {
    let client = client()?;
    let list = get(&client, api_url(base, &["me", "calendars"], &[("$select", "id,name,hexColor,color,isDefaultCalendar"), ("$top", "50")])?, token, id).await?;
    let calendars = calendars_of(&list);
    let (start, end) = (from.format("%Y-%m-%dT%H:%M:%SZ").to_string(), to.format("%Y-%m-%dT%H:%M:%SZ").to_string());
    let select = "id,iCalUId,subject,start,end,isAllDay,isCancelled,showAs,location,bodyPreview,onlineMeeting,onlineMeetingUrl,responseStatus";
    let mut events = Vec::new();
    for calendar in &calendars {
        let first = api_url(
            base,
            &["me", "calendars", &calendar.id, "calendarView"],
            &[("startDateTime", &start), ("endDateTime", &end), ("$top", "200"), ("$select", select)],
        )?;
        let (mut next, mut pages, mut count) = (Some(first), 0, 0);
        while let Some(url) = next.take() {
            let page = get(&client, url, token, id).await?;
            let (found, link) = events_of(&page, &calendar.name);
            count += found.len();
            events.extend(found);
            pages += 1;
            next = link.filter(|link| count < MAX_EVENTS && pages < MAX_PAGES && follows(base, link)).and_then(|link| Url::parse(&link).ok());
        }
    }
    Ok((events, sub_calendars(&calendars)))
}

pub async fn read(source: &CalendarSource, secret: &str, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<(Vec<CalendarEvent>, Vec<SubCalendar>), UserError> {
    let client_id = graph_auth::client_id().ok_or_else(graph_auth::not_configured)?;
    read_from(GRAPH_BASE, &source.id, secret, &client_id, (from, to), graph_auth::post_form).await
}

pub(super) async fn read_from<P, F>(
    base: &str,
    id: &str,
    secret: &str,
    client_id: &str,
    (from, to): (DateTime<Utc>, DateTime<Utc>),
    mut post: P,
) -> Result<(Vec<CalendarEvent>, Vec<SubCalendar>), UserError>
where
    P: FnMut(String, String) -> F,
    F: Future<Output = Result<Value, UserError>>,
{
    let mut secret = secret.to_string();
    let mut again = true;
    loop {
        let access = graph_auth::access_token(id, &secret, client_id, &mut post).await?;
        if let Some(rotated) = access.rotated {
            secret = graph_auth::secret_json(&rotated);
            let (id, secret) = (id.to_string(), secret.clone());
            let _ = tokio::task::spawn_blocking(move || super::sources::save_secret(&id, &secret)).await;
        }
        match fetch(base, &access.token, id, from, to).await {
            Err(error) if again && error == turned_away() => again = false,
            answer => return answer,
        }
    }
}
