use std::{
    path::PathBuf,
    sync::{Mutex, atomic::{AtomicUsize, Ordering}, mpsc},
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

pub struct Sample {
    desk: Desk,
    responses: Mutex<mpsc::Receiver<bool>>,
    pub answer: mpsc::Sender<bool>,
    requests: [AtomicUsize; 4],
    written: AtomicUsize,
}

impl Sample {
    pub fn new(kept: Preferences) -> Self {
        let (answer, receive) = mpsc::channel();
        Self {
            desk: Desk::new(kept),
            responses: Mutex::new(receive),
            answer,
            requests: Default::default(),
            written: AtomicUsize::default(),
        }
    }

    pub fn record(&self, step: &str) {
        let counts = self.requests.each_ref().map(|counter| counter.load(Ordering::SeqCst));
        let shown = self.save_issues().unwrap().view();
        let list: Vec<_> = shown.entries.iter().map(|entry| {
            (entry.id.window(), entry.id.number(), &entry.target, entry.outcome)
        }).collect();
        println!("{step} | 请求累计 [语言, 显隐, 登录, 旧窗] {counts:?} | 写入 {} | 语言 {:?} | {list:?}",
            self.written.load(Ordering::SeqCst), self.language().0);
    }

    fn accept(&self, field: usize) -> bool {
        self.requests[field].fetch_add(1, Ordering::SeqCst);
        self.responses.lock().unwrap().recv_timeout(Duration::from_secs(15)).unwrap_or(false)
    }

    fn count(&self) {
        self.written.fetch_add(1, Ordering::SeqCst);
    }
}

impl Source for Sample {
    fn save_issues(&self) -> Option<SaveIssues> {
        self.desk.save_issues()
    }

    fn language(&self) -> (Language, Option<String>) {
        self.desk.language()
    }

    fn set_language(&self, language: Language) -> Result<Option<PathBuf>, String> {
        self.requests[3].fetch_add(1, Ordering::SeqCst);
        let saved = self.desk.set_language(language)?;
        self.count();
        Ok(saved)
    }

    fn set_language_from(&self, original: Language, proposed: Language) -> GeneralSave<Language> {
        if !self.accept(0) {
            return GeneralSave::Failed(Some(self.language().0));
        }
        let result = self.desk.set_language_from(original, proposed);
        if result == GeneralSave::Saved {
            self.count();
        }
        result
    }

    fn island_off(&self) -> bool {
        self.desk.island_off()
    }

    fn set_island_shown_from(&self, original: bool, proposed: bool) -> GeneralSave<bool> {
        if !self.accept(1) {
            return GeneralSave::Failed(Some(!self.island_off()));
        }
        let result = self.desk.set_island_shown_from(original, proposed);
        if result == GeneralSave::Saved {
            self.count();
        }
        result
    }

    fn facts(&self) -> Facts {
        Facts {
            at_login: Some(AtLogin::Off),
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
    fn tray(&self) -> (TraySettings, Option<String>) { Default::default() }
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
