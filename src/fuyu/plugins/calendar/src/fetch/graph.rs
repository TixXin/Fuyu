use fuyu_contracts_planner::calendar::Event;
use fuyu_plugin::api::Caller;
use fuyu_system_machine::secrets::Set;
use serde_json::Value;

use super::{Call, Fetched, Services, Task, scrub, text};
use crate::civil::{DAY_MS, date_string, day_of, parse_date};
use crate::ics::Window;
use crate::link::meeting_link;
use crate::model::{Problem, SubCalendar};

const BASE: &str = "https://graph.microsoft.com/v1.0";
const TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const SCOPES: &str = "offline_access User.Read Calendars.Read";
const MAX_CALENDARS: usize = 20;
const MAX_EVENTS: usize = 1_000;
const MAX_PAGES: usize = 10;

pub fn client_id() -> Option<&'static str> {
    option_env!("FUYU_MS_GRAPH_CLIENT_ID").map(str::trim).filter(|id| id.len() == 36)
}

pub fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn words<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

fn preset(name: &str) -> Option<&'static str> {
    Some(match name {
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
    })
}

fn calendars_of(list: &Value) -> Vec<(String, SubCalendar)> {
    let items = list.get("value").and_then(Value::as_array).into_iter().flatten();
    items
        .filter_map(|item| {
            let color = words(item, "hexColor")
                .filter(|hex| hex.len() == 7 && hex.starts_with('#'))
                .map(str::to_ascii_lowercase)
                .or_else(|| words(item, "color").and_then(preset).map(str::to_owned));
            let name = words(item, "name")?.to_owned();
            Some((words(item, "id")?.to_owned(), SubCalendar { name, color }))
        })
        .take(MAX_CALENDARS)
        .collect()
}

fn moment(value: &Value) -> Option<i64> {
    let written = words(value, "dateTime")?.get(..19)?;
    let (date, time) = written.split_once('T')?;
    let mut parts = time.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (parts.next()??, parts.next()??, parts.next()??);
    Some(parse_date(date)? * DAY_MS + (hour * 3600 + minute * 60 + second) * 1_000)
}

fn https(value: Option<&str>) -> Option<String> {
    value.filter(|link| link.starts_with("https://") && !link.contains(char::is_whitespace)).map(str::to_owned)
}

pub fn event_of(item: &Value, calendar: &str) -> Option<Event> {
    if item.get("isCancelled").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let all_day = item.get("isAllDay").and_then(Value::as_bool) == Some(true);
    let start = moment(item.get("start")?)?;
    let end = moment(item.get("end")?)?;
    let (start_ms, end_ms) = if all_day {
        let first = day_of(start);
        (first * DAY_MS, day_of(end).max(first + 1) * DAY_MS)
    } else {
        (start, end.max(start))
    };
    let location = item.get("location").and_then(|place| words(place, "displayName")).map(str::to_owned);
    let joined = https(item.get("onlineMeeting").and_then(|meeting| words(meeting, "joinUrl")))
        .or_else(|| https(words(item, "onlineMeetingUrl")));
    let link = joined.or_else(|| meeting_link(&[location.as_deref().unwrap_or(""), words(item, "bodyPreview").unwrap_or("")]));
    let id = words(item, "id")?;
    Some(Event::new()
        .with_uid(words(item, "iCalUId").map_or_else(|| format!("graph:{id}"), str::to_owned))
        .with_title(words(item, "subject").unwrap_or_default().to_owned())
        .with_start_ms(start_ms)
        .with_end_ms(end_ms)
        .with_all_day(all_day)
        .with_location(location)
        .with_meeting_link(link)
        .with_calendar(calendar.to_owned())
        .with_declined(item.get("responseStatus").and_then(|status| words(status, "response")) == Some("declined"))
        .with_free(words(item, "showAs") == Some("free")))
}

