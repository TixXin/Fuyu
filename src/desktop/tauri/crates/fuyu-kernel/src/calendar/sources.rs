use fuyu_base::user_error::UserError;
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde::{Deserialize, Serialize};

pub const FILE_NAME: &str = "calendar-sources.json";
pub const MAX_SOURCES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind {
    Ics,
    Caldav,
    MicrosoftGraph,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubCalendar {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarSource {
    pub id: String,
    pub kind: SourceKind,
    pub name: String,
    #[serde(default)]
    pub url: String,
    pub host: String,
    #[serde(default)]
    pub username: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calendars: Vec<SubCalendar>,
}

pub fn read(app_dir: &Path) -> Result<Vec<CalendarSource>, UserError> {
    let unreadable = || UserError::new("calendar.sourcesUnreadable", "Could not read the saved calendars; they are kept as they are.");
    let text = match fs::read_to_string(app_dir.join(FILE_NAME)) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(unreadable().detail(error)),
    };
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(text).map_err(|error| unreadable().detail(error))
}

fn write(app_dir: &Path, sources: &[CalendarSource]) -> Result<(), UserError> {
    let save = |error: std::io::Error| UserError::new("calendar.save", "Could not save the calendar settings.").detail(error);
    fs::create_dir_all(app_dir).map_err(save)?;
    let text = serde_json::to_string_pretty(sources).map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?;
    fuyu_base::fs_write::replace_file_durably(&app_dir.join(FILE_NAME), text.as_bytes()).map_err(save)
}

fn lock() -> MutexGuard<'static, ()> {
    static CHANGING: Mutex<()> = Mutex::new(());
    CHANGING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn change<T>(app_dir: &Path, edit: impl FnOnce(&mut Vec<CalendarSource>) -> Result<T, UserError>) -> Result<T, UserError> {
    let _changing = lock();
    let mut saved = read(app_dir)?;
    let done = edit(&mut saved)?;
    write(app_dir, &saved)?;
    Ok(done)
}

pub fn has_room(saved: &[CalendarSource]) -> Result<(), UserError> {
    if saved.len() < MAX_SOURCES {
        return Ok(());
    }
    Err(UserError::new("calendar.tooMany", format!("At most {MAX_SOURCES} calendars.")).arg("max", MAX_SOURCES))
}

pub fn add(app_dir: &Path, source: &CalendarSource, secret: &str) -> Result<(), UserError> {
    save_secret(&source.id, secret)?;
    let added = change(app_dir, |saved| {
        has_room(saved)?;
        saved.push(source.clone());
        Ok(())
    });
    added.inspect_err(|_| {
        let _ = delete_secret(&source.id);
    })
}

pub fn remove(app_dir: &Path, id: &str) -> Result<(), UserError> {
    change(app_dir, |saved| {
        saved.retain(|source| source.id != id);
        Ok(())
    })
}

type Remembered = BTreeMap<String, Result<Option<String>, UserError>>;

static REMEMBERED: Mutex<Remembered> = Mutex::new(BTreeMap::new());

fn remembered(known: &mut Remembered, id: &str, retry: bool, read: impl FnOnce() -> Result<Option<String>, UserError>) -> Result<Option<String>, UserError> {
    if let Some(answer) = known.get(id).filter(|answer| !retry || matches!(answer, Ok(Some(_)))) {
        return answer.clone();
    }
    let answer = read();
    known.insert(id.to_string(), answer.clone());
    answer
}

pub fn read_secret(id: &str, retry: bool) -> Result<Option<String>, UserError> {
    let mut known = REMEMBERED.lock().unwrap_or_else(PoisonError::into_inner);
    remembered(&mut known, id, retry, || super::host::read_secret(id))
}

pub fn save_secret(id: &str, secret: &str) -> Result<(), UserError> {
    super::host::save_secret(id, secret)?;
    REMEMBERED.lock().unwrap_or_else(PoisonError::into_inner).insert(id.to_string(), Ok(Some(secret.to_string())));
    Ok(())
}

pub fn delete_secret(id: &str) -> Result<(), UserError> {
    REMEMBERED.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
    super::host::delete_secret(id)
}

pub fn ics_url(link: &str) -> Result<reqwest::Url, UserError> {
    let link = link.trim();
    let link = match link.strip_prefix("webcal://") {
        Some(rest) => format!("https://{rest}"),
        None => link.to_string(),
    };
    let url = reqwest::Url::parse(&link).map_err(|_| UserError::new("calendar.link", "The subscription link is not valid."))?;
    if url.scheme() != "https" || url.host_str().is_none() {
        return Err(UserError::new("calendar.linkScheme", "The subscription link must start with https:// or webcal://."));
    }
    Ok(url)
}

pub fn host_of(url: &str) -> String {
    reqwest::Url::parse(url.trim()).ok().and_then(|url| url.host_str().map(str::to_string)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ics_links_must_be_https_and_webcal_becomes_https() {
        assert_eq!(ics_url(" webcal://p01-caldav.icloud.com/published/2/abc ").unwrap().as_str(), "https://p01-caldav.icloud.com/published/2/abc");
        assert!(ics_url("https://calendar.google.com/calendar/ical/x/private-y/basic.ics").is_ok());
        assert_eq!(ics_url("http://example.com/a.ics").unwrap_err().code(), "calendar.linkScheme");
        assert_eq!(ics_url("not a link").unwrap_err().code(), "calendar.link");
        assert_eq!(host_of("https://caldav.feishu.cn/abc"), "caldav.feishu.cn");
        assert_eq!(host_of("nonsense"), "");
    }

    #[test]
    fn the_keychain_is_asked_once_and_a_failure_waits_for_a_manual_refresh() {
        let mut known = Remembered::new();
        let mut asked = 0;
        let mut ask = |answer: Result<Option<String>, UserError>| {
            asked += 1;
            answer
        };
        assert_eq!(remembered(&mut known, "c1", false, || ask(Ok(Some("https://a".into())))).unwrap().as_deref(), Some("https://a"));
        assert_eq!(remembered(&mut known, "c1", false, || ask(Ok(None))).unwrap().as_deref(), Some("https://a"));
        assert_eq!(remembered(&mut known, "c1", true, || ask(Ok(None))).unwrap().as_deref(), Some("https://a"));
        let denied = || Err(UserError::new("credential.read", "denied"));
        assert_eq!(remembered(&mut known, "c2", false, || ask(denied())).unwrap_err().code(), "credential.read");
        assert_eq!(remembered(&mut known, "c2", false, || ask(Ok(Some("late".into())))).unwrap_err().code(), "credential.read");
        assert_eq!(remembered(&mut known, "c2", true, || ask(Ok(Some("https://b".into())))).unwrap().as_deref(), Some("https://b"));
        assert_eq!(remembered(&mut known, "c3", false, || ask(Ok(None))).unwrap(), None);
        assert_eq!(remembered(&mut known, "c3", false, || ask(Ok(Some("x".into())))).unwrap(), None);
        assert_eq!(asked, 4);
    }

    #[test]
    fn sources_are_saved_without_secrets() {
        let dir = std::env::temp_dir().join(format!("fuyu-calendar-{}", std::process::id()));
        assert!(read(&dir).unwrap().is_empty());
        let source = CalendarSource {
            id: "c1".into(),
            kind: SourceKind::Caldav,
            name: "飞书".into(),
            url: "https://caldav.feishu.cn".into(),
            host: "caldav.feishu.cn".into(),
            username: "u_abc".into(),
            calendars: Vec::new(),
        };
        write(&dir, std::slice::from_ref(&source)).unwrap();
        assert_eq!(read(&dir).unwrap(), std::slice::from_ref(&source));
        let saved = fs::read_to_string(dir.join(FILE_NAME)).unwrap();
        assert!(saved.contains("\"kind\": \"caldav\"") && !saved.contains("password"));
        fs::write(dir.join(FILE_NAME), format!("\u{feff}{saved}")).unwrap();
        assert_eq!(read(&dir).unwrap(), [source]);
        fs::write(dir.join(FILE_NAME), "[{\"id\": ").unwrap();
        assert_eq!(read(&dir).unwrap_err().code(), "calendar.sourcesUnreadable");
        assert_eq!(add(&dir, &named("c2"), "https://b").unwrap_err().code(), "calendar.sourcesUnreadable");
        assert_eq!(fs::read_to_string(dir.join(FILE_NAME)).unwrap(), "[{\"id\": ", "a list that cannot be read is never replaced");
        fs::write(dir.join(FILE_NAME), "").unwrap();
        assert!(read(&dir).unwrap().is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    fn named(id: &str) -> CalendarSource {
        CalendarSource { id: id.into(), kind: SourceKind::Ics, name: id.into(), url: String::new(), host: "a".into(), username: String::new(), calendars: Vec::new() }
    }

    fn fresh(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("fuyu-calendar-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn calendars_added_at_the_same_time_are_all_kept_up_to_the_limit() {
        let dir = fresh("together");
        let together = std::sync::Barrier::new(MAX_SOURCES + 2);
        let refused = std::thread::scope(|scope| {
            let adding: Vec<_> = (0..MAX_SOURCES + 2)
                .map(|n| {
                    let (dir, together) = (&dir, &together);
                    scope.spawn(move || {
                        together.wait();
                        add(dir, &named(&format!("c{n}")), "https://a")
                    })
                })
                .collect();
            adding.into_iter().filter_map(|one| one.join().unwrap().err()).map(|error| error.code().to_owned()).collect::<Vec<_>>()
        });
        assert_eq!(refused, ["calendar.tooMany"; 2]);
        assert_eq!(read(&dir).unwrap().len(), MAX_SOURCES);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn removing_one_while_others_are_added_neither_brings_it_back_nor_loses_them() {
        for _ in 0..20 {
            let dir = fresh("remove");
            add(&dir, &named("gone"), "https://a").unwrap();
            let together = std::sync::Barrier::new(3);
            std::thread::scope(|scope| {
                for id in ["c1", "c2"] {
                    let (dir, together) = (&dir, &together);
                    scope.spawn(move || {
                        together.wait();
                        add(dir, &named(id), "https://b").unwrap();
                    });
                }
                together.wait();
                remove(&dir, "gone").unwrap();
            });
            let mut left: Vec<String> = read(&dir).unwrap().into_iter().map(|source| source.id).collect();
            left.sort();
            assert_eq!(left, ["c1", "c2"]);
            fs::remove_dir_all(&dir).unwrap();
        }
    }
}
