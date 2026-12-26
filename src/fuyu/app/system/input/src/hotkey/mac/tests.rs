use std::{
    collections::{HashSet, VecDeque},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use app_system_base::{Code as ErrorCode, Error, Result, main_thread::MainThread};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use objc2_app_kit::NSEventModifierFlags;

use super::{
    Accelerator, Backend, Keyboard, Layout, Press, RecordStep, System, record_step,
};

type KeyHandler = Arc<dyn Fn(u16, NSEventModifierFlags, bool) -> bool + Send + Sync>;

struct FakeState {
    layout: Layout,
    registered: HashSet<HotKey>,
    foreign: HashSet<HotKey>,
    layout_listener: Option<Arc<dyn Fn() + Send + Sync>>,
    key_handler: Option<KeyHandler>,
    monitor_live: Arc<AtomicBool>,
    removed_while_in_callback: bool,
    in_key_callback: bool,
    registrations: usize,
}

struct FakeBackend {
    state: Arc<Mutex<FakeState>>,
}

struct FakeMonitor {
    state: Arc<Mutex<FakeState>>,
    live: Arc<AtomicBool>,
}

impl Drop for FakeMonitor {
    fn drop(&mut self) {
        self.live.store(false, Ordering::SeqCst);
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.in_key_callback {
            guard.removed_while_in_callback = true;
        }
        guard.key_handler = None;
    }
}

impl FakeBackend {
    fn new(layout: Layout) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::new(Mutex::new(FakeState {
                layout,
                registered: HashSet::new(),
                foreign: HashSet::new(),
                layout_listener: None,
                key_handler: None,
                monitor_live: Arc::new(AtomicBool::new(false)),
                removed_while_in_callback: false,
                in_key_callback: false,
                registrations: 0,
            })),
        })
    }

    fn set_layout(&self, layout: Layout) {
        let listener = {
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            guard.layout = layout;
            guard.layout_listener.clone()
        };
        if let Some(listener) = listener {
            listener();
        }
    }

    fn registered(&self) -> HashSet<HotKey> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .registered
            .clone()
    }

    fn press_key(&self, key_code: u16, flags: NSEventModifierFlags) -> bool {
        let handler = {
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            guard.in_key_callback = true;
            guard.key_handler.clone()
        };
        let swallowed = handler.is_some_and(|handler| handler(key_code, flags, false));
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .in_key_callback = false;
        swallowed
    }
}

impl Backend for FakeBackend {
    fn current_layout(&self) -> Layout {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .layout
    }

    fn register(&self, hotkey: HotKey) -> Result<()> {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.foreign.contains(&hotkey) || !guard.registered.insert(hotkey) {
            return Err(Error::busy("that shortcut is already in use"));
        }
        guard.registrations += 1;
        Ok(())
    }

    fn unregister(&self, hotkey: HotKey) -> Result<()> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .registered
            .remove(&hotkey);
        Ok(())
    }

    fn watch_layout(&self, on_change: Arc<dyn Fn() + Send + Sync>) -> Option<Box<dyn Send>> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .layout_listener = Some(on_change);
        Some(Box::new(()))
    }

    fn watch_keys(&self, on_key: KeyHandler) -> Result<Box<dyn Send>> {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let live = Arc::new(AtomicBool::new(true));
        guard.monitor_live = Arc::clone(&live);
        guard.key_handler = Some(on_key);
        Ok(Box::new(FakeMonitor {
            state: Arc::clone(&self.state),
            live,
        }))
    }
}

#[derive(Default)]
struct ManualMain {
    queue: Mutex<VecDeque<Box<dyn FnOnce() + Send>>>,
}

impl ManualMain {
    fn handle(self: &Arc<Self>) -> MainThread {
        let this = Arc::clone(self);
        Arc::new(move |work| {
            this.queue
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push_back(work);
        })
    }

    fn drain_lifo(&self) -> usize {
        let mut ran = 0;
        loop {
            let next = self
                .queue
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_back();
            let Some(work) = next else {
                return ran;
            };
            work();
            ran += 1;
        }
    }

