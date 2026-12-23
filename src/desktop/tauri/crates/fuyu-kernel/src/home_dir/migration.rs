use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::rename_migration::data_dirs::copy_tree;
use fuyu_base::home_dir::{allows_auto_hooks, current, default_home, source, Source, POINTER_FILE};

pub const STATE_FILE: &str = "home-migration.json";
pub const TODO_DIR: &str = "todo";
pub const COPYING_FILE: &str = "home-copying";
const DATA_MARKERS: [&str; 3] = ["todos.json", "settings.json", "plugins"];
const DATA_BEFORE_0_3: &str = "clipboard-history.json";

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub from: Option<String>,
    pub at: u64,
    pub hooks: bool,
    pub todos: bool,
    pub hooks_home: Option<String>,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0)
}

pub fn hooks_point_elsewhere(state: &State, home: &Path, default_home: Option<&Path>) -> bool {
    let recorded = state.hooks_home.as_deref().map(PathBuf::from).or_else(|| default_home.map(Path::to_path_buf));
    recorded.as_deref() != Some(home)
}

pub fn has_island_data(dir: &Path) -> bool {
    DATA_MARKERS.iter().any(|name| dir.join(name).exists())
}

fn has_old_data(app_data: &Path) -> bool {
    has_island_data(app_data) || app_data.join(DATA_BEFORE_0_3).exists()
}

pub fn holds_whole_data(dir: &Path) -> bool {
    has_island_data(dir) && !dir.join(COPYING_FILE).exists()
}

pub fn copy_whole(from: &Path, to: &Path) -> io::Result<()> {
    let copying = to.join(COPYING_FILE);
    fs::write(&copying, "")?;
    copy_tree(from, to)?;
    fuyu_base::fs_write::remove_file(&copying)
}

pub fn write_state(dir: &Path, state: &State) -> io::Result<()> {
    let text = serde_json::to_string_pretty(state).map_err(io::Error::other)?;
    fs::write(dir.join(STATE_FILE), text)
}

fn staging(home: &Path) -> PathBuf {
    let mut name = home.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(".migrating");
    home.with_file_name(name)
}

fn remove_dir_if_present(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn is_empty_dir(dir: &Path) -> bool {
    fs::read_dir(dir).map(|mut entries| entries.next().is_none()).unwrap_or(false)
}

pub fn before_start(app_data: &Path, home: &Path) -> io::Result<()> {
    if home == app_data || home.join(STATE_FILE).exists() {
        return Ok(());
    }
    if holds_whole_data(home) || !has_old_data(app_data) {
        fs::create_dir_all(home)?;
        let fresh = !has_old_data(app_data);
        return write_state(home, &State { at: now_ms(), hooks: fresh, todos: fresh, ..State::default() });
    }
    let state = State { from: Some(app_data.display().to_string()), at: now_ms(), ..State::default() };
    if home.exists() && !is_empty_dir(home) {
        copy_whole(app_data, home)?;
        let _ = fs::remove_file(home.join(POINTER_FILE));
        return write_state(home, &state);
    }
    let staged = staging(home);
    let result = (|| {
        remove_dir_if_present(&staged)?;
        copy_tree(app_data, &staged)?;
        let _ = fs::remove_file(staged.join(POINTER_FILE));
        write_state(&staged, &state)?;
        if home.exists() {
            fs::remove_dir(home)?;
        }
        if let Some(parent) = home.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&staged, home)
    })();
    if result.is_err() {
        let _ = remove_dir_if_present(&staged);
    }
    result
}

pub fn before_portable_start(home: &Path) -> io::Result<()> {
    if home.join(STATE_FILE).exists() {
        return Ok(());
    }
    fs::create_dir_all(home)?;
    let fresh = !has_island_data(home);
    write_state(home, &State { at: now_ms(), hooks: fresh, todos: true, ..State::default() })
}

pub fn legacy_todo_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|profile| PathBuf::from(profile).join("Documents").join("FocuSD"))
}

pub fn copy_markdown(from: &Path, to: &Path) -> io::Result<usize> {
    if !from.is_dir() {
        return Ok(0);
    }
    fs::create_dir_all(to)?;
    let mut copied = 0;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        let is_markdown = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("md"));
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_file() && is_markdown && !target.exists() {
            fs::copy(&path, &target)?;
            copied += 1;
        }
    }
    Ok(copied)
}

pub fn should_reinstall_hooks(state: &State, home: &Path, default_home: Option<&Path>, source: Source) -> bool {
    allows_auto_hooks(source) && (!state.hooks || hooks_point_elsewhere(state, home, default_home))
}

pub fn run_after_start<F>(
    home: &Path,
    default_home: Option<&Path>,
    source: Source,
    legacy_todo_dir: Option<&Path>,
    reinstall_hooks: F,
) where
    F: FnOnce() -> Result<bool, String>,
{
    let path = home.join(STATE_FILE);
    let Some(mut state) = fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str::<State>(&text).ok()) else {
        return;
    };
    let here = home.display().to_string();
    let allow_hooks = allows_auto_hooks(source);
    let need_hooks = should_reinstall_hooks(&state, home, default_home, source);
    let need_todos = !state.todos;
    if !need_hooks && !need_todos {
        if allow_hooks && state.hooks && state.hooks_home.as_deref() != Some(here.as_str()) {
            state.hooks_home = Some(here);
            let _ = write_state(home, &state);
        }
        return;
    }
    if need_hooks {
        match reinstall_hooks() {
            Ok(_) => {
                state.hooks = true;
                state.hooks_home = Some(here);
            }
            Err(error) => {
                state.hooks = false;
                eprintln!("could not point the agent hooks at {}: {error}", home.display());
            }
        }
    }
    if need_todos {
        match legacy_todo_dir.map(|from| copy_markdown(from, &home.join(TODO_DIR))) {
            Some(Err(error)) => eprintln!("could not copy the daily todo Markdown: {error}"),
            _ => state.todos = true,
        }
    }
    let _ = write_state(home, &state);
}

pub fn after_start<F>(reinstall_hooks: F)
where
    F: FnOnce() -> Result<bool, String> + Send + 'static,
{
    let Some(home) = current().map(Path::to_path_buf) else {
        return;
    };
    let source = source();
    let path = home.join(STATE_FILE);
    let Some(mut state) = fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str::<State>(&text).ok()) else {
        return;
    };
    let default_home = default_home();
    let here = home.display().to_string();
    let allow_hooks = allows_auto_hooks(source);
    let need_hooks = should_reinstall_hooks(&state, &home, default_home.as_deref(), source);
    let need_todos = !state.todos;
    if !need_hooks && !need_todos {
        if allow_hooks && state.hooks && state.hooks_home.as_deref() != Some(here.as_str()) {
            state.hooks_home = Some(here);
            let _ = write_state(&home, &state);
        }
        return;
    }
    let _ = std::thread::Builder::new().name("home-migration".into()).spawn(move || {
        run_after_start(&home, default_home.as_deref(), source, legacy_todo_dir().as_deref(), reinstall_hooks);
    });
}

#[cfg(test)]
#[path = "migration_tests.rs"]
mod tests;
