//! What the main program remembers about an [`Edit`](super::Edit), and how it is undone. Plugins
//! do not need this; [`FakeFs`](super::FakeFs) and the main program share it.

use fuyu_libs_edits::{Broken, block, json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Edit, Lasts, Step};

/// The most steps one file can have.
pub const MAX_STEPS: usize = 64;
/// A longer text is not remembered as a whole.
pub const MAX_REMEMBERED: usize = 256 << 10;

/// What the file was before the first edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Before {
    /// It was not there.
    Missing {
        /// Its folder was not there either.
        folder_made: bool,
    },
    /// It held this.
    Text(String),
    /// It was too long to remember.
    Long,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Key {
    at: Vec<String>,
    was: Option<Value>,
    wrote: Option<Value>,
}

/// Everything needed to undo the edits of one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owed {
    before: Before,
    steps: Vec<Step>,
    #[serde(default)]
    keys: Vec<Key>,
    #[serde(default)]
    lasts: Lasts,
    #[serde(default)]
    written: Option<String>,
}

/// What to do with the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum After {
    /// Nothing; it holds nothing of ours.
    Leave,
    /// Write this.
    Write(String),
    /// Remove it, it was made for the edit.
    Remove {
        /// Remove the folder as well if it is empty.
        folder: bool,
    },
}

fn path(keys: &[String]) -> Vec<&str> {
    keys.iter().map(String::as_str).collect()
}

fn plain(text: &str) -> Option<Value> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn same(one: &str, other: &str) -> bool {
    let bare = |text: &str| text.split_whitespace().collect::<String>();
    bare(one) == bare(other) || plain(one).is_some_and(|one| plain(other) == Some(one))
}

impl Owed {
    /// Remember one more edit. `now` is what the file holds, `None` if it is not there.
    pub fn after(
        earlier: Option<Self>,
        now: Option<&str>,
        folder_made: bool,
        edit: &Edit,
    ) -> Result<Self, Broken> {
        if edit.undo.is_empty() {
            return Err(Broken("say how to undo it".into()));
        }
        let ours = earlier.as_ref().is_none_or(|owed| owed.written.is_some() && owed.written.as_deref() == now);
        let mut owed = earlier.unwrap_or_else(|| Self {
            before: match now {
                None => Before::Missing { folder_made },
                Some(text) if text.len() > MAX_REMEMBERED => Before::Long,
                Some(text) => Before::Text(text.to_owned()),
            },
            steps: Vec::new(),
            keys: Vec::new(),
            lasts: edit.lasts,
            written: None,
        });
        owed.written = Some(edit.content.clone()).filter(|text| ours && text.len() <= MAX_REMEMBERED);
        if edit.lasts == Lasts::UntilOff {
            owed.lasts = Lasts::UntilOff;
        }
        for key in &mut owed.keys {
            let at = path(&key.at);
            let made = json::get(&edit.content, &at)?;
            match now.map_or(Ok(None), |text| json::get(text, &at)) {
                Ok(found) if found == made => {}
                Ok(found) => {
                    if found != key.wrote {
                        key.was = found;
                    }
                    key.wrote = made;
                }
                Err(_) => key.wrote = made,
            }
        }
        for step in &edit.undo {
            if let Step::PutKey { at } = step
                && !owed.keys.iter().any(|key| key.at == *at)
            {
                let was = now.map_or(Ok(None), |text| json::get(text, &path(at)))?;
                let wrote = json::get(&edit.content, &path(at))?;
                owed.keys.push(Key { at: at.clone(), was, wrote });
            }
            if !owed.steps.contains(step) {
                owed.steps.push(step.clone());
            }
        }
        if owed.steps.len() > MAX_STEPS {
            return Err(Broken(format!("a file can have {MAX_STEPS} steps")));
        }
        owed.undone(&edit.content)?;
        Ok(owed)
    }

    /// How long the edit stays.
    pub fn lasts(&self) -> Lasts {
        self.lasts
    }

