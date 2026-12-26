use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use super::xml::{Response, multistatus};
use super::{Call, Fetched, Services, Task, scrub, text};
use crate::civil::{DAY_MS, civil_from_days, day_of};
use crate::ics::{Reader, Reading, account_tokens};
use crate::model::{Problem, SubCalendar};

const MAX_CALENDARS: usize = 20;
const MAX_ITEMS: usize = 1_000;
const BATCH: usize = 100;

const DISCOVERY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav" xmlns:ic="http://apple.com/ns/ical/">
  <d:prop><d:current-user-principal/><c:calendar-home-set/><d:resourcetype/><d:displayname/><ic:calendar-color/></d:prop>
</d:propfind>"#;
const ITEMS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:"><d:prop><d:getetag/><d:resourcetype/></d:prop></d:propfind>"#;

fn origin(url: &str) -> String {
    let lowered = url.to_ascii_lowercase();
    let (scheme, rest) = lowered.split_once("://").unwrap_or(("", &lowered));
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or("");
    let authority = authority.strip_suffix(":443").unwrap_or(authority);
    format!("{scheme}://{authority}")
}

pub fn path_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.find('/').map_or("/", |at| &rest[at..])
}

pub fn join(base: &str, href: &str) -> Result<String, Problem> {
    let joined = if href.contains("://") {
        href.to_owned()
    } else if let Some(rest) = href.strip_prefix("//") {
        format!("https://{rest}")
    } else if href.starts_with('/') {
        format!("{}{href}", origin(base))
    } else {
        let path = path_of(base).split(['?', '#']).next().unwrap_or("/");
        let folder = path.rfind('/').map_or("/", |at| &path[..=at]);
        format!("{}{folder}{href}", origin(base))
    };
    if origin(&joined) != origin(base) {
        return Err(Problem::new("calendar.address"));
    }
    Ok(joined)
}

fn stamp(at: i64) -> String {
    let (year, month, day) = civil_from_days(day_of(at));
    let seconds = at.rem_euclid(DAY_MS) / 1_000;
    format!("{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

fn query(from: i64, to: i64) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
  <d:prop><c:calendar-data/></d:prop>
  <c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VEVENT">
    <c:time-range start="{}" end="{}"/>
  </c:comp-filter></c:comp-filter></c:filter>
</c:calendar-query>"#,
        stamp(from),
        stamp(to)
    )
}

