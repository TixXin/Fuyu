use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
};

use super::*;

#[derive(Default)]
struct FakeBackendState {
    candidates: Vec<OsdWindowCandidate>,
    valid_windows: Vec<(isize, u32, String, String)>,
    hidden: Vec<HiddenOsdRecord>,
    restored: Vec<HiddenOsdRecord>,
    orphan_restores: usize,
}

#[derive(Clone, Default)]
struct FakeBackend(Rc<RefCell<FakeBackendState>>);

impl OsdBackend for FakeBackend {
    fn find_osd_windows(&self) -> Vec<OsdWindowCandidate> {
        self.0.borrow().candidates.clone()
    }

    fn hide_window(&self, record: &HiddenOsdRecord) -> bool {
        self.0.borrow_mut().hidden.push(record.clone());
        true
    }

    fn verify_window(&self, record: &HiddenOsdRecord) -> bool {
        self.0.borrow().valid_windows.iter().any(|(hwnd, pid, class, process)| {
            *hwnd == record.hwnd
                && *pid == record.pid
                && *class == record.class_name
                && process.eq_ignore_ascii_case(&record.process_name)
        })
    }

    fn restore_window(&self, record: &HiddenOsdRecord) {
        self.0.borrow_mut().restored.push(record.clone());
    }

    fn restore_orphaned_classic_children(&self) {
        self.0.borrow_mut().orphan_restores += 1;
    }
}

fn temp_state_path(label: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("fuyu-native-osd-{label}-{}-{n}.json", std::process::id()))
}

fn classic_candidate(hwnd: isize, pid: u32) -> OsdWindowCandidate {
    OsdWindowCandidate {
        hwnd,
        pid,
        process_name: r"C:\Windows\explorer.exe".to_string(),
        class_name: CLASSIC_OSD_CLASS.to_string(),
        title: String::new(),
        width: 312,
        height: 154,
        is_topmost: true,
        is_no_activate: true,
        is_tool_window: true,
        direct_ui_child: Some(hwnd + 1),
        has_xaml_bridge_child: false,
    }
}

fn xaml_candidate(hwnd: isize, pid: u32) -> OsdWindowCandidate {
    OsdWindowCandidate {
        hwnd,
        pid,
        process_name: r"C:\Windows\explorer.exe".to_string(),
        class_name: XAML_OSD_CLASS.to_string(),
        title: String::new(),
        width: 204,
        height: 52,
        is_topmost: true,
        is_no_activate: true,
        is_tool_window: true,
        direct_ui_child: None,
        has_xaml_bridge_child: true,
    }
}

#[test]
fn classifier_accepts_win10_classic_and_win11_xaml_osd_and_rejects_shell_popups() {
    assert_eq!(classify_osd_window(&classic_candidate(100, 42)), Some(OsdWindowKind::ClassicNativeHost));
    assert_eq!(classify_osd_window(&xaml_candidate(200, 42)), Some(OsdWindowKind::XamlExplorerIsland));

    let mut alt_tab = xaml_candidate(201, 42);
    alt_tab.title = "Task Switching".to_string();
    assert_eq!(classify_osd_window(&alt_tab), None);

    let mut start_menu = xaml_candidate(202, 42);
    start_menu.is_no_activate = false;
    assert_eq!(classify_osd_window(&start_menu), None);

    let mut large_overlay = xaml_candidate(203, 42);
    large_overlay.width = 960;
    large_overlay.height = 640;
    assert_eq!(classify_osd_window(&large_overlay), None);

    let mut third_party = classic_candidate(204, 42);
    third_party.process_name = r"C:\Program Files\Demo\app.exe".to_string();
    assert_eq!(classify_osd_window(&third_party), None);

    let mut no_direct_ui = classic_candidate(205, 42);
    no_direct_ui.direct_ui_child = None;
    assert_eq!(classify_osd_window(&no_direct_ui), None);

    let mut no_bridge = xaml_candidate(206, 42);
    no_bridge.has_xaml_bridge_child = false;
    assert_eq!(classify_osd_window(&no_bridge), None);
}

