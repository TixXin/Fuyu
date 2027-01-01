mod data;
#[cfg(test)]
mod tests;

use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{Arc, Mutex, PoisonError, mpsc},
    time::{Duration, Instant},
};

use app_kernel::{Hears, Kernel, Launch, Launching, Limits, News, Options, Refusal, Runner};
use app_system_all as system;
use app_system_base::{
    blob::Blobs,
    confine::{Confine, USER_HOME},
    place::{DataDir, Places as FsPlaces},
    trace::silent,
};
use app_system_machine::secrets::{Secrets, System as SystemVault, Vault};
use serde_json::Value;

pub(crate) use self::data::{
    collect_protected_roots, has_fuyu_marker, validate_delete_target,
};
use self::data::{
    Cut, is_portable, is_strictly_inside, is_used_elsewhere, non_link_dir, non_link_file,
};
use crate::{
    autostart::Autostart,
    goodbye,
    places::{self, Located, Missing, Places},
    single::{self, Turn},
    start::Asks,
};

const TOTAL_BUDGET: Duration = Duration::from_secs(20);
const WAIT_FOR_MAIN: Duration = Duration::from_secs(5);
const LOG_ROTATE: u64 = 1 << 20;
const PROXY_OWNER: &str = "fuyu";
const PLUGIN_SECRETS_FILE: &str = "plugin-secrets.json";
const OSD_STATE_FILE: &str = "native-osd-state.json";

type Sink = Arc<dyn Fn(&str) + Send + Sync>;
type Forget = Box<dyn FnOnce(&str) -> io::Result<()> + Send>;

struct NoPlugins;

impl Runner for NoPlugins {
    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(async {
            Err(Refusal::Failed(
                "plugins are not started during uninstall cleanup".into(),
            ))
        })
    }
}

struct Notes {
    file: Mutex<Option<File>>,
    sink: Option<Sink>,
}

impl Notes {
    fn open(log_path: Option<&Path>, sink: Option<Sink>) -> Self {
        let file = log_path.and_then(|path| open_log(path).ok());
        Self {
            file: Mutex::new(file),
            sink,
        }
    }

    fn say(&self, text: &str) {
        log::info!("{text}");
        if let Some(sink) = &self.sink {
            sink(text);
        }
        let mut guard = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(file) = guard.as_mut() {
            let stamp = jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S%.3f");
            let line = format!("{stamp} {} INFO {text}\n", std::process::id());
            let _ = file.write_all(line.as_bytes());
            let _ = file.flush();
        }
    }

    fn is_kept(&self) -> bool {
        self.file.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }

    fn close(&self) {
        let mut guard = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(mut file) = guard.take() {
            let _ = file.flush();
        }
    }
}

fn open_log(path: &Path) -> io::Result<File> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    if fs::metadata(path).is_ok_and(|about| about.len() > LOG_ROTATE) {
        let _ = fs::rename(path, path.with_extension("old.log"));
    }
    OpenOptions::new().create(true).append(true).open(path)
}

pub(crate) struct Environment {
    pub located: Result<Located, Missing>,
    pub beside: Option<PathBuf>,
    pub protected: Vec<PathBuf>,
    pub delete_data: bool,
    pub deadline: Instant,
    pub wait_for_main: Duration,
    pub confine: Confine,
    pub account: PathBuf,
    pub recover_osd: bool,
    pub password_space: String,
    pub vault: Option<Arc<dyn Vault>>,
    pub clean_autostart: Box<dyn FnOnce() -> io::Result<()> + Send>,
    pub forget_toast: Forget,
    pub toast_id: String,
    pub sink: Option<Sink>,
}

