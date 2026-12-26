use fuyu_libs_agents::{Found, edit, overall, read, set_aside, there, undo};
use fuyu_system_data::fs::{Fs, Step};
use serde_json::json;

const TEMPLATE: &str = include_str!("fuyu-relay.js");
const FIRST: &str = "import { spawn } from \"node:child_process\";";
const LAST: &str = "export default { id: \"fuyu-relay\", server, setup: async () => {} };";
const OLD_MARK: &str = "id: \"fuyu-island\",";
const STUB_FIRST: &str = "const FUYU = \"fuyu-relay\";";
const STUB_LAST: &str = "export default { id: \"fuyu-island-off\", server: async () => ({}), setup: async () => {} };";

pub struct Target {
    pub agent: String,
    pub config: String,
    pub data: String,
}

impl Target {
    pub fn file(&self) -> String {
        format!("{}/plugin/fuyu-relay.js", self.config)
    }

    pub fn old(&self) -> String {
        format!("{}/plugin/fuyu-island.js", self.config)
    }

    pub fn line(&self) -> String {
        format!("{}\t{}\t{}", self.agent, self.config, self.data)
    }
}

fn targets(path: &str) -> Vec<Target> {
    let read = |line: &str| {
        let mut parts = line.split('\t').map(str::to_owned);
        Some(Target { agent: parts.next()?, config: parts.next()?, data: parts.next()? })
    };
    path.lines().filter_map(read).collect()
}

async fn here(fs: &dyn Fs, path: &str) -> Vec<Target> {
    let mut found = Vec::new();
    for one in targets(path) {
        if there(fs, &[one.config.clone(), one.data.clone()]).await {
            found.push(one);
        }
    }
    found
}

pub fn text(program: &str, agent: &str) -> String {
    let template = TEMPLATE.replace("\r\n", "\n");
    template.replace("\"__PROGRAM__\"", &json!(program).to_string()).replace("__AGENT__", agent)
}

async fn state(fs: &dyn Fs, target: &Target, program: &str) -> Found {
    let (Ok(old), Ok(new)) = (read(fs, &target.old()).await, read(fs, &target.file()).await) else {
        return Found::Broken;
    };
    if old.is_some_and(|old| old.contains(OLD_MARK)) {
        return Found::Old;
    }
    match new {
        None => Found::Missing,
        Some(now) if now.replace("\r\n", "\n") == text(program, &target.agent) => Found::Ours,
        Some(now) if now.contains(LAST) => Found::Partial,
        Some(_) => Found::Refused,
    }
}

pub async fn check(fs: &dyn Fs, path: &str, program: &str) -> Found {
    let mut found = Vec::new();
    for target in here(fs, path).await {
        found.push(state(fs, &target, program).await);
    }
    overall(&found)
}

fn block(first: &str, last: &str) -> Step {
    Step::CutBlock { begin: first.to_owned(), end: last.to_owned() }
}

pub async fn install(fs: &dyn Fs, path: &str, program: &str) -> Result<Vec<String>, String> {
    let mut taken = Vec::new();
    for target in here(fs, path).await {
        let file = target.file();
        let wanted = text(program, &target.agent);
        let now = read(fs, &file).await?;
        if now.as_ref().is_some_and(|now| !now.contains(LAST)) {
            return Err(format!("{file} was written by someone else"));
        }
        let now = now.unwrap_or_default();
        if now.replace("\r\n", "\n") != wanted {
            if !now.is_empty() {
                set_aside(fs, &file, &now).await?;
            }
            edit(fs, &file, now, wanted, vec![block(FIRST, LAST)]).await?;
        }
        let old = target.old();
        if let Some(theirs) = read(fs, &old).await?
            && theirs.contains(OLD_MARK)
        {
            set_aside(fs, &old, &theirs).await?;
            let back = vec![block(STUB_FIRST, STUB_LAST), Step::PutText { text: theirs.clone() }];
            edit(fs, &old, theirs, format!("{STUB_FIRST}\n{STUB_LAST}\n"), back).await?;
            taken.push(old);
        }
    }
    Ok(taken)
}

pub async fn uninstall(fs: &dyn Fs, path: &str) -> Result<(), String> {
    let mut done = Ok(());
    for target in targets(path) {
        for file in [target.file(), target.old()] {
            done = done.and(undo(fs, &file).await.map(drop));
        }
    }
    done
}
