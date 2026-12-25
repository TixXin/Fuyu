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

/// `name` in the configuration folder: the chosen one, else the environment's, else `dir` in the home.
pub fn config_file(configured: &str, from_env: &str, home: &str, dir: &str, name: &str) -> String {
    let folder = [configured, from_env].into_iter().find(|folder| !folder.trim().is_empty());
    let folder = match folder {
        Some(folder) => folder.replace('\\', "/"),
        None => format!("{}/{dir}", home.replace('\\', "/").trim_end_matches('/')),
    };
    format!("{}/{name}", folder.trim_end_matches('/'))
}

/// The command line of a hook for an agent that runs it with `cmd.exe`. It does nothing when the
/// program is gone, so a removed Fuyu never stops the agent.
pub fn cmd_line(program: &str, args: &[&str]) -> Result<String, String> {
    let program = program.replace('/', "\\");
    if program.is_empty() || program.contains(['%', '"', '\r', '\n']) {
        return Err(format!("cmd cannot run {program}"));
    }
    Ok(format!("if exist \"{program}\" \"{program}\" relay {}", args.join(" ")))
}

/// The text of a file, `None` when there is none. Anything that cannot be read as text is an error.
pub async fn read(fs: &dyn Fs, path: &str) -> Result<Option<String>, String> {
    let found = fs.stat(Caller::default(), Stat { paths: vec![path.to_owned()] }).await.map_err(|failure| failure.to_string())?;
    match found.first().map(|status| status.state) {
        Some(State::Missing) => return Ok(None),
        Some(State::Present) => {}
        _ => return Err(format!("{path} did not answer")),
    }
    let contents = fs
        .read(Caller::default(), Read { path: path.to_owned(), ..Read::default() })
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
                let put = Put { path, content: Content::Text(content.to_owned()) };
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
    let edit = Edit { path: path.to_owned(), content, undo, lasts: Lasts::UntilOff, from: Some(from) };
    fs.edit(Caller::default(), edit)
        .await
        .map_err(|failure| if failure.code == "busy" { CHANGED.to_owned() } else { failure.to_string() })
}

/// Puts back what [`edit`] changed; false when nothing was on record for this file.
pub async fn undo(fs: &dyn Fs, path: &str) -> Result<bool, String> {
    let undone = fs.undo(Caller::default(), At { path: path.to_owned() }).await;
    undone.map_err(|failure| failure.to_string())
}
