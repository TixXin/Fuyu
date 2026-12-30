use std::{path::PathBuf, sync::{Weak, atomic::AtomicUsize}};

use app_kernel::{Kernel, PluginStates};
use app_shell_core::{settings::{IslandSettings, Language, LookSettings}, tray::TraySettings};
use app_shell_settings::{
    Act, DesktopSave, Doing, Facts, Offer, Proxy, Reopen, Reporting, Searching, Source, Step, Tell, Watching,
};

use super::*;

pub(super) struct Store {
    saved: Saved,
    attempts: AtomicUsize,
    reads: AtomicUsize,
}

impl Store {
    pub(super) fn attach(rig: &Rig, saved: Saved, cx: &mut TestAppContext) -> Arc<Self> {
        let store = Arc::new(Self { saved, attempts: AtomicUsize::new(0), reads: AtomicUsize::new(0) });
        let eyes = Eyes {
            desks: Arc::new(|| vec![desk("main", 0, Seen::Open), desk("side", 1920, Seen::Open)]),
            cursor: Rc::new(|| None), menu: Rc::new(|_, _, _| {}), points: false,
        };
        cx.update(|cx| rig.bridge.keeps_desktop_from(eyes, store.clone(), cx));
        rig.send(News::Plugins, cx);
        rig.attach(cx);
        cx.update(|cx| rig.bridge.set_desktop(store.saved.clone(), cx));
        rig.flush(cx);
        rig.clear();
        store
    }

    pub(super) fn writes_and_reads(&self) -> (usize, usize) {
        (self.attempts.load(Ordering::SeqCst), self.reads.load(Ordering::SeqCst))
    }
}

impl Source for Store {
    fn desktop_before_cleanup(&self) -> (Saved, Option<String>) {
        (self.saved.clone(), None)
    }

    fn desktop(&self) -> (Saved, Option<String>) {
        self.reads.fetch_add(1, Ordering::SeqCst);
        (self.saved.clone(), None)
    }

    fn set_desktop_card_checked(
        &self, original: &Saved, proposed: &Saved, id: &str, _: &PluginStates, _: &Weak<Kernel>, _: &Weak<()>,
    ) -> Result<DesktopSave, String> {
        assert_eq!(original, &self.saved);
        let before = original.cards.get(id).unwrap();
        let after = proposed.cards.get(id).unwrap();
        assert_eq!(before.settings["city"], Setting::Text("B1".into()));
        assert_eq!(after.settings["city"], Setting::Text("B2".into()));
        assert_eq!(after.revision, before.revision + 1);
        self.attempts.fetch_add(1, Ordering::SeqCst);
        Err("写入失败".into())
    }

    fn set_desktop(&self, _: &Saved) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn island(&self) -> (IslandSettings, Option<String>) { unreachable!() }
    fn set_island(&self, _: &IslandSettings) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn look(&self) -> (LookSettings, Option<String>) { unreachable!() }
    fn set_look(&self, _: &LookSettings) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn tray(&self) -> (TraySettings, Option<String>) { unreachable!() }
    fn set_tray(&self, _: &TraySettings) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn tray_cards(&self) -> Vec<Offer> { unreachable!() }
    fn language(&self) -> (Language, Option<String>) { unreachable!() }
    fn set_language(&self, _: Language) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn proxy(&self) -> (Proxy, Option<String>) { unreachable!() }
    fn set_proxy(&self, _: &Proxy) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn set_proxy_password(&self, _: Option<&str>) -> Result<(), String> { unreachable!() }
    fn set_at_login(&self, _: bool) -> Result<(), String> { unreachable!() }
    fn open_permission(&self, _: &str) -> Result<(), String> { unreachable!() }
    fn watch_permissions(&self, _: Tell) -> Option<Watching> { unreachable!() }
    fn facts(&self) -> Facts { unreachable!() }
    fn set(&self, _: &str, _: &str, _: Option<Value>) -> Result<(), String> { unreachable!() }
    fn choose_deputy(&self, _: Option<&str>) -> Result<(), String> { unreachable!() }
    fn choose_hooks(&self, _: &str, _: &str) -> Result<(), String> { unreachable!() }
    fn set_key(&self, _: &str, _: &str, _: Option<&str>) -> Result<(), String> { unreachable!() }
    fn act(&self, _: &str, _: Act) -> Doing { unreachable!() }
    fn search(&self, _: Step) -> Searching { unreachable!() }
    fn report(&self, _: bool) -> Reporting { unreachable!() }
    fn copy_unrecorded(&self, _: &str) -> bool { unreachable!() }
    fn reopen(&self, _: Reopen) -> Result<(), String> { unreachable!() }
}
