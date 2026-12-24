mod events;
mod property;
mod zones;

use std::collections::HashMap;

use fuyu_contracts_planner::calendar::Event;

use crate::civil::DAY_MS;
use crate::link::meeting_link;
use crate::zone::Zone;
use property::{Property, duration, stamp, text};
pub use property::Stamp;

const MAX_LOGICAL: usize = 256 * 1024;
const MAX_KEPT: usize = 20_000;

#[derive(Clone, Copy)]
pub struct Window {
    pub from: i64,
    pub to: i64,
}

pub struct Reading {
    pub window: Window,
    pub offset: i32,
    pub accounts: Vec<String>,
}

#[derive(Default)]
struct Raw {
    uid: String,
    title: String,
    location: String,
    description: String,
    url: String,
    start: Option<Stamp>,
    end: Option<Stamp>,
    duration: Option<i64>,
    rule: Option<String>,
    except: Vec<Stamp>,
    replaces: Option<Stamp>,
    cancelled: bool,
    free: bool,
    attendees: Vec<(Vec<String>, bool)>,
}

pub(crate) struct Kept {
    uid: String,
    title: String,
    location: Option<String>,
    link: Option<String>,
    start: Stamp,
    end: Option<Stamp>,
    duration: Option<i64>,
    rule: Option<String>,
    except: Vec<Stamp>,
    replaces: Option<Stamp>,
    cancelled: bool,
    declined: bool,
    free: bool,
}

pub struct Parsed {
    pub name: Option<String>,
    pub events: Vec<Event>,
    pub is_calendar: bool,
}

pub struct Reader {
    reading: Reading,
    pending: String,
    logical: String,
    current: Option<Raw>,
    nested: u32,
    events: Vec<Kept>,
    zones: zones::Collected,
    name: Option<String>,
    is_calendar: bool,
}

fn outside(start: &Stamp, end: Option<&Stamp>, duration: Option<i64>, window: Window) -> bool {
    let margin = 2 * DAY_MS;
    let last = end.map_or_else(|| start.wall + duration.unwrap_or(0).max(0), |end| end.wall);
    start.wall > window.to + margin || last.max(start.wall) < window.from - margin
}

fn candidates(value: &str, property: &Property) -> Vec<String> {
    let mut found = Vec::new();
    let value = value.trim();
    let value = match value.get(..7) {
        Some(prefix) if prefix.eq_ignore_ascii_case("mailto:") => &value[7..],
        _ => value,
    };
    let value = if value.starts_with('/') { value.trim_end_matches('/').rsplit('/').next().unwrap_or("") } else { value };
    found.extend([Some(value), property.param("EMAIL"), property.param("CN")].into_iter().flatten().map(str::to_owned));
    if let Some(name) = property.param("CN")
        && let Some((_, inside)) = name.split_once('<')
        && let Some((inside, _)) = inside.split_once('>')
    {
        found.push(inside.to_owned());
    }
    found.iter().map(|one| one.trim().to_lowercase()).filter(|one| !one.is_empty()).collect()
}

pub fn account_tokens(account: &str) -> Vec<String> {
    let lowered = account.trim().to_lowercase();
    let lowered = lowered.strip_prefix("mailto:").unwrap_or(&lowered);
    let mut found = Vec::new();
    if !lowered.is_empty() {
        found.push(lowered.to_owned());
    }
    let parts = lowered.split(|c: char| c.is_whitespace() || "<>\"'".contains(c));
    found.extend(parts.filter(|part| part.contains('@') && *part != lowered).map(str::to_owned));
    if let Some((_, inside)) = lowered.split_once('<')
        && let Some((inside, _)) = inside.split_once('>')
        && !found.iter().any(|known| known == inside)
    {
        found.push(inside.to_owned());
    }
    found
}

impl Reader {
    pub fn new(reading: Reading) -> Self {
        Reader {
            reading,
            pending: String::new(),
            logical: String::new(),
            current: None,
            nested: 0,
            events: Vec::new(),
            zones: zones::Collected::default(),
            name: None,
            is_calendar: false,
        }
    }

    pub fn push(&mut self, chunk: &str) {
        self.pending.push_str(chunk);
        let mut pending = std::mem::take(&mut self.pending);
        let Some(last) = pending.rfind('\n') else {
            if pending.len() > MAX_LOGICAL {
                pending.clear();
            }
            self.pending = pending;
            return;
        };
        for line in pending[..last].split('\n') {
            self.physical(line);
        }
        pending.drain(..=last);
        self.pending = pending;
    }

    fn physical(&mut self, line: &str) {
        let line = line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix(' ').or_else(|| line.strip_prefix('\t')) {
            if self.logical.len() + rest.len() <= MAX_LOGICAL {
                self.logical.push_str(rest);
            }
        } else if !line.trim().is_empty() {
            self.flush();
            self.logical.push_str(line.trim_start_matches('\u{feff}'));
        }
    }