    fn drain(&self) -> usize {
        let mut ran = 0;
        loop {
            let next = self
                .queue
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front();
            let Some(work) = next else {
                return ran;
            };
            work();
            ran += 1;
        }
    }
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_ne_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_ne_bytes());
}

fn uchr_table(entries: &[(u16, u16)]) -> [u16; 128] {
    let mut table = [0xFFFFu16; 128];
    for &(mac_code, ch) in entries {
        table[usize::from(mac_code)] = ch;
    }
    table
}

fn build_uchr(tables: &[[u16; 128]; 4]) -> Vec<u8> {
    const HEADER_SIZE: u32 = 12 + 28;
    const MOD_TABLE_OFFSET: u32 = HEADER_SIZE;
    const MOD_TABLE_SIZE: u32 = 12;
    const CHAR_INDEX_OFFSET: u32 = MOD_TABLE_OFFSET + MOD_TABLE_SIZE;
    const CHAR_INDEX_SIZE: u32 = 8 + 4 * 4;
    const FIRST_TABLE_OFFSET: u32 = CHAR_INDEX_OFFSET + CHAR_INDEX_SIZE;

    let mut out = Vec::with_capacity(FIRST_TABLE_OFFSET as usize + 4 * 256);
    push_u16(&mut out, 0x1002);
    push_u16(&mut out, 0x0100);
    push_u32(&mut out, 0);
    push_u32(&mut out, 1);

    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, MOD_TABLE_OFFSET);
    push_u32(&mut out, CHAR_INDEX_OFFSET);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);

    push_u16(&mut out, 0x3001);
    push_u16(&mut out, 0);
    push_u32(&mut out, 4);
    out.extend_from_slice(&[0, 1, 2, 3]);

    push_u16(&mut out, 0x4001);
    push_u16(&mut out, 128);
    push_u32(&mut out, 4);
    for idx in 0..4u32 {
        push_u32(&mut out, FIRST_TABLE_OFFSET + idx * 256);
    }
    for table in tables {
        for &unit in table {
            push_u16(&mut out, unit);
        }
    }
    out
}

fn us_plain_entries() -> Vec<(u16, u16)> {
    let letters: [(u16, u8); 26] = [
        (0, b'a'),
        (11, b'b'),
        (8, b'c'),
        (2, b'd'),
        (14, b'e'),
        (3, b'f'),
        (5, b'g'),
        (4, b'h'),
        (34, b'i'),
        (38, b'j'),
        (40, b'k'),
        (37, b'l'),
        (46, b'm'),
        (45, b'n'),
        (31, b'o'),
        (35, b'p'),
        (12, b'q'),
        (15, b'r'),
        (1, b's'),
        (17, b't'),
        (32, b'u'),
        (9, b'v'),
        (13, b'w'),
        (7, b'x'),
        (16, b'y'),
        (6, b'z'),
    ];
    let digits: [(u16, u8); 10] = [
        (29, b'0'),
        (18, b'1'),
        (19, b'2'),
        (20, b'3'),
        (21, b'4'),
        (23, b'5'),
        (22, b'6'),
        (26, b'7'),
        (28, b'8'),
        (25, b'9'),
    ];
    letters
        .into_iter()
        .chain(digits)
        .map(|(code, byte)| (code, u16::from(byte)))
        .collect()
}

fn layout_from_tables(tables: &[[u16; 128]; 4]) -> Layout {
    let bytes = build_uchr(tables);
    unsafe { Layout::from_uchr(bytes.as_ptr().cast()) }
}

fn us_layout() -> Layout {
    let plain = uchr_table(&us_plain_entries());
    layout_from_tables(&[plain, plain, plain, plain])
}

fn german_layout() -> Layout {
    let mut entries = us_plain_entries();
    for (code, ch) in &mut entries {
        if *code == 16 {
            *ch = u16::from(b'z');
        } else if *code == 6 {
            *ch = u16::from(b'y');
        }
    }
    let plain = uchr_table(&entries);
    layout_from_tables(&[plain, plain, plain, plain])
}

