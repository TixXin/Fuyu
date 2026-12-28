use std::{
    path::PathBuf,
    sync::{Arc, Mutex, atomic::{AtomicUsize, Ordering}, mpsc},
    time::Duration,
};

use app_kernel::Preferences;
use app_shell_core::{
    desktop::settings::Saved,
    settings::{IslandSettings, Language, LookSettings},
    tray::TraySettings,
};
use app_shell_settings::{
    Act, AtLogin, Desk, Doing, Facts, GeneralSave, Offer, Place, Proxy, Reopen, Reporting,
    SaveIssues, Searching, Source, Step, Tell, Trouble, Watching,
};
use futures::channel::oneshot;

pub struct Sample {
    pub desk: Arc<Desk>,
    stored: Preferences,
    responses: Mutex<mpsc::Receiver<bool>>,
    pub answer: mpsc::Sender<bool>,
    requests: [AtomicUsize; 4],
    written: Arc<AtomicUsize>,
    reads: [AtomicUsize; 4],
    pub strict: bool,
    pub login: Mutex<Option<AtLogin>>,
    stop: Mutex<Option<Stop>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Facts,
    Tray,
    Confirm,
}

struct Stop {
    stage: Stage,
    reached: oneshot::Sender<()>,
    resume: mpsc::Receiver<()>,
}

impl Sample {
    pub fn new(kept: Preferences) -> Self {
        let (answer, receive) = mpsc::channel();
        let written = Arc::new(AtomicUsize::new(0));
        let count = written.clone();
        kept.on_change(move |key| {
            if matches!(key, "language" | "island_off") {
                count.fetch_add(1, Ordering::SeqCst);
            }
        });
        Self {
            desk: Arc::new(Desk::new(kept.clone())),
            stored: kept,
            responses: Mutex::new(receive),
            answer,
            requests: Default::default(),
            written,
            reads: Default::default(),
            strict: true,
            login: Mutex::new(Some(AtLogin::Off)),
            stop: Mutex::default(),
        }
    }

    pub fn record(&self, step: &str) {
        let counts = self.requests.each_ref().map(|counter| counter.load(Ordering::SeqCst));
        let shown = self.save_issues().unwrap().view();
        let list: Vec<_> = shown.entries.iter().map(|entry| {
            (entry.id.window(), entry.id.number(), &entry.target, entry.outcome)
        }).collect();
        let reads = self.reads.each_ref().map(|counter| counter.load(Ordering::SeqCst));
        let raw = |key| self.stored.get::<serde_json::Value>(key).unwrap();
        println!("{step} | 请求 [语言, 显隐, 登录, 旧窗] {counts:?} | 写入 {} | 来源调用 [语言, 显隐, 资料, 核对入口] {reads:?} | 语言 {:?} 隐藏 {:?} | 清单 #{} {list:?}",
            self.written.load(Ordering::SeqCst), raw("language"), raw("island_off"), shown.revision);
    }

    fn accept(&self, field: usize) -> bool {
        self.requests[field].fetch_add(1, Ordering::SeqCst);
        self.responses.lock().unwrap().recv_timeout(Duration::from_secs(15)).unwrap_or(false)
    }

    pub fn pause(&self, stage: Stage) -> (oneshot::Receiver<()>, mpsc::Sender<()>) {
        let (reached, wait) = oneshot::channel();
        let (send, resume) = mpsc::channel();
        *self.stop.lock().unwrap() = Some(Stop { stage, reached, resume });
        (wait, send)
    }

    fn signal(&self, stage: Stage) {
        let stop = self.stop.lock().unwrap().take_if(|stop| stop.stage == stage);
        if let Some(stop) = stop {
            let _ = stop.reached.send(());
            let _ = stop.resume.recv();
        }
    }
}

pub struct Login(pub std::sync::Weak<Sample>);

impl app_shell_settings::LoginItem for Login {
    fn now(&self) -> Option<AtLogin> {
        let source = self.0.upgrade()?;
        source.reads[2].fetch_add(1, Ordering::SeqCst);
        source.signal(Stage::Facts);
        Some(AtLogin::Off)
    }

    fn set(&self, _: bool) -> Result<(), String> {
        Err(String::new())
    }
}