fn multiget(hrefs: &[String]) -> String {
    let hrefs: String = hrefs
        .iter()
        .map(|href| format!("<d:href>{}</d:href>", href.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<c:calendar-multiget xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:getetag/><c:calendar-data/></d:prop>{hrefs}</c:calendar-multiget>"#
    )
}

struct Account<'a> {
    services: &'a Services,
    authorization: String,
    secrets: [&'a str; 2],
}

struct Reply {
    url: String,
    status: u16,
    body: String,
}

impl Account<'_> {
    async fn follow(&self, method: &str, url: &str, depth: &str, body: &str) -> Result<Reply, Problem> {
        let headers = vec![
            ("Authorization".to_owned(), self.authorization.clone()),
            ("Depth".to_owned(), depth.to_owned()),
            ("Content-Type".to_owned(), "application/xml; charset=utf-8".to_owned()),
        ];
        let call = Call { method, headers, body: body.to_owned(), ..Call::get(url) };
        let (answer, body) = text(&self.services.net, call, &self.secrets).await?;
        let landed = if answer.url.is_empty() { url.to_owned() } else { answer.url };
        if origin(&landed) != origin(url) {
            return Err(Problem::new("calendar.address"));
        }
        Ok(Reply { url: landed, status: answer.status, body })
    }

    async fn dav(&self, method: &str, url: &str, depth: &str, body: &str) -> Result<Reply, Problem> {
        checked(self.follow(method, url, depth, body).await?)
    }

    async fn probe(&self, url: &str) -> Result<Probe, Problem> {
        let reply = self.follow("PROPFIND", url, "0", DISCOVERY).await?;
        let status = reply.status;
        Ok(match checked(reply) {
            Ok(reply) => {
                let found = multistatus(&reply.body);
                let leads = found.iter().any(|r| r.is_calendar || r.home.is_some() || r.principal.is_some());
                if leads { Probe::Found(reply.url, found) } else { Probe::Missed(None) }
            }
            Err(problem) if matches!(status, 401 | 403 | 429) => return Err(problem),
            Err(problem) => Probe::Missed(Some(problem)),
        })
    }

    async fn entry(&self, base: &str) -> Result<(String, Vec<Response>), Problem> {
        let typed = match self.probe(base).await? {
            Probe::Found(at, found) => return Ok((at, found)),
            Probe::Missed(problem) => problem,
        };
        let known = join(base, "/.well-known/caldav")?;
        if known != base
            && let Ok(probe) = self.probe(&known).await.map_err(|problem| problem.code)
            && let Probe::Found(at, found) = probe
        {
            return Ok((at, found));
        }
        Err(typed.unwrap_or_else(|| Problem::new("calendar.notCalendar")))
    }

    async fn calendars(&self, base: &str) -> Result<Vec<(String, SubCalendar)>, Problem> {
        let (at, answer) = self.entry(base).await?;
        let named = |response: &Response| SubCalendar { name: response.displayname.clone().unwrap_or_default(), color: response.color.clone() };
        if let Some(calendar) = answer.iter().find(|response| response.is_calendar) {
            return Ok(vec![(at.clone(), named(calendar))]);
        }
        let home = match answer.iter().find_map(|response| response.home.clone()) {
            Some(home) => join(&at, &home)?,
            None => {
                let principal = answer.iter().find_map(|response| response.principal.as_deref());
                let principal = join(&at, principal.ok_or_else(|| Problem::new("calendar.notCalendar"))?)?;
                let reply = self.dav("PROPFIND", &principal, "0", DISCOVERY).await?;
                let home = multistatus(&reply.body).into_iter().find_map(|response| response.home);
                join(&reply.url, &home.ok_or_else(|| Problem::new("calendar.noCalendars"))?)?
            }
        };
        let listed = self.dav("PROPFIND", &home, "1", DISCOVERY).await?;
        let mut found = Vec::new();
        for response in multistatus(&listed.body).iter().filter(|response| response.is_calendar).take(MAX_CALENDARS) {
            found.push((join(&listed.url, &response.href)?, named(response)));
        }
        Ok(found)
    }

    async fn items(&self, calendar: &str, take: &mut impl FnMut(String)) -> Result<(), Problem> {
        let listed = self.dav("PROPFIND", calendar, "1", ITEMS).await?;
        let mut items = Vec::new();
        for response in multistatus(&listed.body).into_iter().filter(|response| !response.is_calendar) {
            let url = join(&listed.url, &response.href)?;
            let path = path_of(&url);
            if path != path_of(calendar) && path != path_of(&listed.url) && !path.ends_with('/') {
                items.push(response.href);
            }
        }
        items.truncate(MAX_ITEMS);
        for batch in items.chunks(BATCH) {
            let reply = self.dav("REPORT", calendar, "1", &multiget(batch)).await?;
            multistatus(&reply.body).into_iter().flat_map(|r| r.calendar_data).for_each(&mut *take);
        }
        Ok(())
    }

    async fn events(&self, calendar: &str, from: i64, to: i64, take: &mut impl FnMut(String)) -> Result<(), Problem> {
        let reply = self.follow("REPORT", calendar, "1", &query(from, to)).await?;
        if matches!(reply.status, 401 | 403) || (200..300).contains(&reply.status) {
            multistatus(&checked(reply)?.body).into_iter().flat_map(|r| r.calendar_data).for_each(&mut *take);
            return Ok(());
        }
        let refused = checked(reply).err();
        self.items(calendar, take).await.map_err(|problem| refused.unwrap_or(problem))
    }
}

enum Probe {
    Found(String, Vec<Response>),
    Missed(Option<Problem>),
}

fn checked(reply: Reply) -> Result<Reply, Problem> {
    match reply.status {
        401 | 403 => Err(Problem::new("calendar.login")),
        429 => Err(Problem::new("calendar.rateLimited")),
        status if !(200..300).contains(&status) => Err(Problem::with("calendar.status", status.to_string())),
        _ => Ok(reply),
    }
}

pub async fn read(services: &Services, task: &Task, password: &str) -> Result<Fetched, Problem> {
    let source = &task.source;
    let base = source.url.trim();
    if !base.get(..8).is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://")) {
        return Err(Problem::new("calendar.https"));
    }
    let login = STANDARD.encode(format!("{}:{password}", source.username));
    let account = Account { services, authorization: format!("Basic {login}"), secrets: [password, base] };
    let hide = |mut problem: Problem| {
        problem.detail = scrub(&problem.detail, &[password, base, &source.username]);
        problem
    };
    let mut fetched = Fetched::default();
    for (url, calendar) in account.calendars(base).await.map_err(hide)? {
        let reading = Reading { window: task.window, offset: task.offset, accounts: account_tokens(&source.username) };
        let mut reader = Reader::new(reading);
        let mut take = |data: String| {
            reader.push(&data);
            reader.push("\n");
        };
        account.events(&url, task.window.from, task.window.to, &mut take).await.map_err(hide)?;
        let parsed = reader.finish();
        let name = Some(calendar.name.clone())
            .filter(|name| !name.is_empty())
            .or(parsed.name)
            .unwrap_or_else(|| source.name.clone());
        let mut events = parsed.events;
        events.iter_mut().for_each(|event| event.calendar.clone_from(&name));
        fetched.events.extend(events);
        if !fetched.calendars.iter().any(|known| known.name == name) {
            fetched.calendars.push(SubCalendar { name, color: calendar.color });
        }
    }
    Ok(fetched)
}