    fn flush(&mut self) {
        if self.logical.is_empty() {
            return;
        }
        let logical = std::mem::take(&mut self.logical);
        if let Some(property) = Property::parse(&logical) {
            self.take(&property);
        }
    }

    fn take(&mut self, property: &Property) {
        let marker = property.value.trim().to_ascii_uppercase();
        match property.name.as_str() {
            "BEGIN" if marker == "VCALENDAR" => self.is_calendar = true,
            "BEGIN" if marker == "VEVENT" => {
                self.close();
                self.current = Some(Raw::default());
            }
            "BEGIN" if self.current.is_some() => self.nested += 1,
            "BEGIN" => self.zones.begin(&marker),
            "END" if marker == "VEVENT" || marker == "VCALENDAR" => self.close(),
            "END" if self.current.is_some() => self.nested = self.nested.saturating_sub(1),
            "END" => self.zones.end(&marker),
            _ if self.current.is_some() => self.field(property),
            "X-WR-CALNAME" => self.name = Some(text(&property.value)).filter(|name| !name.is_empty()),
            _ => self.zones.field(property),
        }
    }

    fn field(&mut self, property: &Property) {
        if self.nested > 0 {
            return;
        }
        let Some(raw) = self.current.as_mut() else { return };
        let value = property.value.as_str();
        match property.name.as_str() {
            "UID" => raw.uid = value.trim().to_owned(),
            "SUMMARY" => raw.title = text(value),
            "LOCATION" => raw.location = text(value),
            "DESCRIPTION" => raw.description = text(value),
            "URL" => raw.url = value.trim().to_owned(),
            "DTSTART" => raw.start = stamp(value, property),
            "DTEND" => raw.end = stamp(value, property),
            "DURATION" => raw.duration = duration(value),
            "RRULE" => raw.rule = Some(value.trim().to_owned()),
            "EXDATE" => raw.except.extend(value.split(',').filter_map(|one| stamp(one, property))),
            "RECURRENCE-ID" => raw.replaces = stamp(value, property),
            "STATUS" => raw.cancelled = value.trim().eq_ignore_ascii_case("CANCELLED"),
            "TRANSP" => raw.free |= value.trim().eq_ignore_ascii_case("TRANSPARENT"),
            "X-MICROSOFT-CDO-BUSYSTATUS" => raw.free |= value.trim().eq_ignore_ascii_case("FREE"),
            "ATTENDEE" => {
                let declined = property.param("PARTSTAT").is_some_and(|state| state.eq_ignore_ascii_case("DECLINED"));
                if raw.attendees.len() < 500 {
                    raw.attendees.push((candidates(value, property), declined));
                }
            }
            _ => {}
        }
    }

    fn close(&mut self) {
        self.nested = 0;
        let Some(raw) = self.current.take() else { return };
        let Some(start) = raw.start else { return };
        let single = raw.rule.is_none() && raw.replaces.is_none();
        if single && outside(&start, raw.end.as_ref(), raw.duration, self.reading.window) {
            return;
        }
        if self.events.len() >= MAX_KEPT {
            return;
        }
        let accounts = &self.reading.accounts;
        let declined = if accounts.is_empty() {
            raw.attendees.len() == 1 && raw.attendees[0].1
        } else {
            let mine: Vec<bool> = raw
                .attendees
                .iter()
                .filter(|(names, _)| names.iter().any(|name| accounts.contains(name)))
                .map(|(_, declined)| *declined)
                .collect();
            !mine.is_empty() && mine.iter().all(|declined| *declined)
        };
        let uid = if raw.uid.is_empty() { format!("no-uid:{}:{}:{}", start.wall, raw.title, raw.location) } else { raw.uid };
        self.events.push(Kept {
            link: meeting_link(&[&raw.url, &raw.location, &raw.description]),
            uid,
            title: raw.title,
            location: Some(raw.location).filter(|location| !location.is_empty()),
            start,
            end: raw.end,
            duration: raw.duration,
            rule: raw.rule,
            except: raw.except,
            replaces: raw.replaces,
            cancelled: raw.cancelled,
            declined,
            free: raw.free,
        });
    }

    pub fn finish(mut self) -> Parsed {
        let rest = std::mem::take(&mut self.pending);
        self.physical(&rest);
        self.flush();
        self.close();
        let zones: HashMap<String, Zone> = self.zones.finish();
        let events = events::unfold(self.events, &zones, &self.reading);
        Parsed { name: self.name, events, is_calendar: self.is_calendar }
    }
}

pub fn parse(content: &str, reading: Reading) -> Parsed {
    let mut reader = Reader::new(reading);
    reader.push(content);
    reader.finish()
}
