use std::{fs, path::PathBuf};

use super::{
    model::{is_date, TodoItem},
    prefs::TodoPrefs,
};

const MIN_REAL_TIMESTAMP_MS: i64 = 946_684_800_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MarkdownOptions {
    pub priority: bool,
    pub elapsed: bool,
    pub project: bool,
    pub subtasks: bool,
    pub note: bool,
}

impl Default for MarkdownOptions {
    fn default() -> Self {
        Self {
            priority: true,
            elapsed: false,
            project: true,
            subtasks: true,
            note: true,
        }
    }
}

impl MarkdownOptions {
    pub(crate) fn from_prefs(prefs: &TodoPrefs) -> Self {
        Self {
            priority: prefs.markdown_priority,
            elapsed: prefs.markdown_elapsed,
            project: prefs.markdown_project,
            subtasks: prefs.markdown_subtasks,
            note: prefs.markdown_note,
        }
    }
}

fn priority_mark(priority: Option<&str>) -> &'static str {
    match priority {
        Some("high") => "[!高] ",
        Some("medium") => "[!中] ",
        Some("low") => "[!低] ",
        _ => "",
    }
}

fn format_elapsed_minutes(started_at: i64, now_ms: i64) -> String {
    let total_minutes = ((now_ms - started_at) / 60_000).max(0);
    if total_minutes < 60 {
        return format!("{total_minutes}m");
    }
    let hours = total_minutes / 60;
    let minutes = total_minutes % 60;
    format!("{hours}h {minutes:02}m")
}

fn todo_elapsed_label(started_at: Option<i64>, now_ms: i64) -> Option<String> {
    let started_at = started_at?;
    if now_ms >= MIN_REAL_TIMESTAMP_MS && started_at < MIN_REAL_TIMESTAMP_MS {
        return None;
    }
    let label = format_elapsed_minutes(started_at, now_ms);
    (!label.is_empty()).then_some(label)
}

fn format_focus_badge(focus_minutes: Option<u32>) -> Option<String> {
    let minutes = focus_minutes?;
    (minutes > 0).then(|| format!("专注 {minutes}m"))
}

pub(crate) fn format_todos_as_markdown(todos: &[TodoItem], options: &MarkdownOptions, now_ms: i64) -> String {
    todos
        .iter()
        .map(|todo| {
            let project = if options.project {
                todo.project.as_deref().filter(|value| !value.is_empty()).map(|value| format!("[{value}] ")).unwrap_or_default()
            } else {
                String::new()
            };
            let priority = if options.priority { priority_mark(todo.priority.as_deref()) } else { "" };
            let started_at = todo.started_at.as_ref().and_then(|value| value.as_i64().or_else(|| value.as_f64().map(|n| n as i64)));
            let elapsed = if options.elapsed { todo_elapsed_label(started_at, now_ms) } else { None };
            let focus = if options.elapsed { format_focus_badge(todo.focus_minutes) } else { None };
            let deadline = todo
                .deadline
                .as_deref()
                .filter(|value| is_date(value))
                .and_then(|value| value.get(5..))
                .map(|short| format!("截止 {short}"));
            let meta_parts: Vec<String> = [focus, elapsed, deadline].into_iter().flatten().collect();
            let suffix = if meta_parts.is_empty() {
                String::new()
            } else {
                format!(" ({})", meta_parts.join(" · "))
            };
            let check = if todo.completed { "x" } else { " " };
            let mut lines = vec![format!("- [{check}] {project}{priority}{}{suffix}", todo.title)];
            if options.note {
                if let Some(note) = todo.note.as_deref().filter(|value| !value.is_empty()) {
                    lines.push(format!("  > {note}"));
                }
            }
            if options.subtasks && !todo.subtasks.is_empty() {
                for subtask in &todo.subtasks {
                    let mark = if subtask.completed { "x" } else { " " };
                    lines.push(format!("  - [{mark}] {}", subtask.title));
                }
            }
            lines.join("\n")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn format_todo_document_as_markdown(
    todos: &[TodoItem],
    daily_note: &str,
    options: &MarkdownOptions,
    now_ms: i64,
) -> String {
    let todo_markdown = format_todos_as_markdown(todos, options, now_ms);
    let daily_markdown = daily_note.trim_end();
    if !todo_markdown.is_empty() && !daily_markdown.is_empty() {
        return format!("{todo_markdown}\n\n{daily_markdown}");
    }
    if !todo_markdown.is_empty() {
        todo_markdown
    } else {
        daily_markdown.to_string()
    }
}

fn comparable_directory(directory: &str) -> String {
    directory
        .trim()
        .trim_end_matches(['/', '\\'])
        .replace('/', "\\")
        .to_ascii_lowercase()
}

pub(crate) fn same_directory(a: &str, b: &str) -> bool {
    let left = comparable_directory(a);
    !left.is_empty() && left == comparable_directory(b)
}

pub(crate) fn resolve_save_directory(
    stored: Option<&str>,
    legacy_default: Option<&str>,
    current_default: Option<&str>,
) -> Option<String> {
    let current = current_default.map(str::trim).filter(|value| !value.is_empty());
    let Some(stored) = stored else {
        return current.map(str::to_owned);
    };
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let (Some(legacy), Some(next)) = (legacy_default, current) {
        if same_directory(trimmed, legacy) && !same_directory(next, legacy) {
            return Some(next.to_owned());
        }
    }
    Some(trimmed.to_owned())
}

pub(crate) fn export_markdown_file(directory: &str, date: &str, content: &str) -> Result<String, String> {
    let directory = directory.trim();
    if directory.is_empty() {
        return Err("Todo save path is empty.".to_string());
    }
    if !date.chars().all(|ch| ch.is_ascii_digit() || ch == '-') {
        return Err("Todo date contains invalid filename characters.".to_string());
    }
    let directory_path = PathBuf::from(directory);
    fs::create_dir_all(&directory_path).map_err(|error| error.to_string())?;
    let file_path = directory_path.join(format!("{date}.md"));
    if fs::read_to_string(&file_path).ok().as_deref() != Some(content) {
        fs::write(&file_path, content).map_err(|error| error.to_string())?;
    }
    Ok(file_path.to_string_lossy().to_string())
}