async fn access(services: &Services, id: &str, secret: &str, client: &str) -> Result<(String, Option<String>), Problem> {
    let held: Value = serde_json::from_str(secret).map_err(|_| Problem::new("calendar.graphReauth"))?;
    let refresh = words(&held, "refreshToken").ok_or_else(|| Problem::new("calendar.graphReauth"))?;
    let body = format!(
        "grant_type=refresh_token&refresh_token={}&client_id={}&scope={}",
        encode(refresh),
        encode(client),
        encode(SCOPES)
    );
    let headers = vec![("Content-Type".to_owned(), "application/x-www-form-urlencoded".to_owned())];
    let call = Call { method: "POST", headers, body, timeout_ms: 20_000, ..Call::get(TOKEN_URL) };
    let (answer, reply) = text(&services.net, call, &[refresh]).await?;
    if answer.status / 100 != 2 {
        let status = answer.status;
        return Err(Problem::new(match status {
            400 | 401 => "calendar.graphReauth",
            429 => "calendar.rateLimited",
            _ => "calendar.graphAuthFailed",
        }));
    }
    let reply: Value = serde_json::from_str(&reply).map_err(|_| Problem::new("calendar.graphAuthFailed"))?;
    let token = words(&reply, "access_token").ok_or_else(|| Problem::new("calendar.graphAuthFailed"))?.to_owned();
    let Some(rotated) = words(&reply, "refresh_token").filter(|rotated| *rotated != refresh) else {
        return Ok((token, None));
    };
    let kept = serde_json::json!({ "refreshToken": rotated, "tenantId": "common" }).to_string();
    let set = Set::new(id.to_owned(), kept.clone());
    services
        .secrets
        .set(Caller::default(), set)
        .await
        .map_err(|failure| Problem::with("calendar.secretUnreadable", scrub(&failure.message, &[rotated])))?;
    Ok((token, Some(kept)))
}

async fn get(services: &Services, url: &str, token: &str) -> Result<Value, Problem> {
    let headers = vec![
        ("Authorization".to_owned(), format!("Bearer {token}")),
        ("Accept".to_owned(), "application/json".to_owned()),
        ("Prefer".to_owned(), "outlook.timezone=\"UTC\"".to_owned()),
    ];
    let call = Call { headers, timeout_ms: 20_000, ..Call::get(url) };
    let (answer, body) = text(&services.net, call, &[token]).await?;
    match answer.status {
        status if status / 100 == 2 => serde_json::from_str(&body).map_err(|_| Problem::new("calendar.read")),
        401 => Err(Problem::with("calendar.status", "401")),
        403 => Err(Problem::new("calendar.graphConsentRequired")),
        429 => Err(Problem::new("calendar.rateLimited")),
        status => Err(Problem::with("calendar.status", status.to_string())),
    }
}

async fn events(services: &Services, token: &str, window: Window) -> Result<Fetched, Problem> {
    let list = get(services, &format!("{BASE}/me/calendars?%24select=id,name,hexColor,color,isDefaultCalendar&%24top=50"), token).await?;
    let stamp = |at: i64| {
        let seconds = at.rem_euclid(DAY_MS) / 1_000;
        format!("{}T{:02}:{:02}:{:02}Z", date_string(day_of(at)), seconds / 3600, seconds / 60 % 60, seconds % 60)
    };
    let select = "id,iCalUId,subject,start,end,isAllDay,isCancelled,showAs,location,bodyPreview,onlineMeeting,onlineMeetingUrl,responseStatus";
    let mut fetched = Fetched::default();
    for (id, calendar) in calendars_of(&list) {
        let mut next = Some(format!(
            "{BASE}/me/calendars/{}/calendarView?startDateTime={}&endDateTime={}&%24top=200&%24select={select}",
            encode(&id),
            stamp(window.from),
            stamp(window.to)
        ));
        let (mut pages, mut count) = (0, 0);
        while let Some(url) = next.take() {
            let page = get(services, &url, token).await?;
            let items = page.get("value").and_then(Value::as_array).into_iter().flatten();
            let before = fetched.events.len();
            fetched.events.extend(items.filter_map(|item| event_of(item, &calendar.name)));
            count += fetched.events.len() - before;
            pages += 1;
            next = words(&page, "@odata.nextLink")
                .filter(|link| count < MAX_EVENTS && pages < MAX_PAGES && link.starts_with("https://graph.microsoft.com/"))
                .map(str::to_owned);
        }
        if !fetched.calendars.iter().any(|known| known.name == calendar.name) {
            fetched.calendars.push(calendar);
        }
    }
    Ok(fetched)
}

pub async fn read(services: &Services, task: &Task, secret: &str, _now: i64) -> Result<Fetched, Problem> {
    let client = client_id().ok_or_else(|| Problem::new("calendar.graphNotConfigured"))?;
    let mut secret = secret.to_owned();
    let mut again = true;
    loop {
        let (token, rotated) = access(services, &task.source.id, &secret, client).await?;
        if let Some(rotated) = &rotated {
            secret.clone_from(rotated);
        }
        match events(services, &token, task.window).await {
            Err(problem) if again && problem.detail == "401" => again = false,
            Err(problem) => return Err(problem),
            Ok(mut fetched) => {
                fetched.secret = Some(secret);
                return Ok(fetched);
            }
        }
    }
}
