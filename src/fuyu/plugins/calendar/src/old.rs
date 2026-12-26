use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_data::fs::Read;
use fuyu_system_legacy::Wanted;
use serde_json::{Map, Value};

use crate::model::{CALDAV, GRAPH, ICS, MAX_SOURCES, Problem, Source, clipped};
use crate::{Act, Calendar, RANGES};

const PREFS: &str = "fuyu-calendar-prefs";
const SETTINGS: &str = "fuyu-settings";
const PLAIN: [&str; 10] = [
    "bannerEnabled",
    "holidayEveReminder",
    "hideDeclined",
    "ignoreFreeInCountdown",
    "mergeDuplicateEvents",
    "includeTimedTodos",
    "foldAllDay",
    "showWeekNumbers",
    "showInternationalFestivals",
    "customMeetingDomain",
];
const CHOICES: [(&str, &str); 5] = [
    ("countdownScope", "all meetingsOnly"),
    ("countdownFormat", "titleMinutes timeTitle compact"),
    ("holdMinutes", "0 5 15 -1"),
    ("bannerMinutes", "0 1 3 5"),
    ("weekStartsOn", "auto monday sunday"),
];

fuyu_plugin::service! {
    pub(crate) trait Files as FilesV1 = "fs/v1" {
        async fn read(Read) -> Value;
    }
}

fuyu_plugin::service! {
    pub(crate) trait Before as BeforeV1 = "legacy/v1" {
        async fn home(()) -> Value;
        async fn settings(Wanted) -> Value;
        async fn adopt_secrets(()) -> Value, within 120;
        async fn adopt_settings(Value) -> Value;
    }
}

#[derive(Default)]
pub struct Found {
    keys_owed: bool,
    sources: Vec<Source>,
    prefs: Value,
    background: Value,
}

fn unreadable() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "the old file cannot be understood")
}

fn decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut held) = (0_u32, 0_u32);
    for letter in text.bytes().take_while(|letter| *letter != b'=') {
        let six = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(six);
        held += 6;
        if held >= 8 {
            held -= 8;
            bytes.push((bits >> held) as u8);
        }
    }
    String::from_utf8(bytes).ok()
}

async fn read(fs: &dyn Files, home: &str, name: &str) -> Result<String, Failure> {
    let request = Read { path: format!("{home}/{name}"), ..Read::default() };
    match fs.read(Caller::default(), request).await {
        Ok(answer) => answer["content"]["bytes"].as_str().and_then(decoded).ok_or_else(unreadable),
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(String::new()),
        Err(failure) => Err(failure),
    }
}

fn parse(text: &str) -> Option<Vec<Source>> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Some(Vec::new());
    }
    let sources: Vec<Source> = serde_json::from_str(text).ok()?;
    let known = |source: &Source| !source.id.is_empty() && [ICS, CALDAV, GRAPH].contains(&source.kind.as_str());
    sources.iter().all(known).then_some(sources)
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_default()
}

fn among(allowed: &str, value: &Value) -> bool {
    let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
    allowed.split(' ').any(|one| one == text)
}

fn carried(prefs: &Value, settings: &Value) -> Value {
    let mut new = Map::new();
    let mut put = |key: &str, value: &Value| {
        if !value.is_null() {
            new.insert(key.to_owned(), value.clone());
        }
    };
    for key in PLAIN {
        put(key, &prefs[key]);
    }
    for (key, allowed) in CHOICES {
        put(key, if among(allowed, &prefs[key]) { &prefs[key] } else { &Value::Null });
    }
    let minutes = &settings["calendarRemindMinutes"];
    put("remindMinutes", if among("0 5 10 15 30 60", minutes) { minutes } else { &Value::Null });
    put("showTitle", &settings["calendarShowTitle"]);
    Value::Object(new)
}

async fn owed(legacy: &dyn Before) -> bool {
    let moved = legacy.adopt_secrets(Caller::default(), ()).await;
    moved.inspect_err(|failure| eprintln!("the old calendar keys were not moved: {}", failure.code)).is_err()
}

async fn fetch(legacy: Arc<dyn Before>, fs: Arc<dyn Files>, imported: bool) -> Result<Option<Found>, Failure> {
    if imported {
        return Ok(Some(Found { keys_owed: owed(&*legacy).await, ..Found::default() }));
    }
    let told = legacy.home(Caller::default(), ()).await.unwrap_or_default();
    let Some(home) = told["path"].as_str() else {
        return Ok(None);
    };
    let wanted = Wanted { keys: vec![PREFS.to_owned(), SETTINGS.to_owned()] };
    let settings = legacy.settings(Caller::default(), wanted).await?;
    if settings["complete"].as_bool() != Some(true) {
        return Ok(None);
    }
    let sources = parse(&read(&*fs, home, "calendar-sources.json").await?).ok_or_else(unreadable)?;
    let background = json(&read(&*fs, home, "calendar-background.json").await?);
    let keys_owed = !sources.is_empty() && owed(&*legacy).await;
    let prefs = json(settings["values"][PREFS].as_str().unwrap_or_default());
    let island = json(settings["values"][SETTINGS].as_str().unwrap_or_default());
    legacy.adopt_settings(Caller::default(), carried(&prefs, &island)).await?;
    Ok(Some(Found { keys_owed, sources, prefs, background }))
}

fn names(listed: &mut Vec<String>, old: &Value) {
    if listed.is_empty() {
        for name in old.as_array().into_iter().flatten().take(100) {
            if let Some(name) = name.as_str() {
                listed.push(clipped(name, 120));
            }
        }
    }
}

fn word(held: &mut String, old: &Value) {
    if held.is_empty() {
        old.as_str().unwrap_or_default().clone_into(held);
    }
}

impl Calendar {
    pub(crate) fn import(&mut self, cx: &mut Cx<Act>) {
        if !self.imported || self.keys_owed {
            cx.run(fetch(cx.service::<BeforeV1>(), cx.service::<FilesV1>(), self.imported), Act::OldRead);
        }
    }

    pub(crate) fn old_read(&mut self, found: Result<Option<Found>, Failure>, cx: &mut Cx<Act>) {
        match found {
            Ok(Some(old)) if !self.imported => {
                for source in old.sources {
                    if self.sources.len() < MAX_SOURCES && self.sources.iter().all(|held| held.id != source.id) {
                        self.sources.push(source);
                    }
                }
                let range = &old.prefs["agendaRange"];
                if range.as_str().is_some_and(|range| RANGES.contains(&range)) {
                    word(&mut self.range, range);
                }
                names(&mut self.hidden, &old.prefs["hiddenCalendars"]);
                names(&mut self.quiet, &old.prefs["noCountdownCalendars"]);
                word(&mut self.eve_reminded, &old.background["eveReminded"]);
                self.keys_owed = old.keys_owed;
                self.imported = true;
                self.round(false, cx);
            }
            Ok(Some(old)) if self.keys_owed && !old.keys_owed => {
                self.keys_owed = false;
                self.round(false, cx);
            }
            Ok(_) => {}
            Err(failure) => {
                eprintln!("the old calendars could not be read: {}", failure.code);
                self.ui.notice = Some(Problem::new("calendar.oldUnread"));
            }
        }
    }
}
