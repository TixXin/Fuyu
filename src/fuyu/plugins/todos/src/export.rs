use fuyu_contracts_planner::todos::Priority;
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Env, Failure};
use fuyu_system_base::Content;
use fuyu_system_data::fs::{At, Contents, KnownDirs, Put, Read};

use crate::day;
use crate::item::Todo;

const REAL_MS: i64 = 946_684_800_000;

#[derive(Clone, Copy, Debug, Default)]
pub struct Parts {
    pub priority: bool,
    pub project: bool,
    pub elapsed: bool,
    pub subtasks: bool,
    pub note: bool,
}

impl Parts {
    pub fn read(env: &Env) -> Self {
        Self {
            priority: env.setting("markdownPriority"),
            project: env.setting("markdownProject"),
            elapsed: env.setting("markdownElapsed"),
            subtasks: env.setting("markdownSubtasks"),
            note: env.setting("markdownNote"),
        }
    }
}

pub fn minutes_label(minutes: i64) -> String {
    let minutes = minutes.max(0);
    if minutes < 60 { format!("{minutes}m") } else { format!("{}h {:02}m", minutes / 60, minutes % 60) }
}

fn line(todo: &Todo, parts: Parts, env: &Env, now: i64) -> String {
    let project = todo.project.as_deref().filter(|_| parts.project).map(|name| format!("[{name}] ")).unwrap_or_default();
    let priority = todo.priority.as_ref().filter(|_| parts.priority).map(|priority| {
        env.t(match priority {
            Priority::High => "export.high",
            Priority::Medium => "export.medium",
            Priority::Low => "export.low",
            _ => return String::new(),
        })
        .to_owned()
            + " "
    });
    let mut badges = Vec::new();
    if parts.elapsed {
        if todo.focus_minutes > 0 {
            badges.push(env.tf("export.focus", &[("n", &todo.focus_minutes)]));
        }
        if let Some(started) = todo.started_at.filter(|started| now < REAL_MS || *started >= REAL_MS) {
            badges.push(minutes_label((now - started) / 60_000));
        }
    }
    if let Some(deadline) = todo.deadline.as_deref().filter(|date| day::valid(date)) {
        badges.push(env.tf("export.deadline", &[("date", &&deadline[5..])]));
    }
    let tail = if badges.is_empty() { String::new() } else { format!(" ({})", badges.join(" · ")) };
    let mark = if todo.completed { 'x' } else { ' ' };
    let mut text = format!("- [{mark}] {project}{}{}{tail}", priority.unwrap_or_default(), todo.title);
    if parts.note && !todo.note.is_empty() {
        text.push_str("\n  > ");
        text.push_str(&todo.note);
    }
    if parts.subtasks {
        for subtask in &todo.subtasks {
            let mark = if subtask.completed { 'x' } else { ' ' };
            text.push_str(&format!("\n  - [{mark}] {}", subtask.title));
        }
    }
    text
}

pub fn document(todos: &[Todo], parts: Parts, env: &Env, now: i64) -> String {
    todos.iter().map(|todo| line(todo, parts, env, now)).collect::<Vec<_>>().join("\n")
}

pub fn folder(stored: &str, home: &str) -> Option<String> {
    let stored = stored.trim().replace('\\', "/");
    if stored.is_empty() {
        return None;
    }
    let absolute = stored.starts_with('/') || stored.as_bytes().get(1) == Some(&b':');
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    let full = match stored.strip_prefix('~') {
        Some(inside) if inside.is_empty() || inside.starts_with('/') => format!("{home}{inside}"),
        _ if absolute => stored,
        _ => format!("{home}/{stored}"),
    };
    Some(full.trim_end_matches('/').to_owned())
}

fuyu_plugin::service! {
    pub trait Disk as DiskV1 = "fs/v1" {
        async fn known_dirs(()) -> KnownDirs;
        async fn read(Read) -> Contents;
        async fn create_dir(At) -> ();
        async fn write(Put) -> ();
    }
}

pub async fn save(fs: std::sync::Arc<dyn Disk>, stored: String, date: String, content: String) -> Result<Option<String>, Failure> {
    let home = fs.known_dirs(Caller::default(), ()).await?.home.unwrap_or_default();
    let Some(folder) = folder(&stored, &home) else {
        return Ok(None);
    };
    let path = format!("{folder}/{date}.md");
    let read = Read::new(path.clone()).with_offset(0).with_length(None).with_blob(false);
    if let Ok(there) = fs.read(Caller::default(), read).await {
        let same = match &there.content {
            Content::Text(text) => *text == content,
            Content::Bytes(bytes) => bytes.0 == content.as_bytes(),
            Content::Blob(_) => false,
        };
        if same {
            return Ok(Some(path));
        }
    }
    fs.create_dir(Caller::default(), At::new(folder)).await?;
    fs.write(Caller::default(), Put::new(path.clone(), Content::Text(content))).await?;
    Ok(Some(path))
}
