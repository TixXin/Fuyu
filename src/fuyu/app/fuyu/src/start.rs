use std::path::{Path, PathBuf};

use app_shell_settings::Level;
use app_system_all::OCR_HELPER;
use serde::{Deserialize, Serialize};
use url::Url;

const LINK: &str = "fuyu://";
const LONGEST_LINK: usize = 8 * 1024;
const MOST_FILES: usize = 200;

pub const PLUGINS: &str = "--plugins";
pub const FINISH_UPDATE: &str = "--finish-update";
pub const WATCHED: &str = "--watched";
pub const UNINSTALL_CLEANUP: &str = "--uninstall-cleanup";
pub const DELETE_DATA: &str = "--delete-data";
pub const REVIVED: &str = "--revived";
pub const RESTARTED: &str = "--restarted";
pub const AUTOSTART: &str = "--autostart";
pub const SAFE: &str = "--safe";
pub const SAFE_NOTHING: &str = "--safe=nothing";
pub const DEV_PLUGIN: &str = "--dev-plugin";
pub const DEV_FAILED: &str = "--dev-failed";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Why {
    #[default]
    Asked,
    Autostart,
    Restarted,
    Revived,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asks {
    #[serde(default)]
    pub links: Vec<String>,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub dev: Vec<String>,
    #[serde(default)]
    pub dev_failed: Vec<String>,
    #[serde(default)]
    pub quit: bool,
    #[serde(default, with = "safe", skip_serializing_if = "Option::is_none")]
    pub safe: Option<Level>,
}

mod safe {
    use super::*;

    pub fn serialize<S: serde::Serializer>(level: &Option<Level>, to: S) -> Result<S::Ok, S::Error> {
        level.map(safely).serialize(to)
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<Level>, D::Error> {
        match Option::<String>::deserialize(from)?.as_deref() {
            Some(SAFE) => Ok(Some(Level::Official)),
            Some(SAFE_NOTHING) => Ok(Some(Level::Nothing)),
            None => Ok(None),
            Some(_) => Err(serde::de::Error::custom("unknown safe mode")),
        }
    }
}

impl Asks {
    pub fn add(&mut self, more: Asks) {
        self.safe = self.safe.max(more.safe);
        self.links.extend(more.links);
        self.files.extend(more.files);
        self.dev.extend(more.dev);
        self.dev_failed.extend(more.dev_failed);
        self.files.truncate(MOST_FILES);
        self.links.truncate(MOST_FILES);
    }

    pub fn words(&self) -> impl Iterator<Item = &String> {
        self.links.iter().chain(&self.files)
    }

    pub fn only_developing(&self) -> bool {
        !self.quit && self.links.is_empty() && self.files.is_empty() && !(self.dev.is_empty() && self.dev_failed.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    Plugins,
    Ocr,
    Uninstall { delete_data: bool },
    FinishUpdate { plan: PathBuf },
    Main { why: Why, safe: Option<Level>, asks: Asks, watched: bool },
}

pub fn safely(level: Level) -> &'static str {
    match level {
        Level::Official => SAFE,
        Level::Nothing => SAFE_NOTHING,
    }
}

fn is_link(word: &str) -> bool {
    word.get(..LINK.len()).is_some_and(|head| head.eq_ignore_ascii_case(LINK))
}

fn sound(link: &str) -> bool {
    link.len() <= LONGEST_LINK && !link.chars().any(|letter| letter.is_whitespace() || letter.is_control())
}

pub fn read(words: impl IntoIterator<Item = String>, from: &Path) -> Start {
    let (mut why, mut safe, mut asks, mut watched) = (Why::Asked, None, Asks::default(), false);
    let mut words = words.into_iter().enumerate();
    while let Some((at, word)) = words.next() {
        match word.as_str() {
            PLUGINS if at == 0 => return Start::Plugins,
            OCR_HELPER if at == 0 => return Start::Ocr,
            UNINSTALL_CLEANUP if at == 0 => {
                let delete_data = words.any(|(_, next)| next == DELETE_DATA);
                return Start::Uninstall { delete_data };
            }
            FINISH_UPDATE if at == 0 => {
                let plan = words.next().map(|(_, value)| from.join(value)).unwrap_or_default();
                return Start::FinishUpdate { plan };
            }
            DEV_PLUGIN | DEV_FAILED => {
                let named = words.next().map(|(_, value)| from.join(value).to_string_lossy().into_owned());
                let into = if word == DEV_PLUGIN { &mut asks.dev } else { &mut asks.dev_failed };
                if cfg!(debug_assertions) && into.len() < MOST_FILES {
                    into.extend(named);
                }
            }
            WATCHED => watched = true,
            REVIVED => why = Why::Revived,
            RESTARTED => why = Why::Restarted,
            AUTOSTART => why = Why::Autostart,
            SAFE => safe = safe.max(Some(Level::Official)),
            SAFE_NOTHING => safe = Some(Level::Nothing),
            _ if is_link(&word) => asks.links.extend(sound(&word).then_some(word)),
            _ if word.starts_with('-') || word.is_empty() || asks.files.len() >= MOST_FILES => {}
            _ => asks.files.push(from.join(&word).to_string_lossy().into_owned()),
        }
    }
    Start::Main { why, safe, asks, watched }
}

fn file_of(url: &str) -> Option<String> {
    let here = Url::parse(url).ok().filter(|url| url.host().is_none())?;
    let path = here.to_file_path().ok()?;
    Some(path.to_string_lossy().into_owned())
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn opened(urls: impl IntoIterator<Item = String>) -> Asks {
    let mut asks = Asks::default();
    for url in urls {
        if is_link(&url) {
            asks.links.extend(sound(&url).then_some(url));
        } else if asks.files.len() < MOST_FILES {
            asks.files.extend(file_of(&url));
        }
    }
    asks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn main(words: &[&str]) -> (Why, Option<Level>, Asks) {
        match read(words.iter().map(|word| (*word).to_owned()), Path::new("here")) {
            Start::Main { why, safe, asks, .. } => (why, safe, asks),
            Start::Plugins | Start::Ocr | Start::Uninstall { .. } | Start::FinishUpdate { .. } => panic!("not the main program"),
        }
    }

    #[test]
    fn nothing_means_the_user_opened_it() {
        assert_eq!(main(&[]), (Why::Asked, None, Asks::default()));
        assert_eq!(main(&[AUTOSTART]).0, Why::Autostart);
        assert_eq!(main(&[REVIVED, SAFE]), (Why::Revived, Some(Level::Official), Asks::default()));
    }

    #[test]
    fn the_stricter_safe_mode_wins_and_each_is_read_back() {
        for level in [Level::Official, Level::Nothing] {
            assert_eq!(main(&[RESTARTED, safely(level)]).1, Some(level));
        }
        assert_eq!(main(&[SAFE_NOTHING, SAFE]).1, Some(Level::Nothing));
        assert_eq!(main(&[SAFE, SAFE_NOTHING]).1, Some(Level::Nothing));
        assert_eq!(main(&["--safe=else"]), (Why::Asked, None, Asks::default()));
    }

    #[test]
    fn what_was_asked_can_be_handed_to_the_next_start() {
        let mut asks = main(&["fuyu://one", "/somewhere/notes.txt"]).2;
        asks.add(main(&["fuyu://two"]).2);
        let words: Vec<&str> = asks.words().map(String::as_str).collect();
        assert_eq!(main(&words).2, asks);
        asks.add(main(&vec!["a"; 300]).2);
        assert_eq!(asks.files.len(), MOST_FILES);
    }

    #[test]
    fn what_a_developer_hands_over_is_not_taken_for_a_file() {
        let asks = main(&[DEV_PLUGIN, "built", DEV_FAILED, "note.txt", DEV_PLUGIN]).2;
        assert!(asks.files.is_empty() && asks.only_developing());
        assert_eq!(asks.dev, [Path::new("here").join("built").to_string_lossy()]);
        assert_eq!(asks.dev_failed, [Path::new("here").join("note.txt").to_string_lossy()]);
        assert!(!main(&["notes.txt", DEV_PLUGIN, "built"]).2.only_developing());
    }

    #[test]
    fn the_plugin_process_is_only_the_first_word() {
        assert_eq!(read([PLUGINS.to_owned()], Path::new("")), Start::Plugins);
        assert_eq!(main(&[SAFE, PLUGINS]).0, Why::Asked);
    }

    #[test]
    fn only_the_first_word_can_start_the_text_recognition_helper() {
        assert_eq!(read([OCR_HELPER.to_owned()], Path::new("")), Start::Ocr);
        assert_eq!(main(&[SAFE, OCR_HELPER]).0, Why::Asked);
    }

    #[test]
    fn uninstall_cleanup_is_only_the_first_word_and_reads_delete_data() {
        let parse = |words: &[&str]| read(words.iter().map(|word| (*word).to_owned()), Path::new("here"));
        assert_eq!(parse(&[UNINSTALL_CLEANUP]), Start::Uninstall { delete_data: false });
        assert_eq!(parse(&[UNINSTALL_CLEANUP, DELETE_DATA]), Start::Uninstall { delete_data: true });
        assert_eq!(parse(&[UNINSTALL_CLEANUP, "--other", DELETE_DATA]), Start::Uninstall { delete_data: true });
        assert_eq!(main(&[DELETE_DATA]).0, Why::Asked);
        assert_eq!(main(&[SAFE, UNINSTALL_CLEANUP]).0, Why::Asked);
        assert_eq!(main(&["notes.txt", UNINSTALL_CLEANUP]).0, Why::Asked);
        assert_eq!(main(&["--uninstall-cleanup=1"]).0, Why::Asked);
    }

    #[test]
    fn links_and_files_are_told_apart_and_odd_ones_dropped() {
        let asks = main(&["Fuyu://action/install/a/b", "fuyu://a b", "fuyu://a\nb", "notes.txt", "--what", ""]).2;
        assert_eq!(asks.links, ["Fuyu://action/install/a/b"]);
        assert_eq!(asks.files, [Path::new("here").join("notes.txt").to_string_lossy()]);
        let long = format!("{LINK}{}", "a".repeat(LONGEST_LINK));
        assert!(main(&[&long]).2.links.is_empty());
        let many = vec!["a"; 300];
        assert_eq!(main(&many).2.files.len(), MOST_FILES);
    }

    fn handed(urls: &[&str]) -> Asks {
        opened(urls.iter().map(|url| (*url).to_owned()))
    }

    #[test]
    fn what_the_system_hands_over_is_a_link_or_the_path_of_a_file() {
        let (url, path) = if cfg!(windows) {
            ("file:///C:/a%20b%20%E8%8C%B6.fuyu", r"C:\a b 茶.fuyu")
        } else {
            ("file:///Users/me/a%20b%20%E8%8C%B6.fuyu", "/Users/me/a b 茶.fuyu")
        };
        let asks = handed(&["Fuyu://action/install/a/b", url]);
        assert_eq!((asks.links, asks.files), (vec!["Fuyu://action/install/a/b".to_owned()], vec![path.to_owned()]));
        assert!(crate::offer::is_package(path));
        let long = format!("{LINK}{}", "a".repeat(LONGEST_LINK));
        let odd = ["fuyu://a b", "fuyu://a\nb", &long, "https://example.com/a.fuyu", "focusd://x", "a.fuyu", "file://elsewhere/a.fuyu", ""];
        assert_eq!(handed(&odd), Asks::default());
        assert_eq!(handed(&vec![url; 300]).files.len(), MOST_FILES);
    }

    #[test]
    fn a_file_named_like_a_switch_stays_a_file() {
        let root = if cfg!(windows) { "file:///C:/" } else { "file:///" };
        for name in [DEV_PLUGIN, PLUGINS, SAFE, SAFE_NOTHING] {
            let asks = handed(&[&format!("{root}{name}")]);
            assert!(asks.files.len() == 1 && asks.links.is_empty() && asks.dev.is_empty() && asks.dev_failed.is_empty(), "{name}");
        }
    }
}