    fn cut(&self, mut text: String) -> Result<String, Broken> {
        for step in &self.steps {
            text = match step {
                Step::CutBlock { begin, end } => block::cut(&text, begin, end)?,
                Step::CutItems { under, words } => json::cut(&text, &path(under), words)?,
                Step::PutKey { .. } | Step::PutItem { .. } | Step::PutText { .. } => text,
            };
        }
        Ok(text)
    }

    fn untouched<'a>(&self, now: &str, before: &'a str) -> Option<&'a str> {
        let gives_back = self.steps.iter().any(|step| matches!(step, Step::PutItem { .. } | Step::PutText { .. }));
        let clean = self.cut(before.to_owned()).is_ok_and(|cut| cut == before);
        (gives_back && clean && self.written.as_deref() == Some(now)).then_some(before)
    }

    fn strangers(&self, now: &str) -> String {
        let Some(written) = &self.written else { return String::new() };
        let added = self.steps.iter().filter_map(|step| match step {
            Step::CutBlock { begin, end } => Some(unwritten(now, written, begin, end)),
            _ => None,
        });
        added.collect()
    }

    fn undone(&self, now: &str) -> Result<String, Broken> {
        let mut text = self.cut(now.to_owned())?;
        text = appended(text, &self.strangers(now));
        for Key { at, was, wrote } in &self.keys {
            let at = path(at);
            if was == wrote || json::get(&text, &at)? != *wrote {
                continue;
            }
            text = match was {
                Some(was) => json::set(&text, &at, was)?,
                None => json::remove(&text, &at)?,
            };
        }
        for step in &self.steps {
            if let Step::PutItem { under, item } = step {
                text = json::add(&text, &path(under), item)?;
            }
            if let Step::PutText { text: lines } = step {
                text = appended(text, lines);
            }
        }
        Ok(text)
    }

    /// Undo everything in what the file holds now.
    pub fn undo(&self, now: &str) -> Result<After, Broken> {
        let text = self.undone(now)?;
        Ok(match &self.before {
            Before::Missing { folder_made } if same(&text, "{}") || same(&text, "") => {
                After::Remove {
                    folder: *folder_made,
                }
            }
            Before::Text(before) if before == now => After::Leave,
            Before::Text(before) if self.untouched(now, before).is_some() => After::Write(before.clone()),
            Before::Text(before) if same(&text, before) => After::Write(before.clone()),
            _ if text == now => After::Leave,
            _ => After::Write(text),
        })
    }
}

fn table(line: &str) -> Option<&str> {
    let line = line.trim();
    (line.starts_with('[') && !line.starts_with("[ ") && line.ends_with(']')).then_some(line)
}

fn inside<'a>(text: &'a str, begin: &'a str, end: &'a str) -> impl Iterator<Item = &'a str> {
    let after = text.split_inclusive('\n').skip_while(move |line| line.trim() != begin).skip(1);
    after.take_while(move |line| line.trim() != end)
}

fn unwritten(now: &str, written: &str, begin: &str, end: &str) -> String {
    let ours: Vec<&str> = inside(written, begin, end).filter_map(table).collect();
    if ours.is_empty() {
        return String::new();
    }
    let mut theirs = false;
    let kept = inside(now, begin, end).filter(|line| {
        if let Some(head) = table(line) {
            theirs = !ours.contains(&head) && !head.starts_with("[hooks.state");
        }
        theirs
    });
    kept.collect()
}

fn appended(mut text: String, lines: &str) -> String {
    let plain = |text: &str| text.replace("\r\n", "\n");
    let wanted = plain(lines);
    if wanted.trim().is_empty() || plain(&text).contains(wanted.trim()) {
        return text;
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    if !text.is_empty() && !text.ends_with('\n') {
        text.push_str(newline);
    }
    text.push_str(&wanted.trim_end().replace('\n', newline));
    text.push_str(newline);
    text
}