fn french_layout() -> Layout {
    let mut plain_entries: Vec<(u16, u16)> = us_plain_entries()
        .into_iter()
        .filter(|(code, _)| ![29, 18, 19, 20, 21, 23, 22, 26, 28, 25, 46].contains(code))
        .map(|(code, ch)| match code {
            0 => (0, u16::from(b'q')),
            12 => (12, u16::from(b'a')),
            13 => (13, u16::from(b'z')),
            6 => (6, u16::from(b'w')),
            _ => (code, ch),
        })
        .collect();
    plain_entries.push((0x29, u16::from(b'm')));
    plain_entries.push((0x2E, u16::from(b',')));
    for &(code, sign) in &[
        (29, b'a'),
        (18, b'&'),
        (19, b'e'),
        (20, b'"'),
        (21, b'\''),
        (23, b'('),
        (22, b'-'),
        (26, b'e'),
        (28, b'_'),
        (25, b'c'),
    ] {
        let ch = if matches!(code, 29 | 19 | 26 | 25) {
            0x00E9
        } else {
            u16::from(sign)
        };
        plain_entries.push((code, ch));
    }
    let mut shift_entries = plain_entries.clone();
    for &(code, digit) in &[
        (29, b'0'),
        (18, b'1'),
        (19, b'2'),
        (20, b'3'),
        (21, b'4'),
        (23, b'5'),
        (22, b'6'),
        (26, b'7'),
        (28, b'8'),
        (25, b'9'),
    ] {
        shift_entries.retain(|(existing, _)| *existing != code);
        shift_entries.push((code, u16::from(digit)));
    }
    let plain = uchr_table(&plain_entries);
    let shift = uchr_table(&shift_entries);
    layout_from_tables(&[plain, plain, shift, shift])
}

fn dvorak_entries() -> Vec<(u16, u16)> {
    let letters: [(u16, u8); 26] = [
        (0, b'a'),
        (45, b'b'),
        (34, b'c'),
        (4, b'd'),
        (2, b'e'),
        (16, b'f'),
        (32, b'g'),
        (38, b'h'),
        (5, b'i'),
        (8, b'j'),
        (9, b'k'),
        (35, b'l'),
        (46, b'm'),
        (37, b'n'),
        (1, b'o'),
        (15, b'p'),
        (7, b'q'),
        (31, b'r'),
        (41, b's'),
        (40, b't'),
        (3, b'u'),
        (47, b'v'),
        (43, b'w'),
        (11, b'x'),
        (17, b'y'),
        (44, b'z'),
    ];
    let digits: [(u16, u8); 10] = [
        (29, b'0'),
        (18, b'1'),
        (19, b'2'),
        (20, b'3'),
        (21, b'4'),
        (23, b'5'),
        (22, b'6'),
        (26, b'7'),
        (28, b'8'),
        (25, b'9'),
    ];
    letters
        .into_iter()
        .chain(digits)
        .map(|(code, byte)| (code, u16::from(byte)))
        .collect()
}

fn dvorak_layout() -> Layout {
    let plain = uchr_table(&dvorak_entries());
    layout_from_tables(&[plain, plain, plain, plain])
}

fn dvorak_qwerty_cmd_layout() -> Layout {
    let plain = uchr_table(&dvorak_entries());
    let cmd = uchr_table(&us_plain_entries());
    layout_from_tables(&[plain, cmd, plain, cmd])
}

fn russian_layout() -> Layout {
    let plain = uchr_table(&[(0, 0x0444), (6, 0x044F), (16, 0x043D)]);
    let cmd = uchr_table(&us_plain_entries());
    layout_from_tables(&[plain, cmd, plain, cmd])
}

fn inline_main() -> MainThread {
    Arc::new(|work| work())
}