impl Source for Sample {
    fn save_issues(&self) -> Option<SaveIssues> {
        self.desk.save_issues()
    }

    fn review_desk(&self) -> Option<&Desk> {
        self.reads[3].fetch_add(1, Ordering::SeqCst);
        self.signal(Stage::Confirm);
        self.strict.then_some(&self.desk)
    }

    fn language(&self) -> (Language, Option<String>) {
        self.reads[0].fetch_add(1, Ordering::SeqCst);
        self.desk.language()
    }

    fn set_language(&self, language: Language) -> Result<Option<PathBuf>, String> {
        self.requests[3].fetch_add(1, Ordering::SeqCst);
        self.desk.set_language(language)
    }

    fn set_language_from(&self, original: Language, proposed: Language) -> GeneralSave<Language> {
        if !self.accept(0) {
            return GeneralSave::Failed(Some(self.language().0));
        }
        self.desk.set_language_from(original, proposed)
    }

    fn island_off(&self) -> bool {
        self.reads[1].fetch_add(1, Ordering::SeqCst);
        self.desk.island_off()
    }

    fn set_island_shown_from(&self, original: bool, proposed: bool) -> GeneralSave<bool> {
        if !self.accept(1) {
            return GeneralSave::Failed(Some(!self.island_off()));
        }
        self.desk.set_island_shown_from(original, proposed)
    }

    fn facts(&self) -> Facts {
        self.reads[2].fetch_add(1, Ordering::SeqCst);
        self.signal(Stage::Facts);
        Facts {
            at_login: *self.login.lock().unwrap(),
            trouble: Trouble { is_running: true, ..Trouble::default() },
            ..Facts::default()
        }
    }

    fn set_at_login(&self, _: bool) -> Result<(), String> {
        self.requests[2].fetch_add(1, Ordering::SeqCst);
        Err(String::new())
    }

    fn island(&self) -> (IslandSettings, Option<String>) { Default::default() }
    fn look(&self) -> (LookSettings, Option<String>) { Default::default() }
    fn desktop(&self) -> (Saved, Option<String>) { Default::default() }
    fn tray(&self) -> (TraySettings, Option<String>) {
        self.signal(Stage::Tray);
        Default::default()
    }
    fn tray_cards(&self) -> Vec<Offer> { Vec::new() }
    fn proxy(&self) -> (Proxy, Option<String>) { Default::default() }
    fn set_island(&self, _: &IslandSettings) -> Result<Option<PathBuf>, String> { Err(String::new()) }
    fn set_look(&self, _: &LookSettings) -> Result<Option<PathBuf>, String> { Err(String::new()) }
    fn set_desktop(&self, _: &Saved) -> Result<Option<PathBuf>, String> { Err(String::new()) }
    fn set_tray(&self, _: &TraySettings) -> Result<Option<PathBuf>, String> { Err(String::new()) }
    fn set_proxy(&self, _: &Proxy) -> Result<Option<PathBuf>, String> { Err(String::new()) }
    fn set_proxy_password(&self, _: Option<&str>) -> Result<(), String> { Err(String::new()) }
    fn open_permission(&self, _: &str) -> Result<(), String> { Err(String::new()) }
    fn watch_permissions(&self, _: Tell) -> Option<Watching> { None }
    fn place(&self) -> Option<Place> { None }
    fn set_place(&self, _: Place) {}
    fn set(&self, _: &str, _: &str, _: Option<serde_json::Value>) -> Result<(), String> { Err(String::new()) }
    fn choose_deputy(&self, _: Option<&str>) -> Result<(), String> { Err(String::new()) }
    fn choose_hooks(&self, _: &str, _: &str) -> Result<(), String> { Err(String::new()) }
    fn set_key(&self, _: &str, _: &str, _: Option<&str>) -> Result<(), String> { Err(String::new()) }
    fn act(&self, _: &str, _: Act) -> Doing { Box::pin(async { Err(String::new()) }) }
    fn search(&self, step: Step) -> Searching { self.desk.search(step) }
    fn report(&self, touched: bool) -> Reporting { self.desk.report(touched) }
    fn copy_unrecorded(&self, _: &str) -> bool { false }
    fn reopen(&self, _: Reopen) -> Result<(), String> { Err(String::new()) }
}
