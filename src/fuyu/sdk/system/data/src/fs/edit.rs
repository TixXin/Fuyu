use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How long an edit stays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Lasts {
    /// Until the user turns the plugin off or removes it. Hooks, server entries.
    #[default]
    UntilOff,
    /// Until the plugin stops for any reason, or Fuyu quits. Something changed for a moment.
    UntilStopped,
}

/// One step of undoing an edit. It works on what the file holds by then, so what the user changed
/// in between stays. A path is the keys from the top of a JSON file, with or without comments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    /// Take out the block between two marker lines, markers included.
    CutBlock {
        /// The whole first line.
        begin: String,
        /// The whole last line.
        end: String,
    },
    /// Take out the list items that name something: an object in a list, at any depth below the
    /// path, with a text that contains the words. What this leaves empty goes too.
    CutItems {
        /// Where to look.
        under: Vec<String>,
        /// Words only your own items have, such as the full path of a program.
        words: String,
    },
    /// Give a key the value it had before the first edit, or remove it if it was not there. It is
    /// left alone if the user changed it since.
    PutKey {
        /// The key.
        at: Vec<String>,
    },
    /// Put an item back into a list, for something the edit replaced.
    PutItem {
        /// The list.
        under: Vec<String>,
        /// The item.
        item: Value,
    },
    /// Put lines back at the end of a plain text file, such as a block the edit replaced in a
    /// TOML file. Nothing is added when the file already holds them.
    PutText {
        /// The lines.
        text: String,
    },
}

/// Write a file that belongs to another program.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Edit {
    /// The file; a link is not written through.
    pub path: String,
    /// The whole new text.
    pub content: String,
    /// How to undo it, at least one step. A second edit of the same file adds to the steps of the
    /// first, and what was there before the first is what comes back.
    pub undo: Vec<Step>,
    /// How long it stays.
    #[serde(default)]
    pub lasts: Lasts,
    /// The text `content` was made from, empty if there was no file. When the file no longer
    /// holds it, nothing is written and the call is refused as busy. `None` writes anyway.
    #[serde(default)]
    pub from: Option<String>,
}

impl Edit {
    pub fn new(path: String, content: String, undo: Vec<Step>) -> Self {
        Self { path, content, undo, ..Self::default() }
    }
}

fuyu_api::setters!(Edit { with_lasts => lasts: Lasts, with_from => from: Option<String> });
