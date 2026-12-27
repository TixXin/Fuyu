use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{At, Edit, Fs, Lasts, Put, Read, Stat, State, Step};
use serde::{Deserialize, Serialize};

/// What the agent's configuration says about the hooks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Found {
    /// Not looked at yet.
    #[default]
    Unknown,
    /// No hooks of this plugin.
    Missing,
    /// All of them, as they should be.
    Ours,
    /// Some are missing or point somewhere else.
    Partial,
    /// The hooks of an old Fuyu.
    Old,
    /// The file cannot be read or understood.
    Broken,
    /// The file is written in a way the hooks cannot be added to.
    Refused,
}

fn absolute_folder(raw: &str, home: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.contains('\0') {
        return None;
    }
    let expanded = match raw.strip_prefix('~') {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with(['/', '\\'])) => {
            format!("{}{}", home, rest.replace('\\', "/"))
        }
        _ => raw.replace('\\', "/"),
    };
    let is_abs = expanded.starts_with('/')
        || (expanded.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && expanded.get(1..3) == Some(":/"));
    is_abs.then_some(expanded)
}

/// `name` in the configuration folder: the chosen one, else the environment's, else `dir` in the home.
pub fn config_file(configured: &str, from_env: &str, home: &str, dir: &str, name: &str) -> String {
    let home = home.trim().replace('\\', "/");
    let home = home.trim_end_matches('/');
    let folder = absolute_folder(configured, home)
        .or_else(|| absolute_folder(from_env, home))
        .unwrap_or_else(|| format!("{home}/{dir}"));
    format!("{}/{name}", folder.trim_end_matches('/'))
}

pub(crate) fn names(content: &str, program: &str) -> bool {
    content.replace("\\\\", "/").replace('\\', "/").contains(program)
}

/// The text of a file, `None` when there is none. Anything that cannot be read as text is an error.
pub async fn read(fs: &dyn Fs, path: &str) -> Result<Option<String>, String> {
    let found = fs.stat(Caller::default(), Stat::new(vec![path.to_owned()])).await.map_err(|failure| failure.to_string())?;
    match found.first().map(|status| status.state) {
        Some(State::Missing) => return Ok(None),
        Some(State::Present) => {}
        _ => return Err(format!("{path} did not answer")),
    }
    let contents = fs
        .read(Caller::default(), Read::new(path.to_owned()))
        .await
        .map_err(|failure| failure.to_string())?;
    let bytes = match contents.content {
        Content::Bytes(bytes) => bytes.0,
        Content::Text(text) => text.into_bytes(),
        Content::Blob(_) => return Err(format!("{path} is too big")),
    };
    String::from_utf8(bytes).map(Some).map_err(|_| format!("{path} is not UTF-8"))
}

/// Added to a file's name for the copy [`set_aside`] leaves beside it.
pub const SET_ASIDE: &str = ".before-fuyu-next";

const MOST_COPIES: usize = 99;

/// Leaves a copy of a file beside it, for the user to put back by hand. It stays for good: a later copy
/// that differs goes into a file of its own, whose name ends in `-2`, `-3` and so on.
pub async fn set_aside(fs: &dyn Fs, path: &str, content: &str) -> Result<(), String> {
    for number in 1..=MOST_COPIES {
        let path = match number {
            1 => format!("{path}{SET_ASIDE}"),
            _ => format!("{path}{SET_ASIDE}-{number}"),
        };
        match read(fs, &path).await {
            Ok(None) => {
                let put = Put::new(path, Content::Text(content.to_owned()));
                return fs.write(Caller::default(), put).await.map_err(|failure| failure.to_string());
            }
            Ok(Some(kept)) if kept == content => return Ok(()),
            Ok(Some(_)) | Err(_) => {}
        }
    }
    Err(format!("{path} already has {MOST_COPIES} copies beside it"))
}

/// Why a change was not made: someone else wrote the file after it was read.
pub const CHANGED: &str = "changed";

/// How often a change is made again from a fresh read before giving up with [`CHANGED`].
pub const RETRIES: usize = 2;

/// Writes a file that is put back when the plugin is switched off.
pub async fn edit(fs: &dyn Fs, path: &str, from: String, content: String, undo: Vec<Step>) -> Result<(), String> {
    let edit = Edit::new(path.to_owned(), content, undo).with_lasts(Lasts::UntilOff).with_from(Some(from));
    fs.edit(Caller::default(), edit)
        .await
        .map_err(|failure| if failure.code == "busy" { CHANGED.to_owned() } else { failure.to_string() })
}

/// Puts back what [`edit`] changed; false when nothing was on record for this file.
pub async fn undo(fs: &dyn Fs, path: &str) -> Result<bool, String> {
    let undone = fs.undo(Caller::default(), At::new(path.to_owned())).await;
    undone.map_err(|failure| failure.to_string())
}

#[cfg(test)]
mod tests {
    use super::config_file;

    #[test]
    fn config_file_trims_expands_tilde_and_skips_relative_folders() {
        assert_eq!(
            config_file("  ~/.claude/ ", "", "C:\\Users\\me\\", ".claude", "settings.json"),
            "C:/Users/me/.claude/settings.json"
        );
        assert_eq!(config_file("~", "", "/Users/me", ".claude", "settings.json"), "/Users/me/settings.json");
        assert_eq!(
            config_file(" ~\\codex ", "", "C:/Users/me", ".codex", "config.toml"),
            "C:/Users/me/codex/config.toml"
        );
        assert_eq!(
            config_file("relative/folder", " ~/.env-claude ", "/Users/me", ".claude", "settings.json"),
            "/Users/me/.env-claude/settings.json"
        );
        assert_eq!(
            config_file("relative/folder", "also/relative", "C:/Users/me", ".claude", "settings.json"),
            "C:/Users/me/.claude/settings.json"
        );
    }
}