#[test]
fn turning_off_restores_hidden_osd_and_clears_state_file() {
    let path = temp_state_path("toggle-off");
    let backend = FakeBackend::default();
    let win10 = classic_candidate(1000, 77);
    let win11 = xaml_candidate(2000, 77);
    {
        let mut s = backend.0.borrow_mut();
        s.candidates = vec![win10.clone(), win11.clone()];
        s.valid_windows = vec![
            (1000, 77, CLASSIC_OSD_CLASS.to_string(), "explorer.exe".to_string()),
            (2000, 77, XAML_OSD_CLASS.to_string(), "explorer.exe".to_string()),
        ];
    }

    let mut controller = NativeOsdController::new(backend.clone(), Some(path.clone()));
    assert!(!controller.is_enabled());
    assert!(!controller.suppress_candidate(&win10));
    assert!(!path.exists());

    assert!(controller.set_enabled(true));
    assert!(!controller.set_enabled(true));
    assert!(path.exists());
    assert_eq!(backend.0.borrow().hidden.len(), 2);

    assert!(controller.set_enabled(false));
    assert!(!controller.is_enabled());
    assert!(!path.exists());
    assert_eq!(backend.0.borrow().restored.len(), 2);
    assert_eq!(backend.0.borrow().orphan_restores, 1);
}

#[test]
fn drop_guard_restores_hidden_windows_on_shutdown_or_unwind() {
    let path = temp_state_path("drop");
    let backend = FakeBackend::default();
    let win10 = classic_candidate(3000, 88);
    {
        let mut s = backend.0.borrow_mut();
        s.candidates = vec![win10];
        s.valid_windows = vec![(3000, 88, CLASSIC_OSD_CLASS.to_string(), "explorer.exe".to_string())];
    }

    {
        let mut controller = NativeOsdController::new(backend.clone(), Some(path.clone()));
        controller.set_enabled(true);
        assert!(path.exists());
    }

    assert!(!path.exists());
    assert_eq!(backend.0.borrow().restored.len(), 1);
    assert_eq!(backend.0.borrow().restored[0].hwnd, 3000);
    assert_eq!(backend.0.borrow().orphan_restores, 1);
}

#[test]
fn crash_recovery_verifies_hwnd_identity_and_ignores_recycled_windows() {
    let path = temp_state_path("crash-recovery");
    let valid_record = HiddenOsdRecord {
        hwnd: 4001,
        child_hwnd: Some(4002),
        kind: OsdWindowKind::ClassicNativeHost,
        class_name: CLASSIC_OSD_CLASS.to_string(),
        pid: 99,
        process_name: "explorer.exe".to_string(),
    };
    let recycled_record = HiddenOsdRecord {
        hwnd: 5001,
        child_hwnd: None,
        kind: OsdWindowKind::XamlExplorerIsland,
        class_name: XAML_OSD_CLASS.to_string(),
        pid: 99,
        process_name: "explorer.exe".to_string(),
    };
    let persisted = PersistedOsdState {
        active: true,
        records: vec![valid_record.clone(), recycled_record],
    };
    fs::write(&path, serde_json::to_vec(&persisted).unwrap()).unwrap();

    let backend = FakeBackend::default();
    backend.0.borrow_mut().valid_windows = vec![
        (4001, 99, CLASSIC_OSD_CLASS.to_string(), "explorer.exe".to_string()),
        (5001, 1234, "Notepad".to_string(), "notepad.exe".to_string()),
    ];

    let mut controller = NativeOsdController::new(backend.clone(), Some(path.clone()));
    let restored = controller.recover_from_disk();
    assert_eq!(restored, 1);
    assert!(!path.exists());
    assert_eq!(backend.0.borrow().restored, vec![valid_record]);
    assert_eq!(backend.0.borrow().orphan_restores, 1);
}

#[test]
fn corrupt_recovery_file_still_runs_orphan_restore_and_removes_file() {
    let path = temp_state_path("corrupt");
    fs::write(&path, b"{not valid json").unwrap();

    let backend = FakeBackend::default();
    let mut controller = NativeOsdController::new(backend.clone(), Some(path.clone()));
    assert_eq!(controller.recover_from_disk(), 0);
    assert!(!path.exists());
    assert_eq!(backend.0.borrow().orphan_restores, 1);
}

#[test]
fn startup_without_recovery_file_does_zero_win32_work() {
    let path = temp_state_path("absent");
    let backend = FakeBackend::default();
    let mut controller = NativeOsdController::new(backend.clone(), Some(path));
    assert_eq!(controller.recover_from_disk(), 0);
    assert_eq!(backend.0.borrow().orphan_restores, 0);
    assert!(backend.0.borrow().restored.is_empty());
}
