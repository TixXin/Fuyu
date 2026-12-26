use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use crate::package::{attempt, id_of};
use crate::{Failed, Options};

const LOOK_EVERY: Duration = Duration::from_millis(500);
const WATCHED: [&str; 11] = [
    "Cargo.toml", "src", "text", "assets", "dist", "package.json",
    "package-lock.json", "pnpm-lock.yaml", "yarn.lock", "bun.lock", "tsconfig.json",
];

pub fn stamp(dir: &Path) -> (u64, Option<SystemTime>) {
    let node = crate::node::selected(dir);
    let seen = WATCHED.into_iter().filter(|name| !node || *name != "dist")
        .fold((0, None), |seen, name| visit(&dir.join(name), seen));
    crate::node::extra_source(dir).map_or(seen, |path| visit(&path, seen))
}

fn visit(path: &Path, (count, newest): (u64, Option<SystemTime>)) -> (u64, Option<SystemTime>) {
    let Ok(metadata) = std::fs::metadata(path) else { return (count, newest) };
    if metadata.is_dir() {
        let Ok(entries) = std::fs::read_dir(path) else { return (count, newest) };
        return entries.flatten().fold((count, newest), |seen, entry| visit(&entry.path(), seen));
    }
    (count + 1, newest.max(metadata.modified().ok()))
}

enum Outcome {
    Built(PathBuf),
    Failed { id: String, said: String },
}

fn words(outcome: &Outcome, note: &Path) -> std::io::Result<[OsString; 2]> {
    Ok(match outcome {
        Outcome::Built(folder) => ["--dev-plugin".into(), std::path::absolute(folder)?.into_os_string()],
        Outcome::Failed { id, said } => {
            std::fs::write(note, format!("{id}\n{said}"))?;
            ["--dev-failed".into(), note.as_os_str().to_owned()]
        }
    })
}

fn program(app: &Path) -> PathBuf {
    let programs = app.join("Contents").join("MacOS");
    let inside = ["fuyu", "fuyu-next"].map(|name| programs.join(name));
    inside.into_iter().find(|program| program.is_file()).unwrap_or_else(|| app.to_owned())
}

fn hand_over(app: &Path, outcome: &Outcome) {
    let note = std::env::temp_dir().join(format!("fuyu-dev-{}.txt", std::process::id()));
    let sent = words(outcome, &note).and_then(|words| Command::new(program(app)).args(words).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn());
    if let Err(error) = sent {
        eprintln!("没能告诉主程序 / could not tell the app at {}: {error}", app.display());
    }
}

fn once(options: &Options) -> Option<Outcome> {
    let mut said = String::new();
    match attempt(options, Some(&mut said)) {
        Ok(done) => {
            println!("{done}");
            Some(Outcome::Built(done.folder))
        }
        Err(failed) => {
            eprintln!("{failed}");
            let said = if said.is_empty() { failed.0 } else { said };
            id_of(options).map(|id| Outcome::Failed { id, said })
        }
    }
}

pub fn dev(options: &Options, app: Option<&Path>) -> Result<(), Failed> {
    if app.is_none() {
        println!("没说主程序在哪，只重编不换上 / no app given, building only: --app <主程序 exe> 或环境变量 FUYU_APP");
    }
    let mut built = None;
    loop {
        let now = stamp(&options.dir);
        if built != Some(now) {
            built = Some(now);
            if let (Some(outcome), Some(app)) = (once(options), app) {
                hand_over(app, &outcome);
            }
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_app_is_opened_by_the_program_inside_it() {
        let folder = std::env::temp_dir().join(format!("fuyu-dev-app-{}", std::process::id()));
        let app = folder.join("Fuyu.app");
        let programs = app.join("Contents/MacOS");
        std::fs::create_dir_all(&programs).unwrap();
        std::fs::write(programs.join("fuyu-cli"), "").unwrap();
        assert_eq!(program(&app), app);
        for name in ["fuyu-next", "fuyu"] {
            std::fs::write(programs.join(name), "").unwrap();
            assert_eq!(program(&app), programs.join(name));
        }
        let plain = programs.join("fuyu");
        assert_eq!(program(&plain), plain);
        std::fs::remove_dir_all(folder).unwrap();
    }
    use crate::package::excerpt;

    #[test]
    fn what_the_app_is_told_names_the_package_or_the_plugin_that_did_not_build() {
        let folder = std::env::temp_dir().join(format!("fuyu-dev-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let note = folder.join("note.txt");
        let [flag, at] = words(&Outcome::Built(PathBuf::from("out")), &note).unwrap();
        assert_eq!(flag, "--dev-plugin");
        assert!(Path::new(&at).is_absolute() && Path::new(&at).ends_with("out"));
        let said = excerpt(["   Compiling x", "error[E0425]: no `y`", " --> src/lib.rs:3"].map(str::to_owned));
        let [flag, at] = words(&Outcome::Failed { id: "@me/x".into(), said }, &note).unwrap();
        assert_eq!((flag, at), (OsString::from("--dev-failed"), note.clone().into_os_string()));
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "@me/x\nerror[E0425]: no `y`\n --> src/lib.rs:3");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
