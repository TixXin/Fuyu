use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_contracts_planner::calendar::{Calendar as Read, Events, Read as ReadEvents, Sources};
use fuyu_contracts_planner::calendar_source::{CalendarSource, Feed, Id, MAX_EVENTS, Window};
use fuyu_contracts_planner::holidays::{Between, Day, Days, Holidays};
use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_system_base::timer::{After, Timer};
use fuyu_system_net::net::Net;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agenda::{Mark, Special};
use crate::civil::{DAY_MS, civil_from_days, date_string, parse_date};
use crate::fetch::{Call, text};

pub const REFRESH_TIMER: &str = "refresh";
pub const INBOX_TIMER: &str = "inbox";
const KEPT_MS: i64 = 30 * DAY_MS;
const EMPTY_MS: i64 = DAY_MS;
const MIRRORS: [&str; 3] = [
    "https://cdn.jsdelivr.net/gh/NateScarlet/holiday-cn@master/",
    "https://fastly.jsdelivr.net/gh/NateScarlet/holiday-cn@master/",
    "https://raw.githubusercontent.com/NateScarlet/holiday-cn/master/",
];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Year {
    pub days: Vec<Day>,
    pub fetched_ms: i64,
}

impl Year {
    pub fn fresh(&self, now: i64) -> bool {
        let lasts = if self.days.is_empty() { EMPTY_MS } else { KEPT_MS };
        (0..lasts).contains(&(now - self.fetched_ms))
    }
}

pub enum Sent {
    Put(String, Feed),
    Remove(String, String),
    Year(i32, Year),
}

#[derive(Default)]
pub struct Shared {
    pub events: Events,
    pub sources: Sources,
    pub window: Window,
    pub marks: BTreeMap<i64, Special>,
    pub years: BTreeMap<i32, Year>,
    pub feeds: Vec<(String, String)>,
    pub inbox: Vec<Sent>,
    pub now: i64,
}

#[derive(Clone)]
pub struct Served {
    pub shared: Arc<Mutex<Shared>>,
    pub timer: Arc<dyn Timer>,
    pub net: Arc<dyn Net>,
    pub clock: Arc<dyn Fn() -> i64 + Send + Sync>,
}

impl Shared {
    pub fn keep_only(&mut self, on: &dyn Fn(&str) -> bool) {
        self.feeds.retain(|(owner, _)| on(owner));
        self.inbox.retain(|sent| match sent {
            Sent::Put(owner, _) | Sent::Remove(owner, _) => on(owner),
            Sent::Year(..) => true,
        });
    }
}

pub fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Served {
    async fn soon(&self, id: &str) -> Result<(), Failure> {
        let after = After::new(id.to_owned(), 1_000);
        self.timer.after(Caller::default(), after).await
    }
}

fn fits(id: &str) -> bool {
    let mut chars = id.chars();
    id.len() <= 63
        && chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
}

fn owner(caller: &Caller) -> Result<String, Failure> {
    caller.plugin().map(str::to_owned).ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "only a plugin adds a calendar"))
}

impl Read for Served {
    fn events(&self, _: Caller, request: ReadEvents) -> BoxFuture<'_, Result<Events, Failure>> {
        Box::pin(async move {
            if request.refresh {
                self.soon(REFRESH_TIMER).await?;
            }
            Ok(lock(&self.shared).events.clone())
        })
    }

    fn sources(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Sources, Failure>> {
        let sources = lock(&self.shared).sources.clone();
        Box::pin(async move { Ok(sources) })
    }
}