#[test]
fn shortcuts_supported_on_mac_convert_without_string_parsing() {
    let qwerty = Layout::qwerty();
    let cases = [
        (
            "Ctrl+Alt+F5",
            HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::F5),
        ),
        (
            "Shift+Win+V",
            HotKey::new(Some(Modifiers::SHIFT | Modifiers::META), Code::KeyV),
        ),
        ("F1", HotKey::new(None, Code::F1)),
        ("F20", HotKey::new(None, Code::F20)),
        ("PrintScreen", HotKey::new(None, Code::PrintScreen)),
        (
            "Ctrl+Space",
            HotKey::new(Some(Modifiers::CONTROL), Code::Space),
        ),
        (
            "Alt+Left",
            HotKey::new(Some(Modifiers::ALT), Code::ArrowLeft),
        ),
    ];
    for (text, expected) in cases {
        let parsed = Accelerator::parse(text).expect(text);
        assert_eq!(qwerty.to_hotkey(parsed), Some(expected), "{text}");
    }
    assert_eq!(
        qwerty.to_hotkey(Accelerator::ESCAPE),
        Some(HotKey::new(None, Code::Escape))
    );
}

#[test]
fn us_qwerty_matches_exact_positions_for_every_supported_key() {
    let us = us_layout();
    let letters = [
        ('A', Code::KeyA),
        ('B', Code::KeyB),
        ('C', Code::KeyC),
        ('D', Code::KeyD),
        ('E', Code::KeyE),
        ('F', Code::KeyF),
        ('G', Code::KeyG),
        ('H', Code::KeyH),
        ('I', Code::KeyI),
        ('J', Code::KeyJ),
        ('K', Code::KeyK),
        ('L', Code::KeyL),
        ('M', Code::KeyM),
        ('N', Code::KeyN),
        ('O', Code::KeyO),
        ('P', Code::KeyP),
        ('Q', Code::KeyQ),
        ('R', Code::KeyR),
        ('S', Code::KeyS),
        ('T', Code::KeyT),
        ('U', Code::KeyU),
        ('V', Code::KeyV),
        ('W', Code::KeyW),
        ('X', Code::KeyX),
        ('Y', Code::KeyY),
        ('Z', Code::KeyZ),
    ];
    for (letter, code) in letters {
        for (prefix, mods) in [
            ("Ctrl+Alt", Modifiers::CONTROL | Modifiers::ALT),
            ("Shift+Win", Modifiers::SHIFT | Modifiers::META),
        ] {
            let acc = Accelerator::parse(&format!("{prefix}+{letter}")).unwrap();
            assert_eq!(
                us.to_hotkey(acc),
                Some(HotKey::new(Some(mods), code)),
                "{prefix}+{letter}"
            );
        }
    }
    let digits = [
        ('0', Code::Digit0),
        ('1', Code::Digit1),
        ('2', Code::Digit2),
        ('3', Code::Digit3),
        ('4', Code::Digit4),
        ('5', Code::Digit5),
        ('6', Code::Digit6),
        ('7', Code::Digit7),
        ('8', Code::Digit8),
        ('9', Code::Digit9),
    ];
    for (digit, code) in digits {
        let acc = Accelerator::parse(&format!("Ctrl+Shift+{digit}")).unwrap();
        assert_eq!(
            us.to_hotkey(acc),
            Some(HotKey::new(
                Some(Modifiers::CONTROL | Modifiers::SHIFT),
                code
            )),
            "{digit}"
        );
    }
}

#[test]
fn keys_without_mac_scancodes_are_reported_unsupported() {
    let qwerty = Layout::qwerty();
    for text in ["Pause", "F21", "F24", "Ctrl+Pause", "Alt+F24"] {
        let parsed = Accelerator::parse(text).expect(text);
        assert_eq!(qwerty.to_hotkey(parsed), None, "{text}");
    }
    let system = System::new(Arc::new(|_| panic!("main thread must not be called")));
    for text in ["Pause", "F24"] {
        let parsed = Accelerator::parse(text).expect(text);
        let error = system.claim(parsed, false, Arc::new(|_| {})).err().unwrap();
        assert_eq!(error.code, ErrorCode::Unsupported, "{text}");
    }
}