pub fn run(begun: Instant, delete_data: bool) -> ExitCode {
    let deadline = begun + TOTAL_BUDGET;
    let (done_tx, done_rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("parting".into())
        .spawn(move || {
            run_system(delete_data, deadline);
            let _ = done_tx.send(());
        });
    match spawned {
        Ok(_) => {
            let wait = deadline.saturating_duration_since(Instant::now());
            if done_rx.recv_timeout(wait).is_err() {
                goodbye::end();
            }
        }
        Err(_) => run_system(delete_data, deadline),
    }
    ExitCode::SUCCESS
}

fn run_system(delete_data: bool, deadline: Instant) {
    if cfg!(debug_assertions) && !debug_env_is_isolated() {
        return;
    }
    let program = std::env::current_exe().ok();
    let beside = program.as_deref().and_then(Path::parent).map(Path::to_path_buf);
    let located = Places::locate(|name| std::env::var_os(name), beside.as_deref());
    let protected = collect_protected_roots(|name| std::env::var_os(name), beside.as_deref());
    let env = Environment {
        located,
        beside,
        protected,
        delete_data,
        deadline,
        wait_for_main: WAIT_FOR_MAIN,
        confine: Confine::here(),
        account: std::env::temp_dir().join(format!("{}-uninstall.log", places::NAME)),
        recover_osd: true,
        password_space: places::passwords(),
        vault: Some(Arc::new(SystemVault)),
        clean_autostart: Box::new(|| Autostart::system().and_then(|auto| auto.set(false).map(drop))),
        forget_toast: Box::new(app_shell_native::forget_toast_identity),
        toast_id: places::NAME.to_owned(),
        sink: None,
    };
    execute(env);
    #[cfg(windows)]
    crate::page_program::win::take_down_all();
    #[cfg(windows)]
    if places::TAKES_OVER && !places::BESIDE_THE_INSTALLED {
        crate::register::forget_this_program();
    }
}

fn debug_env_is_isolated() -> bool {
    let temp = std::env::temp_dir();
    let Some(user_home) = std::env::var_os(USER_HOME).map(PathBuf::from) else {
        return false;
    };
    if !user_home.is_absolute() || !is_strictly_inside(&temp, &user_home) {
        return false;
    }
    for key in ["CLAUDE_CONFIG_DIR", "CODEX_HOME"] {
        if let Some(val) = std::env::var_os(key).filter(|v| !v.is_empty()) {
            let dir = PathBuf::from(val);
            if !dir.is_absolute() || !is_strictly_inside(&temp, &dir) {
                return false;
            }
        }
    }
    true
}

pub(crate) fn execute(env: Environment) {
    let Environment {
        located,
        beside,
        protected,
        delete_data,
        deadline,
        wait_for_main,
        confine,
        account,
        recover_osd,
        password_space,
        vault,
        clean_autostart,
        forget_toast,
        toast_id,
        sink,
    } = env;

    let resolved = match located {
        Ok(located) => Some(located),
        Err(missing) => {
            let notes = Notes::open(None, sink.clone());
            notes.say(&format!("data folder was not resolved: {missing:?}"));
            None
        }
    };

    let had_marker = resolved
        .as_ref()
        .is_some_and(|loc| has_fuyu_marker(&loc.places.data));
    let log_path = resolved
        .as_ref()
        .filter(|_| had_marker)
        .map(|loc| loc.places.log());
    let notes = Arc::new(Notes::open(log_path.as_deref(), sink));

    let mut turn = None;
    let mut keep_ledger = false;
    let mut roster_plugins = Vec::new();

    if let Some(loc) = &resolved
        && had_marker
    {
        let wait = wait_for_main.min(deadline.saturating_duration_since(Instant::now()));
        turn = acquire_turn(&loc.places, wait, &notes);
        if deadline > Instant::now() {
            let outcome = put_back_debts(
                &loc.places,
                deadline,
                confine,
                recover_osd,
                Arc::clone(&notes),
            );
            keep_ledger = outcome.keep_ledger;
            roster_plugins = outcome.roster_plugins;
        } else {
            notes.say("time budget expired before hooks could be put back");
            keep_ledger = loc.places.engine().join("undo.json").exists()
                || loc.places.engine().join("undo.last.json").exists();
        }
    }

    if deadline > Instant::now()
        && let Err(error) = clean_autostart()
    {
        notes.say(&format!("autostart could not be removed: {error}"));
    }

    if deadline > Instant::now()
        && let Err(error) = forget_toast(&toast_id)
    {
        notes.say(&format!("toast identity could not be removed: {error}"));
    }

    if !delete_data {
        notes.close();
        return;
    }

    let Some(loc) = resolved else {
        notes.close();
        return;
    };

    if is_portable(loc.source, beside.as_deref()) {
        notes.say("portable mode does not delete data or credentials on uninstall");
        notes.close();
        return;
    }

    let refused = validate_delete_target(
        &loc.places.data,
        loc.source,
        beside.as_deref(),
        &protected,
        had_marker,
    );
    let is_ours_alone = turn.take().is_some();
    let refused = match refused {
        Err(reason) => Some(reason),
        Ok(()) if !is_ours_alone => Some("Fuyu is still running".to_owned()),
        Ok(()) if is_used_elsewhere(&loc.places.data) => Some("another computer uses it".to_owned()),
        Ok(()) if deadline <= Instant::now() => Some("the time is up".to_owned()),
        Ok(()) => None,
    };
    if let Some(reason) = refused {
        notes.say(&format!("the data and the passwords stay: {reason}"));
        notes.close();
        return;
    }

    let _ = fs::remove_file(&account);
    let record = Notes::open(Some(&account), notes.sink.clone());
    if !record.is_kept() {
        notes.say("the data and the passwords stay: the list of what goes could not be written");
        notes.close();
        return;
    }

    if let Some(vault) = vault {
        purge_secrets(&loc.places, &password_space, vault, &roster_plugins, &notes);
    }
    notes.close();

    let cut = Cut::of(&loc.places, keep_ledger);
    for line in cut.account(&loc.places.data) {
        record.say(&line);
    }
    for error in cut.make() {
        record.say(&format!("could not delete {error}"));
    }
    record.close();
}

fn acquire_turn(places: &Places, wait: Duration, notes: &Notes) -> Option<File> {
    match single::take_turn(places, None, Duration::ZERO) {
        Ok(Turn::Mine(file)) => return Some(file),
        Ok(Turn::Handed | Turn::Taken) => {}
        Err(error) => {
            notes.say(&format!(
                "could not check single-instance lock at {}: {error}",
                places.data.display()
            ));
            return None;
        }
    }
    let started = Instant::now();
    let quit = Asks {
        quit: true,
        ..Asks::default()
    };
    match single::take_turn(places, Some(&quit), wait) {
        Ok(Turn::Mine(file)) => return Some(file),
        Ok(Turn::Handed) => notes.say("asked the running Fuyu to close"),
        Ok(Turn::Taken) => {
            notes.say("the running Fuyu did not answer in time; continuing cleanup");
            return None;
        }
        Err(error) => {
            notes.say(&format!("could not ask the running Fuyu to close: {error}"));
        }
    }
    let remaining = wait.saturating_sub(started.elapsed());
    match single::take_turn(places, None, remaining) {
        Ok(Turn::Mine(file)) => Some(file),
        Ok(Turn::Handed | Turn::Taken) => {
            notes.say("the running Fuyu did not release the lock in time; continuing cleanup");
            None
        }
        Err(error) => {
            notes.say(&format!("could not wait for single-instance lock: {error}"));
            None
        }
    }
}

struct UndoOutcome {
    keep_ledger: bool,
    roster_plugins: Vec<String>,
}

fn put_back_debts(
    places: &Places,
    deadline: Instant,
    confine: Confine,
    recover_osd: bool,
    notes: Arc<Notes>,
) -> UndoOutcome {
    let home = places.engine();
    if !non_link_dir(&home) {
        return UndoOutcome {
            keep_ledger: false,
            roster_plugins: Vec::new(),
        };
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("parting-undo")
        .enable_time()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            notes.say(&format!("tokio runtime could not start for undo: {error}"));
            return UndoOutcome {
                keep_ledger: true,
                roster_plugins: Vec::new(),
            };
        }
    };
    let tells_notes = Arc::clone(&notes);
    let kernel = Kernel::new(Options {
        home: home.clone(),
        runner: Arc::new(NoPlugins),
        tells: Arc::new(move |news| match news {
            News::Trouble { plugin, detail } => {
                tells_notes.say(&format!(
                    "undo trouble ({}): {detail}",
                    plugin.as_deref().unwrap_or("kernel")
                ));
            }
            News::Log { plugin, line } => {
                tells_notes.say(&format!("undo ({plugin}): {line}"));
            }
            _ => {}
        }),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: runtime.handle().clone(),
    });

    let roster_plugins: Vec<String> = kernel
        .plugins()
        .into_iter()
        .map(|plugin| plugin.id.to_string())
        .collect();

    if recover_osd
        && non_link_file(&home.join("data").join(OSD_STATE_FILE))
        && let Err(error) = system::integration(&kernel, home.join("data"))
    {
        notes.say(&format!("system flyouts could not be restored: {error}"));
    }

    let ledger = kernel.ledger();
    if !ledger.is_whole() {
        notes.say("undo.json was not read whole; leaving user files and ledger untouched");
        drop(kernel);
        runtime.shutdown_background();
        return UndoOutcome {
            keep_ledger: true,
            roster_plugins,
        };
    }

    if ledger.left() == 0 {
        drop(kernel);
        runtime.shutdown_background();
        return UndoOutcome {
            keep_ledger: false,
            roster_plugins,
        };
    }

    let root = home.join("data");
    let data_dir: DataDir = Arc::new(move |plugin: &str| root.join(plugin));
    let blobs = Blobs::new(
        home.join("blobs"),
        FsPlaces::new(data_dir.clone(), silent()),
    );
    let reach = FsPlaces::new(data_dir, silent()).confined(confine);
    if let Err(error) = system::fs_within(&kernel, reach, blobs) {
        notes.say(&format!("fs could not be registered for undo: {error}"));
        drop(kernel);
        runtime.shutdown_background();
        return UndoOutcome {
            keep_ledger: true,
            roster_plugins,
        };
    }

    let remaining = deadline.saturating_duration_since(Instant::now());
    let finished = runtime.block_on(async {
        tokio::time::timeout(remaining, kernel.put_everything_back()).await
    });
    if finished.is_err() {
        notes.say("putting hooks back timed out");
    }
    let left = ledger.left();
    if left > 0 {
        notes.say(&format!(
            "{left} undo entries could not be put back and stay in undo.json"
        ));
    }
    drop(kernel);
    runtime.shutdown_background();
    UndoOutcome {
        keep_ledger: left > 0 || finished.is_err(),
        roster_plugins,
    }
}

fn purge_secrets(
    places: &Places,
    space: &str,
    vault: Arc<dyn Vault>,
    roster_plugins: &[String],
    notes: &Notes,
) {
    if space.is_empty() || !space.ends_with('.') {
        notes.say("refusing to purge secrets with an invalid password space");
        return;
    }
    let engine = places.engine();
    let mut owners = BTreeSet::new();
    owners.insert(PROXY_OWNER.to_owned());
    for plugin in roster_plugins {
        owners.insert(plugin.clone());
    }
    let index_path = engine.join(PLUGIN_SECRETS_FILE);
    if non_link_file(&index_path)
        && let Ok(text) = fs::read_to_string(&index_path)
        && let Ok(Value::Object(map)) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
    {
        for plugin in map.keys() {
            owners.insert(plugin.clone());
        }
    }
    let secrets = Secrets::new(vault, &engine, space, silent());
    for owner in owners {
        if let Err(error) = secrets.purge(&owner) {
            notes.say(&format!(
                "secrets of {owner} could not be removed: {}",
                error.message
            ));
        }
    }
}
