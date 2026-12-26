//! Small edits to a settings file that belongs to another program. Everything that is not touched
//! keeps its bytes: comments, order, indentation and line endings.
//!
//! [`json`] is for JSON with or without comments, [`block`] for any text in which a whole line can
//! be a marker, such as TOML, YAML or a shell profile.

use std::fmt;

pub mod block;
pub mod json;

/// The text cannot be edited: it does not parse, or it has another shape than expected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broken(pub String);

impl fmt::Display for Broken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Broken {}

/// The edited text, or why it was left alone.
pub type Edited = Result<String, Broken>;
