use fuyu_plugin::view::{Control, Field, Form, Section, Tone, column, form};
use fuyu_plugin::{Env, Node};

use crate::model::{MAX_FOLDERS, key, stem};
use crate::page::status;
use crate::{Act, FIND, Launcher};

const MATCHES: usize = 6;

pub(crate) fn worded<'a>(env: &'a Env, usual: &'a str, mac: &'a str) -> &'a str {
    env.t(if env.system() == "macos" { mac } else { usual })
}

fn button(row: impl Into<String>, title: impl Into<String>, label: &str) -> Field {
    Field::new(row, title, Control::Button { label: label.to_owned() })
}

fn note(row: &str, title: String, text: String) -> Field {
    Field::new(row, title, Control::Status { text, tone: Tone::Plain })
}

fn scanned(state: &Launcher, env: &Env) -> Section {
    let excluded = state.excluded_keys();
    let found = state.catalog.entries.iter().filter(|entry| !excluded.contains(&key(&entry.path))).count();
    let summary = env.tf("manage.summary", &[("found", &found), ("hidden", &state.excluded.len())]);
    let mut rows = vec![button("rescan", summary, env.t("manage.rescan"))];
    if !state.usage.is_empty() {
        rows.push(button("forget", env.t("manage.history"), env.t("manage.forget")));
    }
    Section { title: env.t("manage.apps").to_owned(), hint: String::new(), rows }
}

fn folders(state: &Launcher, env: &Env) -> Section {
    let list = Control::List {
        items: state.folders.clone(),
        max: u32::try_from(MAX_FOLDERS).unwrap_or(u32::MAX),
        placeholder: env.t("manage.folderPlaceholder").to_owned(),
    };
    let mut rows = vec![Field::new("folders", env.t("manage.folderList"), list)];
    if state.folders.len() < MAX_FOLDERS {
        rows.push(Field::new("folder", env.t("manage.folderAdd"), Control::Path { value: String::new(), folder: true }));
    }
    Section { title: env.t("manage.folders").to_owned(), hint: worded(env, "manage.foldersHint", "manage.foldersHintMac").to_owned(), rows }
}

fn quick(env: &Env) -> Section {
    let program = Field::new("program", worded(env, "manage.program", "manage.programMac"), Control::Path { value: String::new(), folder: false });
    Section { title: env.t("quick.title").to_owned(), hint: worded(env, "manage.quickHint", "manage.quickHintMac").to_owned(), rows: vec![program] }
}

fn name_of(state: &Launcher, path: &str) -> String {
    state.catalog.name(path).unwrap_or_else(|| stem(path)).to_owned()
}

fn excluded(state: &Launcher, env: &Env) -> Section {
    let find = Control::Text { value: state.screen.find.clone(), placeholder: env.t("manage.find").to_owned() };
    let mut rows = vec![Field::new(FIND, env.t("manage.exclude"), find)];
    let hidden = state.excluded_keys();
    let wanted = state.screen.find.trim();
    if !wanted.is_empty() {
        let mut matches: Vec<_> = state
            .catalog
            .entries
            .iter()
            .filter(|entry| !hidden.contains(&key(&entry.path)))
            .filter_map(|entry| Some((entry.names.score(wanted), entry)).filter(|(score, _)| *score > 0))
            .collect();
        matches.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        rows.extend(matches.into_iter().take(MATCHES).map(|(_, entry)| {
            let title = if entry.folder.is_empty() { entry.name.clone() } else { format!("{} · {}", entry.name, entry.folder) };
            button(format!("exclude:{}", entry.path), title, env.t("manage.hide"))
        }));
    }
    if state.excluded.is_empty() {
        rows.push(note("none", env.t("manage.hidden").to_owned(), env.t("manage.none").to_owned()));
    }
    rows.extend(state.excluded.iter().map(|path| button(format!("include:{path}"), name_of(state, path), env.t("manage.restore"))));
    Section { title: env.t("manage.excluded").to_owned(), hint: env.t("manage.excludedHint").to_owned(), rows }
}

pub fn manage(state: &Launcher, env: &Env) -> Node {
    let sections = [scanned(state, env), folders(state, env), excluded(state, env), quick(env)];
    let made: Form = form(sections).on(Act::Form);
    let mut parts = Vec::new();
    parts.extend(status(state, env));
    parts.push(made.into());
    column(parts).into()
}
