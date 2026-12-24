use std::path::Path;

use serde::{Deserialize, Serialize};

const LINK: &str = "fuyu://";
const LONGEST_LINK: usize = 8 * 1024;
const MOST_FILES: usize = 200;

pub const PLUGINS: &str = "--plugins";
pub const REVIVED: &str = "--revived";
pub const RESTARTED: &str = "--restarted";
pub const AUTOSTART: &str = "--autostart";
pub const SAFE: &str = "--safe";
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
}

impl Asks {
    pub fn only_developing(&self) -> bool {
        self.links.is_empty() && self.files.is_empty() && !(self.dev.is_empty() && self.dev_failed.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    Plugins,
    Main { why: Why, safe: bool, asks: Asks },
}

fn is_link(word: &str) -> bool {
    word.get(..LINK.len()).is_some_and(|head| head.eq_ignore_ascii_case(LINK))
}

fn sound(link: &str) -> bool {
    link.len() <= LONGEST_LINK && !link.chars().any(|letter| letter.is_whitespace() || letter.is_control())
}

pub fn read(words: impl IntoIterator<Item = String>, from: &Path) -> Start {
    let (mut why, mut safe, mut asks) = (Why::Asked, false, Asks::default());
    let mut words = words.into_iter().enumerate();
    while let Some((at, word)) = words.next() {
        match word.as_str() {
            PLUGINS if at == 0 => return Start::Plugins,
            DEV_PLUGIN | DEV_FAILED => {
                let named = words.next().map(|(_, value)| from.join(value).to_string_lossy().into_owned());
                let into = if word == DEV_PLUGIN { &mut asks.dev } else { &mut asks.dev_failed };
                if cfg!(debug_assertions) && into.len() < MOST_FILES {
                    into.extend(named);
                }
            }
            REVIVED => why = Why::Revived,
            RESTARTED => why = Why::Restarted,
            AUTOSTART => why = Why::Autostart,
            SAFE => safe = true,
            _ if is_link(&word) => asks.links.extend(sound(&word).then_some(word)),
            _ if word.starts_with('-') || word.is_empty() || asks.files.len() >= MOST_FILES => {}
            _ => asks.files.push(from.join(&word).to_string_lossy().into_owned()),
        }
    }
    Start::Main { why, safe, asks }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn main(words: &[&str]) -> (Why, bool, Asks) {
        match read(words.iter().map(|word| (*word).to_owned()), Path::new("here")) {
            Start::Main { why, safe, asks } => (why, safe, asks),
            Start::Plugins => panic!("not the main program"),
        }
    }

    #[test]
    fn nothing_means_the_user_opened_it() {
        assert_eq!(main(&[]), (Why::Asked, false, Asks::default()));
        assert_eq!(main(&[AUTOSTART]).0, Why::Autostart);
        assert_eq!(main(&[REVIVED, SAFE]), (Why::Revived, true, Asks::default()));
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
    fn links_and_files_are_told_apart_and_odd_ones_dropped() {
        let asks = main(&["Fuyu://action/install/a/b", "fuyu://a b", "fuyu://a\nb", "notes.txt", "--what", ""]).2;
        assert_eq!(asks.links, ["Fuyu://action/install/a/b"]);
        assert_eq!(asks.files, [Path::new("here").join("notes.txt").to_string_lossy()]);
        let long = format!("{LINK}{}", "a".repeat(LONGEST_LINK));
        assert!(main(&[&long]).2.links.is_empty());
        let many = vec!["a"; 300];
        assert_eq!(main(&many).2.files.len(), MOST_FILES);
    }
}
