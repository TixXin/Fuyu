#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod win;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use crate::package::{attempt, id_of};
use crate::{Failed, Options};

const LOOK_EVERY: Duration = Duration::from_millis(500);
const WATCHED: [&str; 16] = [
    "Cargo.toml", "plugin.toml", "build.rs", "src", "text", "assets", "dist", "package.json", "README.md", "CHANGELOG.md", "LICENSE",
    "package-lock.json", "pnpm-lock.yaml", "yarn.lock", "bun.lock", "tsconfig.json",
];
static STOP: AtomicBool = AtomicBool::new(false);

type Snapshot = BTreeMap<PathBuf, (u64, Option<SystemTime>, Option<SystemTime>)>;

pub fn stamp(dir: &Path) -> (u64, Option<SystemTime>) {
    let files = snapshot(dir);
    (files.len() as u64, files.values().filter_map(|file| file.1).max())
}

fn snapshot(dir: &Path) -> Snapshot {
    let mut seen = Snapshot::new();
    let node = crate::node::selected(dir);
    for name in WATCHED {
        if node && name == "dist" {
            continue;
        }
        visit(dir.join(name), &mut seen);
    }
    if let Some(path) = crate::node::extra_source(dir) {
        visit(path, &mut seen);
    }
    if let Some(folder) = crate::native_page::watched(dir) {
        visit(folder, &mut seen);
    }
    seen
}

fn visit(path: PathBuf, seen: &mut Snapshot) {
    let Ok(metadata) = std::fs::symlink_metadata(&path) else { return };
    if metadata.is_dir() {
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten().filter(|entry| !crate::native_page::is_made_by_nsh(&entry.path())) {
                visit(entry.path(), seen);
            }
        }
    } else {
        seen.insert(path, (metadata.len(), metadata.modified().ok(), metadata.created().ok()));
    }
}

enum Outcome {
    Built(PathBuf),
    Failed { id: String, said: String },
}

fn words(outcome: &Outcome, note: &Path) -> std::io::Result<[OsString; 2]> {
    Ok(match outcome {
        Outcome::Built(folder) => ["--dev-plugin".into(), std::path::absolute(folder)?.into_os_string()],
        Outcome::Failed { id, said } => {
            let mut file = std::fs::File::create_new(note)?;
            if let Err(error) = write!(file, "{id}\n{said}") {
                drop(file);
                let _ = std::fs::remove_file(note);
                return Err(error);
            }
            ["--dev-failed".into(), note.as_os_str().to_owned()]
        }
    })
}

fn program(app: &Path) -> PathBuf {
    let programs = app.join("Contents").join("MacOS");
    let inside = ["fuyu", "fuyu-next"].map(|name| programs.join(name));
    inside.into_iter().find(|program| program.is_file()).unwrap_or_else(|| app.to_owned())
}

#[derive(Default)]
struct Delivery {
    children: Vec<Child>,
    notes: Vec<PathBuf>,
}

impl Delivery {
    fn hand_over(&mut self, app: &Path, outcome: &Outcome) -> std::io::Result<()> {
        let name = format!("fuyu-dev-{}-{}.txt", std::process::id(), self.notes.len());
        let note = std::env::temp_dir().join(name);
        let args = words(outcome, &note)?;
        if matches!(outcome, Outcome::Failed { .. }) {
            self.notes.push(note);
        }
        let child = Command::new(program(app)).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
        self.children.push(child);
        Ok(())
    }

    fn reap(&mut self) {
        self.children.retain_mut(|child| matches!(child.try_wait(), Ok(None)));
    }
}

impl Drop for Delivery {
    fn drop(&mut self) {
        self.reap();
        for path in &self.notes {
            if let Err(error) = std::fs::remove_file(path) {
                eprintln!("清理失败 / could not remove {}: {error}", path.display());
            }
        }
    }
}