#[test]
fn a_second_claim_is_refused_and_leaves_the_first_one_working() {
    let backend = FakeBackend::new(Layout::qwerty());
    let system = System::with_backend(inline_main(), Arc::clone(&backend), Duration::from_secs(1));
    let accelerator = Accelerator::parse("Ctrl+Alt+F5").unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let theirs = Arc::clone(&hits);
    let _first = system
        .claim(
            accelerator,
            false,
            Arc::new(move |_| {
                theirs.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .unwrap();
    let error = system
        .claim(accelerator, false, Arc::new(|_| {}))
        .err()
        .unwrap();
    assert_eq!(error.code, ErrorCode::Busy);
    let id = Layout::qwerty().to_hotkey(accelerator).unwrap().id();
    system.dispatch_event(id, Press::Down);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

#[test]
fn mac_key_recording_matches_the_contract_rules() {
    let qwerty = Layout::qwerty();
    assert_eq!(
        record_step(&qwerty, 53, NSEventModifierFlags::empty()),
        RecordStep::Cancel
    );
    assert_eq!(
        record_step(&qwerty, 0, NSEventModifierFlags::empty()),
        RecordStep::Ignore
    );
    assert_eq!(
        record_step(&qwerty, 0, NSEventModifierFlags::Shift),
        RecordStep::Ignore
    );
    assert_eq!(
        record_step(&qwerty, 55, NSEventModifierFlags::Command),
        RecordStep::Ignore
    );
    assert_eq!(
        record_step(&qwerty, 40, NSEventModifierFlags::Command),
        RecordStep::Recorded(Accelerator::parse("Win+K").unwrap())
    );
    assert_eq!(
        record_step(
            &qwerty,
            0,
            NSEventModifierFlags::Control | NSEventModifierFlags::Shift
        ),
        RecordStep::Recorded(Accelerator::parse("Ctrl+Shift+A").unwrap())
    );
    assert_eq!(
        record_step(&qwerty, 96, NSEventModifierFlags::empty()),
        RecordStep::Recorded(Accelerator::parse("F5").unwrap())
    );
    assert_eq!(
        record_step(&qwerty, 96, NSEventModifierFlags::Shift),
        RecordStep::Recorded(Accelerator::parse("Shift+F5").unwrap())
    );
    assert_eq!(
        record_step(&qwerty, 123, NSEventModifierFlags::Option),
        RecordStep::Recorded(Accelerator::parse("Alt+Left").unwrap())
    );
    assert_eq!(
        record_step(&qwerty, 70, NSEventModifierFlags::empty()),
        RecordStep::Ignore
    );
    assert_eq!(
        record_step(&qwerty, 70, NSEventModifierFlags::Command),
        RecordStep::Ignore
    );
}

#[test]
fn non_qwerty_layouts_map_characters_to_physical_positions() {
    let german = german_layout();
    let mods = Some(Modifiers::CONTROL | Modifiers::ALT);
    assert_eq!(
        german.to_hotkey(Accelerator::parse("Ctrl+Alt+Y").unwrap()),
        Some(HotKey::new(mods, Code::KeyZ))
    );
    assert_eq!(
        german.to_hotkey(Accelerator::parse("Ctrl+Alt+Z").unwrap()),
        Some(HotKey::new(mods, Code::KeyY))
    );
    assert_eq!(
        record_step(
            &german,
            0x06,
            NSEventModifierFlags::Control | NSEventModifierFlags::Option
        ),
        RecordStep::Recorded(Accelerator::parse("Ctrl+Alt+Y").unwrap())
    );

    let french = french_layout();
    assert_eq!(
        french.to_hotkey(Accelerator::parse("Ctrl+Alt+A").unwrap()),
        Some(HotKey::new(mods, Code::KeyQ))
    );
    assert_eq!(
        french.to_hotkey(Accelerator::parse("Ctrl+Alt+Q").unwrap()),
        Some(HotKey::new(mods, Code::KeyA))
    );
    assert_eq!(
        french.to_hotkey(Accelerator::parse("Ctrl+Alt+M").unwrap()),
        Some(HotKey::new(mods, Code::Semicolon))
    );
    assert_eq!(
        french.to_hotkey(Accelerator::parse("Ctrl+Shift+1").unwrap()),
        Some(HotKey::new(
            Some(Modifiers::CONTROL | Modifiers::SHIFT),
            Code::Digit1
        ))
    );
    assert_eq!(
        record_step(
            &french,
            0x29,
            NSEventModifierFlags::Control | NSEventModifierFlags::Option
        ),
        RecordStep::Recorded(Accelerator::parse("Ctrl+Alt+M").unwrap())
    );

    let dvorak = dvorak_layout();
    assert_eq!(
        dvorak.to_hotkey(Accelerator::parse("Ctrl+Alt+S").unwrap()),
        Some(HotKey::new(mods, Code::Semicolon))
    );
    assert_eq!(
        dvorak.to_hotkey(Accelerator::parse("Shift+Win+V").unwrap()),
        Some(HotKey::new(
            Some(Modifiers::SHIFT | Modifiers::META),
            Code::Period
        ))
    );

    let dvorak_cmd = dvorak_qwerty_cmd_layout();
    assert_eq!(
        dvorak_cmd.to_hotkey(Accelerator::parse("Ctrl+Alt+Y").unwrap()),
        Some(HotKey::new(mods, Code::KeyT))
    );
    assert_eq!(
        dvorak_cmd.to_hotkey(Accelerator::parse("Shift+Win+V").unwrap()),
        Some(HotKey::new(
            Some(Modifiers::SHIFT | Modifiers::META),
            Code::KeyV
        ))
    );

    let russian = russian_layout();
    assert_eq!(
        russian.to_hotkey(Accelerator::parse("Ctrl+Alt+Y").unwrap()),
        Some(HotKey::new(mods, Code::KeyY))
    );
}

#[test]
fn switching_layout_reregisters_swapped_keys_without_collision() {
    let german = german_layout();
    let us = us_layout();
    let backend = FakeBackend::new(german);
    let system = System::with_backend(inline_main(), Arc::clone(&backend), Duration::from_secs(1));

    let y_hits = Arc::new(AtomicUsize::new(0));
    let z_hits = Arc::new(AtomicUsize::new(0));
    let y_count = Arc::clone(&y_hits);
    let z_count = Arc::clone(&z_hits);
    let _y = system
        .claim(
            Accelerator::parse("Ctrl+Alt+Y").unwrap(),
            false,
            Arc::new(move |_| {
                y_count.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .unwrap();
    let _z = system
        .claim(
            Accelerator::parse("Ctrl+Alt+Z").unwrap(),
            false,
            Arc::new(move |_| {
                z_count.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .unwrap();

    let mods = Some(Modifiers::CONTROL | Modifiers::ALT);
    let key_z = HotKey::new(mods, Code::KeyZ);
    let key_y = HotKey::new(mods, Code::KeyY);
    assert_eq!(backend.registered(), HashSet::from([key_z, key_y]));
    system.dispatch_event(key_z.id(), Press::Down);
    assert_eq!(
        (y_hits.load(Ordering::SeqCst), z_hits.load(Ordering::SeqCst)),
        (1, 0)
    );

    backend.set_layout(us);
    assert_eq!(backend.registered(), HashSet::from([key_y, key_z]));
    system.dispatch_event(key_y.id(), Press::Down);
    assert_eq!(
        (y_hits.load(Ordering::SeqCst), z_hits.load(Ordering::SeqCst)),
        (2, 0)
    );
    system.dispatch_event(key_z.id(), Press::Down);
    assert_eq!(
        (y_hits.load(Ordering::SeqCst), z_hits.load(Ordering::SeqCst)),
        (2, 1)
    );

    backend.state.lock().unwrap().foreign.insert(key_z);
    backend.set_layout(german);
    assert_eq!(backend.registered(), HashSet::from([key_y]));
    backend.state.lock().unwrap().foreign.remove(&key_z);
    backend.set_layout(us);
    assert_eq!(backend.registered(), HashSet::from([key_y, key_z]));
}

#[test]
fn late_main_thread_registration_after_timeout_does_not_leak() {
    let manual = Arc::new(ManualMain::default());
    let backend = FakeBackend::new(Layout::qwerty());
    let system = System::with_backend(
        manual.handle(),
        Arc::clone(&backend),
        Duration::from_millis(20),
    );
    let err = system
        .claim(
            Accelerator::parse("Ctrl+Alt+Y").unwrap(),
            false,
            Arc::new(|_| {}),
        )
        .err()
        .unwrap();
    assert_eq!(err.code, ErrorCode::Timeout);
    assert!(manual.drain() >= 1);
    assert!(backend.registered().is_empty());
}

#[test]
fn delayed_unregister_does_not_tear_down_a_reclaimed_shortcut() {
    let manual = Arc::new(ManualMain::default());
    let backend = FakeBackend::new(Layout::qwerty());
    let system = System::with_backend(
        manual.handle(),
        Arc::clone(&backend),
        Duration::from_secs(1),
    );
    let acc = Accelerator::parse("Ctrl+Alt+Y").unwrap();
    let sub1 = std::thread::scope(|scope| {
        let handle = scope.spawn(|| system.claim(acc, false, Arc::new(|_| {})));
        while manual.drain() == 0 {
            std::thread::sleep(Duration::from_millis(2));
        }
        handle.join().unwrap().unwrap()
    });
    drop(sub1);

    let sub2 = std::thread::scope(|scope| {
        let handle = scope.spawn(|| system.claim(acc, false, Arc::new(|_| {})));
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            let has_second = manual.queue.lock().unwrap().len() >= 2;
            if has_second {
                let claim_work = manual.queue.lock().unwrap().pop_back().unwrap();
                claim_work();
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        handle.join().unwrap()
    })
    .unwrap();
    manual.drain_lifo();
    assert_eq!(backend.registered().len(), 1);
    drop(sub2);
    manual.drain();
    assert!(backend.registered().is_empty());
}

#[test]
fn a_recorded_letter_follows_the_layout_of_the_moment() {
    let backend = FakeBackend::new(Layout::qwerty());
    let system = System::with_backend(inline_main(), Arc::clone(&backend), Duration::from_secs(1));
    let recorded = Arc::new(Mutex::new(None));
    let out = Arc::clone(&recorded);
    let _listening = system
        .record(Arc::new(move |accelerator| {
            *out.lock().unwrap() = accelerator;
        }))
        .unwrap();
    backend.set_layout(german_layout());
    assert!(backend.press_key(0x06, NSEventModifierFlags::Command));
    assert_eq!(*recorded.lock().unwrap(), Accelerator::parse("Win+Y"));
}

#[test]
fn a_change_of_input_source_that_keeps_the_layout_registers_nothing_again() {
    let backend = FakeBackend::new(Layout::qwerty());
    let system = System::with_backend(inline_main(), Arc::clone(&backend), Duration::from_secs(1));
    let registrations = || backend.state.lock().unwrap().registrations;
    let _held = system
        .claim(
            Accelerator::parse("Ctrl+Alt+Y").unwrap(),
            false,
            Arc::new(|_| {}),
        )
        .unwrap();
    assert_eq!(registrations(), 1);
    backend.set_layout(us_layout());
    backend.set_layout(Layout::qwerty());
    assert_eq!(registrations(), 1);
    assert_eq!(backend.registered().len(), 1);
}

#[test]
fn a_shortcut_that_another_program_had_comes_back_at_the_next_change() {
    let backend = FakeBackend::new(Layout::qwerty());
    let system = System::with_backend(inline_main(), Arc::clone(&backend), Duration::from_secs(1));
    let claim = |text: &str| {
        system.claim(
            Accelerator::parse(text).unwrap(),
            false,
            Arc::new(|_| {}),
        )
    };
    let _held = claim("Ctrl+Alt+Y").unwrap();
    let mods = Some(Modifiers::CONTROL | Modifiers::ALT);
    let key_y = HotKey::new(mods, Code::KeyY);
    let key_z = HotKey::new(mods, Code::KeyZ);
    backend.state.lock().unwrap().foreign.insert(key_z);
    backend.set_layout(german_layout());
    assert!(backend.registered().is_empty());
    assert_eq!(claim("Ctrl+Alt+Y").err().unwrap().code, ErrorCode::Busy);
    backend.state.lock().unwrap().foreign.remove(&key_z);
    let _other = claim("Ctrl+Alt+F5").unwrap();
    assert!(backend.registered().contains(&key_z));
    assert!(!backend.registered().contains(&key_y));
    assert_eq!(backend.registered().len(), 2);
}
