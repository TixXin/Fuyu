use fuyu_plugin::Env;

use crate::item::Todo;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Open,
    OpenCount,
    All,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub scope: Scope,
    pub checkbox: bool,
    pub replace: bool,
    pub when_done: bool,
}

impl Options {
    pub fn read(env: &Env) -> Self {
        Self {
            scope: match env.setting::<String>("digestScope").as_str() {
                "openCount" => Scope::OpenCount,
                "all" => Scope::All,
                _ => Scope::Open,
            },
            checkbox: env.setting::<String>("digestFormat") == "checkbox",
            replace: env.setting("digestReplace"),
            when_done: env.setting("digestWhenDone"),
        }
    }
}

fn item(todo: &Todo, options: Options, env: &Env) -> String {
    let label = todo.project.as_ref().map_or_else(|| todo.title.clone(), |project| format!("[{project}] {}", todo.title));
    if options.checkbox {
        let mark = if todo.completed { 'x' } else { ' ' };
        return format!("- [{mark}] {label}");
    }
    let done = if todo.completed { env.t("digest.done_suffix") } else { "" };
    format!("- {label}{done}")
}

pub fn build(todos: &[Todo], options: Options, env: &Env, clock: &str) -> Option<String> {
    let open: Vec<&Todo> = todos.iter().filter(|todo| !todo.completed).collect();
    let done: Vec<&Todo> = todos.iter().filter(|todo| todo.completed).collect();
    if open.is_empty() && !options.when_done {
        return None;
    }
    let header = if options.scope == Scope::Open {
        env.tf("digest.header_open", &[("clock", &clock), ("open", &open.len())])
    } else {
        env.tf("digest.header_count", &[("clock", &clock), ("open", &open.len()), ("done", &done.len())])
    };
    let mut lines = vec![header];
    let listed = open.iter().chain(done.iter().filter(|_| options.scope == Scope::All));
    lines.extend(listed.map(|todo| item(todo, options, env)));
    if open.is_empty() {
        lines.push(env.t(if todos.is_empty() { "digest.none" } else { "digest.all_done" }).to_owned());
    }
    Some(lines.join("\n"))
}

pub fn place(note: &str, block: &str, previous: Option<&str>) -> (String, bool) {
    if let Some(previous) = previous.filter(|previous| !previous.is_empty())
        && let Some(at) = note.rfind(previous)
    {
        return (format!("{}{block}{}", &note[..at], &note[at + previous.len()..]), true);
    }
    let trimmed = note.trim_end();
    let placed = if trimmed.is_empty() { block.to_owned() } else { format!("{trimmed}\n\n{block}") };
    (placed, false)
}