fn explanation(summary: &str, said: &str) -> String {
    let error = if said.trim().is_empty() { summary } else { said.trim() };
    let hint = if error.contains("wasm32-wasip1") && error.contains("can't find crate") {
        "请安装编译目标 / install the target: rustup target add wasm32-wasip1"
    } else {
        "修正上面的错误后保存文件 / fix the error above and save"
    };
    format!("{error}\n{hint}。仍在监听 / still watching")
}

fn trial_native_page_note(manifest: &fuyu_api::Manifest) -> Option<&'static str> {
    if !manifest.id.starts_with("@fuyu/") && manifest.native_page_window().is_some() {
        Some("提醒 / notice: 原生页面仍在试用，当前用开发者模式可以预览；打包成 .fuyu 安装或上架后会退回画插件的 view，请同步写好该窗口的 view / native_page is on trial: it previews here in developer mode, while installed .fuyu packages fall back to your view")
    } else {
        None
    }
}

fn once(options: &Options, app: Option<&Path>, last_id: &mut Option<String>, noted_native_page: &mut bool) -> Option<Outcome> {
    let mut said = String::new();
    let cargo = options.dir.join("Cargo.toml");
    let result = if cargo.is_file() || options.dir.join("plugin.toml").is_file() || crate::node::selected(&options.dir) {
        attempt(options, Some(&mut said))
    } else {
        Err(Failed(format!("请补上插件清单 / missing manifest: {}", cargo.display())))
    };
    match result {
        Ok(done) => {
            println!("{done}");
            if let Ok(text) = std::fs::read_to_string(done.folder.join("plugin.toml"))
                && let Ok(manifest) = toml::from_str::<fuyu_api::Manifest>(&text)
            {
                if !*noted_native_page && let Some(note) = trial_native_page_note(&manifest) {
                    eprintln!("{note}");
                    *noted_native_page = true;
                }
                if app.is_some() {
                    *last_id = Some(manifest.id);
                }
            }
            Some(Outcome::Built(done.folder))
        }
        Err(failed) => {
            if STOP.load(Ordering::Relaxed) {
                return None;
            }
            let message = explanation(&failed.0, &said);
            if said.is_empty() {
                eprintln!("{message}");
            } else {
                eprintln!("{failed}\n{}", message.lines().last().unwrap_or_default());
            }
            app?;
            let id = id_of(options).or_else(|| last_id.clone())?;
            *last_id = Some(id.clone());
            Some(Outcome::Failed { id, said: message })
        }
    }
}

#[derive(Default)]
struct Watcher(Option<Snapshot>);

impl Watcher {
    fn changed(&mut self, dir: &Path) -> bool {
        let now = snapshot(dir);
        if self.0.as_ref() == Some(&now) {
            return false;
        }
        self.0 = Some(now);
        true
    }
}

pub fn dev(options: &Options, app: Option<&Path>) -> Result<(), Failed> {
    STOP.store(false, Ordering::Relaxed);
    #[cfg(unix)]
    let _guard = unix::install()?;
    #[cfg(windows)]
    let _guard = win::install()?;
    if app.is_none() {
        println!("没说主程序在哪，只重编不换上 / no app given, building only: --app <主程序 exe> 或环境变量 FUYU_APP");
    }
    let mut delivery = Delivery::default();
    let mut last_id = None;
    let mut noted_native_page = false;
    let mut watcher = Watcher::default();
    while !STOP.load(Ordering::Relaxed) {
        delivery.reap();
        if watcher.changed(&options.dir)
            && let Some(outcome) = once(options, app, &mut last_id, &mut noted_native_page)
            && let Some(app) = app
            && !STOP.load(Ordering::Relaxed)
            && let Err(error) = delivery.hand_over(app, &outcome)
        {
            eprintln!("没能告诉主程序 / could not tell the app at {}: {error}", app.display());
        }
        if !STOP.load(Ordering::Relaxed) {
            std::thread::sleep(LOOK_EVERY);
        }
    }
    Ok(())
}