impl CalendarSource for Served {
    fn window(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Window, Failure>> {
        let window = lock(&self.shared).window;
        Box::pin(async move { Ok(window) })
    }

    fn put(&self, caller: Caller, mut feed: Feed) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let owner = owner(&caller)?;
            if !fits(&feed.id) {
                return Err(Failure::new(Failure::BAD_PARAMS, "not a calendar id"));
            }
            feed.events.truncate(MAX_EVENTS);
            {
                let mut shared = lock(&self.shared);
                let key = (owner.clone(), feed.id.clone());
                if !shared.feeds.contains(&key) {
                    if shared.feeds.len() >= fuyu_contracts_planner::calendar_source::MAX_FEEDS {
                        return Err(Failure::new("busy", "too many calendars"));
                    }
                    shared.feeds.push(key);
                }
                shared.inbox.retain(|sent| !matches!(sent, Sent::Put(by, held) if *by == owner && held.id == feed.id));
                shared.inbox.push(Sent::Put(owner, feed));
            }
            self.soon(INBOX_TIMER).await
        })
    }

    fn remove(&self, caller: Caller, id: Id) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async move {
            let owner = owner(&caller)?;
            let found = {
                let mut shared = lock(&self.shared);
                let before = shared.feeds.len();
                shared.feeds.retain(|(by, held)| !(*by == owner && *held == id.id));
                shared.inbox.push(Sent::Remove(owner, id.id));
                before != shared.feeds.len()
            };
            self.soon(INBOX_TIMER).await?;
            Ok(found)
        })
    }
}

pub fn parse_year(body: &str, year: i32) -> Option<Vec<Day>> {
    let value: Value = serde_json::from_str(body).ok()?;
    if value.get("year").and_then(Value::as_i64).is_some_and(|written| written != i64::from(year)) {
        return None;
    }
    let days = value.get("days")?.as_array()?;
    Some(
        days.iter()
            .filter_map(|day| {
                let date = day.get("date")?.as_str()?;
                parse_date(date)?;
                Some(Day::new()
                    .with_date(date.to_owned())
                    .with_name(day.get("name").and_then(Value::as_str).unwrap_or("").trim().to_owned())
                    .with_off(day.get("isOffDay")?.as_bool()?))
            })
            .take(400)
            .collect(),
    )
}

async fn fetch_year(net: &Arc<dyn Net>, year: i32) -> Option<Vec<Day>> {
    for mirror in MIRRORS {
        let url = format!("{mirror}{year}.json");
        let call = Call { limit: 512 * 1024, timeout_ms: 8_000, ..Call::get(&url) };
        if let Ok((answer, body)) = text(net, call, &[]).await
            && answer.status / 100 == 2
            && let Some(days) = parse_year(&body, year)
        {
            return Some(days);
        }
    }
    None
}

impl Holidays for Served {
    fn days(&self, _: Caller, between: Between) -> BoxFuture<'_, Result<Days, Failure>> {
        Box::pin(async move {
            let bad = || Failure::new(Failure::BAD_PARAMS, "from and to are dates, at most three years apart");
            let from = parse_date(&between.from).ok_or_else(bad)?;
            let to = parse_date(&between.to).filter(|to| *to >= from && *to - from <= 1_096).ok_or_else(bad)?;
            let now = (self.clock)();
            let mut days = BTreeMap::<String, Day>::new();
            let mut unknown = Vec::new();
            let mut news = false;
            for year in civil_from_days(from).0..=civil_from_days(to).0 {
                let held = lock(&self.shared).years.get(&year).cloned();
                let held = match held {
                    Some(held) if held.fresh(now) => Some(held),
                    stale => match fetch_year(&self.net, year).await {
                        Some(found) => {
                            let found = Year { days: found, fetched_ms: now };
                            let mut shared = lock(&self.shared);
                            shared.years.insert(year, found.clone());
                            shared.inbox.push(Sent::Year(year, found.clone()));
                            news = true;
                            Some(found)
                        }
                        None => stale,
                    },
                };
                match held {
                    Some(held) if !held.days.is_empty() => days.extend(held.days.into_iter().map(|day| (day.date.clone(), day))),
                    _ => unknown.push(year),
                }
            }
            if news {
                self.soon(INBOX_TIMER).await?;
            }
            for (day, special) in lock(&self.shared).marks.range(from..=to) {
                let date = date_string(*day);
                let off = special.mark == Mark::Off;
                days.insert(date.clone(), Day::new().with_date(date).with_name(special.name.clone()).with_off(off));
            }
            days.retain(|date, _| *date >= between.from && *date <= between.to);
            Ok(Days::new().with_days(days.into_values().collect()).with_unknown_years(unknown))
        })
    }
}
