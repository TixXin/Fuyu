mod amll;
mod applemusic;
mod found;
mod krc;
mod kugou;
mod kugou_cache;
mod local;
mod lrclib;
mod matching;
mod netease;
pub mod commands;
mod platform;
mod qq;
mod qrc;
mod ttml;

use std::{
    fs,
    future::Future,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

pub use found::FoundLyrics;
use found::has_word_times;
use matching::{cache_key, named_in_simplified, stable_hash, title_fallback_eligible, traditional_chars};
use fuyu_base::user_error::UserError;

fn to_simplified(text: &str) -> Option<String> {
    platform::to_simplified(text)
}

const CACHE_DIR_NAME: &str = "lyrics-cache";
const MISSING_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const CACHE_MATCHER_VERSION: u8 = 5;
const MAX_CACHED: usize = 2000;
const CHINESE_KEY: &str = "\u{1f}cn";
const APPLE_KEY: &str = "\u{1f}am";
const APPLE_SOURCE: &str = "apple-music";

#[cfg(debug_assertions)]
#[derive(Clone)]
struct DevLyrics {
    title: String,
    lrc: String,
    translation: Option<String>,
}

#[cfg(debug_assertions)]
static DEV_LYRICS: std::sync::Mutex<Option<DevLyrics>> = std::sync::Mutex::new(None);

#[cfg(debug_assertions)]
pub fn set_dev_override(value: Option<(String, String, Option<String>)>) {
    *DEV_LYRICS.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
        value.map(|(title, lrc, translation)| DevLyrics { title, lrc, translation });
}

#[cfg(debug_assertions)]
fn dev_override(title: &str) -> Option<Lyrics> {
    let guard = DEV_LYRICS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let entry = guard.as_ref()?;
    let matches = entry.title.is_empty() || entry.title.eq_ignore_ascii_case(title.trim());
    matches.then(|| Lyrics {
        source: "lab",
        lrc: entry.lrc.clone(),
        translation: entry.translation.clone(),
    })
}

#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename = "LyricsLookupQuery"))]
pub struct LyricsQuery {
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub duration_ms: i64,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub online: bool,
    #[serde(default)]
    pub chinese: bool,
    #[serde(default)]
    pub track_id: Option<String>,
    #[serde(default)]
    pub source_app: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(skip))]
    pub apple_music: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Lyrics {
    pub source: &'static str,
    pub lrc: String,
    pub translation: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CacheEntry {
    key: String,
    lrc: Option<String>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    translation: Option<String>,
    #[serde(default)]
    word_times: bool,
    #[serde(default)]
    words_first: bool,
    #[serde(default)]
    matcher_version: u8,
    fetched_at: u64,
}

type Answer = (&'static str, FoundLyrics);

fn source_name(name: &str) -> &'static str {
    match name {
        "kugou" => "kugou",
        "netease" => "netease",
        "qq" => "qq",
        APPLE_SOURCE => APPLE_SOURCE,
        _ => "lrclib",
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

fn cache_path(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("{:016x}.json", stable_hash(key)))
}

fn read_cache(dir: &Path, key: &str, now: u64) -> Option<Option<Answer>> {
    let entry: CacheEntry = serde_json::from_str(&fs::read_to_string(cache_path(dir, key)).ok()?).ok()?;
    if entry.key != key {
        return None;
    }
    match entry.lrc {
        Some(_) if entry.source.as_deref() == Some("kugou") && !entry.word_times => None,
        Some(_) if entry.matcher_version < CACHE_MATCHER_VERSION => None,
        Some(_) if entry.source.as_deref() == Some(APPLE_SOURCE) && !key.contains(APPLE_KEY) => None,
        Some(lrc) if key.ends_with(CHINESE_KEY) && !entry.words_first && !has_word_times(&lrc) => None,
        Some(lrc) => {
            let source = source_name(entry.source.as_deref().unwrap_or_default());
            Some(Some((source, FoundLyrics { lrc, translation: entry.translation })))
        }
        None if entry.matcher_version >= CACHE_MATCHER_VERSION && now.saturating_sub(entry.fetched_at) < MISSING_TTL.as_secs() => Some(None),
        None => None,
    }
}

fn write_cache(dir: &Path, key: &str, answer: Option<&Answer>, now: u64) {
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let entry = CacheEntry {
        key: key.to_string(),
        lrc: answer.map(|(_, found)| found.lrc.clone()),
        source: answer.map(|(source, _)| (*source).to_string()),
        translation: answer.and_then(|(_, found)| found.translation.clone()),
        word_times: true,
        words_first: true,
        matcher_version: CACHE_MATCHER_VERSION,
        fetched_at: now,
    };
    if let Ok(text) = serde_json::to_string(&entry) {
        let _ = fs::write(cache_path(dir, key), text);
    }
    prune_cache(dir, MAX_CACHED);
}

fn prune_cache(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    if files.len() <= keep {
        return;
    }
    files.sort();
    for (_, path) in &files[..files.len() - keep] {
        let _ = fs::remove_file(path);
    }
}

pub fn for_display(source: &'static str, found: FoundLyrics, title: &str, artist: &str) -> Lyrics {
    let simplify = |text: String| {
        if named_in_simplified(title, artist) && traditional_chars(&text) > 2 {
            to_simplified(&text).unwrap_or(text)
        } else {
            text
        }
    };
    Lyrics { source, lrc: simplify(found.lrc), translation: found.translation.map(simplify) }
}

fn source_order(query: &LyricsQuery, apple: bool) -> Vec<&'static str> {
    let chinese_named = format!("{}{}", query.title, query.artist).chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
    let rest = match (query.chinese, netease::track_id(query.track_id.as_deref()).is_some(), chinese_named) {
        (false, _, _) => vec!["lrclib"],
        (true, true, _) => vec!["netease", "kugou", "qq", "lrclib"],
        (true, false, true) => vec!["kugou", "qq", "netease", "lrclib"],
        (true, false, false) => vec!["lrclib", "kugou", "qq", "netease"],
    };
    if apple {
        [vec![APPLE_SOURCE], rest].concat()
    } else {
        rest
    }
}

fn apple_wanted(query: &LyricsQuery) -> bool {
    query.online && query.apple_music && applemusic::is_apple_music(query.source_app.as_deref())
}

fn lyrics_cache_key(query: &LyricsQuery, apple: bool) -> String {
    let mut key = cache_key(&query.title, &query.artist, query.duration_ms);
    if apple {
        key.push_str(APPLE_KEY);
    }
    if query.chinese {
        key.push_str(CHINESE_KEY);
    }
    key
}

fn should_cache_outcome(found: bool, apple_failed: bool, had_errors: bool) -> bool {
    if found {
        !apple_failed
    } else {
        !apple_failed && !had_errors
    }
}

async fn fetch_from_source(source: &'static str, query: &LyricsQuery, apple_token: Option<&str>, allow_title_fallback: bool) -> Result<Option<FoundLyrics>, String> {
    let (title, artist) = (query.title.as_str(), query.artist.as_str());
    match source {
        APPLE_SOURCE => applemusic::fetch(title, artist, query.duration_ms, apple_token.unwrap_or_default()).await,
        "kugou" => kugou::fetch(title, artist, query.duration_ms, allow_title_fallback).await,
        "qq" => qq::fetch(title, artist, query.duration_ms, allow_title_fallback).await,
        "netease" => netease::fetch(title, artist, query.duration_ms, query.track_id.as_deref(), allow_title_fallback).await,
        _ => lrclib::fetch(title, artist, &query.album, query.duration_ms, allow_title_fallback)
            .await
            .map(|lrc| lrc.map(|lrc| FoundLyrics { lrc, translation: None })),
    }
}

#[derive(Default)]
struct Search {
    answered: bool,
    apple_failed: bool,
    errors: Vec<String>,
    line_timed: Option<Answer>,
}

async fn ask_sources<F, Fut>(search: &mut Search, sources: Vec<&'static str>, chinese: bool, mut fetch: F) -> Option<Answer>
where
    F: FnMut(&'static str) -> Fut,
    Fut: Future<Output = Result<Option<FoundLyrics>, String>>,
{
    for source in sources {
        match fetch(source).await {
            Ok(Some(found)) if !chinese || has_word_times(&found.lrc) => return Some((source, found)),
            Ok(Some(found)) => {
                let pure_music = found == netease::pure_music();
                search.line_timed.get_or_insert((source, found));
                if pure_music {
                    return search.line_timed.clone();
                }
            }
            Ok(None) => search.answered = true,
            Err(error) => {
                search.apple_failed |= source == APPLE_SOURCE;
                search.errors.push(error);
            }
        }
    }
    None
}

async fn fetch_online(query: &LyricsQuery, apple_token: Option<&str>) -> Result<(Option<Answer>, bool), String> {
    let mut search = Search::default();
    let sources = source_order(query, apple_token.is_some());
    if let Some(answer) = ask_sources(&mut search, sources, query.chinese, |source| fetch_from_source(source, query, apple_token, false)).await {
        return Ok((Some(answer), !search.apple_failed));
    }
    if search.line_timed.is_some() {
        return Ok((search.line_timed, !search.apple_failed));
    }
    if !query.artist.trim().is_empty() && title_fallback_eligible(&query.title) {
        let sources = source_order(query, false);
        if let Some(answer) = ask_sources(&mut search, sources, query.chinese, |source| fetch_from_source(source, query, None, true)).await {
            return Ok((Some(answer), !search.apple_failed));
        }
    }
    let Search { answered, apple_failed, errors, line_timed } = search;
    if line_timed.is_some() || answered {
        let keep = should_cache_outcome(line_timed.is_some(), apple_failed, !errors.is_empty());
        Ok((line_timed, keep))
    } else {
        Err(errors.join("; "))
    }
}

pub async fn find_lyrics<F>(query: LyricsQuery, home: Result<PathBuf, String>, read_apple_token: F) -> Result<Option<Lyrics>, String>
where
    F: FnOnce() -> Result<Option<String>, UserError> + Send + 'static,
{
    if query.title.trim().is_empty() {
        return Ok(None);
    }
    #[cfg(debug_assertions)]
    if let Some(lyrics) = dev_override(&query.title) {
        return Ok(Some(lyrics));
    }
    let folder = query.folder.trim().to_string();
    if !folder.is_empty() {
        let (title, artist) = (query.title.clone(), query.artist.clone());
        let found = tokio::task::spawn_blocking(move || local::find(Path::new(&folder), &title, &artist))
            .await
            .map_err(|error| format!("Failed to join the lyrics folder search: {error}"))?;
        if let Some(found) = found {
            return Ok(Some(for_display("local", found, &query.title, &query.artist)));
        }
    }
    if query.chinese {
        let (title, artist, duration_ms) = (query.title.clone(), query.artist.clone(), query.duration_ms);
        let cached = tokio::task::spawn_blocking(move || kugou_cache::find(&title, &artist, duration_ms)).await.ok().flatten();
        if let Some(found) = cached {
            return Ok(Some(for_display("kugou-local", found, &query.title, &query.artist)));
        }
    }
    if !query.online {
        return Ok(None);
    }
    let cache_dir = home?.join(CACHE_DIR_NAME);
    let apple_token = if apple_wanted(&query) {
        tokio::task::spawn_blocking(read_apple_token).await.ok().and_then(Result::ok).flatten()
    } else {
        None
    };
    let key = lyrics_cache_key(&query, apple_token.is_some());
    let answer = match read_cache(&cache_dir, &key, now_secs()) {
        Some(cached) => cached,
        None => {
            let (fetched, keep) = fetch_online(&query, apple_token.as_deref()).await?;
            if keep {
                write_cache(&cache_dir, &key, fetched.as_ref(), now_secs());
            }
            fetched
        }
    };
    Ok(answer.map(|(source, found)| for_display(source, found, &query.title, &query.artist)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(lrc: &str, translation: Option<&str>) -> FoundLyrics {
        FoundLyrics { lrc: lrc.into(), translation: translation.map(Into::into) }
    }

    #[test]
    fn the_cache_keeps_lyrics_with_their_source_and_recent_misses() {
        let dir = std::env::temp_dir().join(format!("fuyu-lyrics-cache-{}", std::process::id()));
        let now = 1_800_000_000;
        assert_eq!(read_cache(&dir, "a", now), None);
        write_cache(&dir, "a", Some(&("kugou", found("[00:01.00]x", Some("[00:01.00]译")))), now);
        write_cache(&dir, "b", None, now);
        assert_eq!(read_cache(&dir, "a", now + 999_999_999), Some(Some(("kugou", found("[00:01.00]x", Some("[00:01.00]译"))))));
        assert_eq!(read_cache(&dir, "b", now + 60), Some(None));
        assert_eq!(read_cache(&dir, "b", now + MISSING_TTL.as_secs()), None);
        fs::write(cache_path(&dir, "old"), r#"{"key":"old","lrc":"[00:01.00]y","fetchedAt":1}"#).unwrap();
        assert_eq!(read_cache(&dir, "old", now), None);
        fs::write(cache_path(&dir, "shared"), r#"{"key":"shared","lrc":"[00:01.00]y","wordTimes":true,"wordsFirst":true,"matcherVersion":4,"fetchedAt":1}"#).unwrap();
        assert_eq!(read_cache(&dir, "shared", now), None);
        fs::write(cache_path(&dir, "shared-miss"), format!(r#"{{"key":"shared-miss","lrc":null,"wordTimes":true,"wordsFirst":true,"matcherVersion":4,"fetchedAt":{now}}}"#)).unwrap();
        assert_eq!(read_cache(&dir, "shared-miss", now + 10), None);
        fs::write(cache_path(&dir, "plain"), format!(r#"{{"key":"plain","lrc":"[00:01.00]y","matcherVersion":{CACHE_MATCHER_VERSION},"fetchedAt":1}}"#)).unwrap();
        assert_eq!(read_cache(&dir, "plain", now), Some(Some(("lrclib", found("[00:01.00]y", None)))));
        fs::write(cache_path(&dir, "k"), r#"{"key":"k","lrc":"[00:01.00]z","source":"kugou","fetchedAt":1}"#).unwrap();
        assert_eq!(read_cache(&dir, "k", now), None);
        let line = |key: &str| format!(r#"{{"key":"{key}","lrc":"[00:01.00]n","source":"netease","wordTimes":true,"matcherVersion":{CACHE_MATCHER_VERSION},"fetchedAt":1}}"#);
        fs::write(cache_path(&dir, "n\u{1f}cn"), line("n\u{1f}cn")).unwrap();
        assert_eq!(read_cache(&dir, "n\u{1f}cn", now), None);
        fs::write(cache_path(&dir, "n"), line("n")).unwrap();
        assert_eq!(read_cache(&dir, "n", now), Some(Some(("netease", found("[00:01.00]n", None)))));
        let timed = format!(r#"{{"key":"t","lrc":"[00:01.00]<00:01.00>t<00:02.00>","source":"netease","wordTimes":true,"matcherVersion":{CACHE_MATCHER_VERSION},"fetchedAt":1}}"#);
        fs::write(cache_path(&dir, "t"), timed).unwrap();
        assert_eq!(read_cache(&dir, "t", now).unwrap().unwrap().0, "netease");
        write_cache(&dir, "q", Some(&("qq", found("[00:01.00]q", None))), now);
        assert_eq!(read_cache(&dir, "q", now), Some(Some(("qq", found("[00:01.00]q", None)))));
        fs::write(cache_path(&dir, "stale-miss"), format!(r#"{{"key":"stale-miss","lrc":null,"wordTimes":true,"wordsFirst":true,"fetchedAt":{now}}}"#)).unwrap();
        assert_eq!(read_cache(&dir, "stale-miss", now + 10), None);
        assert!(should_cache_outcome(true, false, true));
        assert!(!should_cache_outcome(false, false, true));
        assert!(should_cache_outcome(false, false, false));
        assert!(!should_cache_outcome(false, true, false));
        fs::remove_dir_all(&dir).unwrap();
    }

    fn query(title: &str, chinese: bool, track_id: Option<&str>) -> LyricsQuery {
        LyricsQuery {
            title: title.into(),
            artist: String::new(),
            album: String::new(),
            duration_ms: 0,
            folder: String::new(),
            online: true,
            chinese,
            track_id: track_id.map(Into::into),
            source_app: None,
            apple_music: false,
        }
    }

    #[test]
    fn chinese_songs_ask_the_chinese_sources_first() {
        assert_eq!(source_order(&query("余香", false, None), false), ["lrclib"]);
        assert_eq!(source_order(&query("余香", true, None), false), ["kugou", "qq", "netease", "lrclib"]);
        assert_eq!(source_order(&query("Yesterday", true, None), false), ["lrclib", "kugou", "qq", "netease"]);
        assert_eq!(source_order(&query("Yesterday", true, Some("NCM-1")), false), ["netease", "kugou", "qq", "lrclib"]);
        assert_eq!(source_order(&query("余香", true, None), true), [APPLE_SOURCE, "kugou", "qq", "netease", "lrclib"]);
        assert_eq!(source_order(&query("Yesterday", false, None), true), [APPLE_SOURCE, "lrclib"]);
    }

    #[test]
    fn apple_music_is_asked_only_when_switched_on_for_its_own_player_and_cached_apart() {
        let apple = |on: bool, app: Option<&str>| LyricsQuery { apple_music: on, source_app: app.map(Into::into), ..query("晴天", true, None) };
        assert!(apple_wanted(&apple(true, Some("com.apple.Music"))));
        assert!(!apple_wanted(&apple(false, Some("com.apple.Music"))));
        assert!(!apple_wanted(&apple(true, Some("cloudmusic.exe"))));
        assert!(!apple_wanted(&LyricsQuery { online: false, ..apple(true, Some("com.apple.Music")) }));
        let (plain, with_apple) = (lyrics_cache_key(&query("晴天", true, None), false), lyrics_cache_key(&query("晴天", true, None), true));
        assert_ne!(plain, with_apple);
        assert!(with_apple.ends_with(CHINESE_KEY) && with_apple.contains(APPLE_KEY));
        let dir = std::env::temp_dir().join(format!("fuyu-lyrics-apple-{}", std::process::id()));
        let now = 1_800_000_000;
        let timed = found("[00:01.00]<00:01.00>晴天<00:02.00>", Some("[00:01.00]Sunny"));
        write_cache(&dir, &with_apple, Some(&(APPLE_SOURCE, timed.clone())), now);
        assert_eq!(read_cache(&dir, &with_apple, now), Some(Some((APPLE_SOURCE, timed.clone()))));
        write_cache(&dir, &plain, Some(&(APPLE_SOURCE, timed)), now);
        assert_eq!(read_cache(&dir, &plain, now), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_pure_music_mark_ends_the_search() {
        let ask = |sources: Vec<&'static str>| {
            let asked = std::cell::RefCell::new(Vec::new());
            let mut search = Search::default();
            let settled = tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(ask_sources(&mut search, sources, true, |source| {
                asked.borrow_mut().push(source);
                let answer = match source {
                    "netease" => netease::pure_music(),
                    "kugou" => found("[00:01.00]逐行的演唱版", None),
                    _ => found("[00:01.00]<00:01.00>唱<00:02.00>", None),
                };
                async move { Ok(Some(answer)) }
            }));
            (settled.or(search.line_timed), asked.into_inner())
        };
        assert_eq!(ask(vec!["netease", "kugou", "lrclib"]), (Some(("netease", netease::pure_music())), vec!["netease"]));
        assert_eq!(ask(vec!["kugou", "netease", "lrclib"]), (Some(("kugou", found("[00:01.00]逐行的演唱版", None))), vec!["kugou", "netease"]));
    }

    #[test]
    fn pruning_keeps_the_newest_files() {
        let dir = std::env::temp_dir().join(format!("fuyu-lyrics-prune-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for name in ["1", "2", "3"] {
            fs::write(dir.join(name), name).unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        prune_cache(&dir, 2);
        let mut left: Vec<String> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into()).collect();
        left.sort();
        assert_eq!(left, ["2", "3"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(debug_assertions)]
    #[test]
    fn dev_lyrics_override_answers_for_the_simulated_track_and_clears() {
        set_dev_override(Some(("安和桥".into(), "[00:01.00]让我再看你一遍".into(), Some("[00:01.00]Let me see you once more".into()))));
        let hit = dev_override("安和桥").expect("matching track");
        assert_eq!(hit.source, "lab");
        assert_eq!(hit.lrc, "[00:01.00]让我再看你一遍");
        assert_eq!(hit.translation.as_deref(), Some("[00:01.00]Let me see you once more"));
        assert_eq!(dev_override("晴天"), None);
        set_dev_override(None);
        assert_eq!(dev_override("安和桥"), None);
    }
}
