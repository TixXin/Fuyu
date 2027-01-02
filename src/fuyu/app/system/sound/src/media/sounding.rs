use std::collections::{BTreeMap, HashMap};

use fuyu_system_sound::media_session::Sounding;

use super::{Output, Program};

const AUDIBLE_PEAK: f32 = 0.002;
const AUDIBLE_FOR_MS: i64 = 2_500;
const FORGET_AFTER_MS: i64 = 60_000;
const LONGEST_CHAIN: usize = 8;
const WEB_VIEW: &str = "msedgewebview2.exe";
const OWN_APP: &str = "com.tixxin.fuyu";
const OF_THE_SYSTEM: &[&str] = &[
    "explorer.exe",
    "svchost.exe",
    "searchhost.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "applicationframehost.exe",
    "systemsettings.exe",
    "textinputhost.exe",
    "taskmgr.exe",
    "msedgewebview2.exe",
    "dllhost.exe",
    "conhost.exe",
    "dwm.exe",
    "com.apple.controlcenter",
    "com.apple.dock",
    "com.apple.finder",
    "com.apple.loginwindow",
    "com.apple.notificationcenterui",
    "com.apple.systempreferences",
    "com.apple.systemuiserver",
];

#[derive(Debug, Clone)]
pub(super) struct Own {
    pub(super) pid: u32,
    pub(super) program: String,
}

impl Own {
    pub(super) fn this() -> Self {
        let program = std::env::current_exe()
            .ok()
            .and_then(|path| Some(path.file_name()?.to_string_lossy().to_lowercase()))
            .unwrap_or_default();
        Self {
            pid: std::process::id(),
            program,
        }
    }

    pub(super) fn is(&self, app: &str) -> bool {
        let app = app.to_lowercase();
        app == "fuyu.exe"
            || app.starts_with(OWN_APP)
            || (!self.program.is_empty() && app == self.program)
    }
}

#[derive(Default)]
pub(super) struct Audible(HashMap<u32, i64>);

impl Audible {
    fn hear(&mut self, output: &Output, now: i64) -> bool {
        if !output.active {
            self.0.remove(&output.pid);
            return false;
        }
        if output.peak >= AUDIBLE_PEAK {
            self.0.insert(output.pid, now);
        }
        self.0
            .get(&output.pid)
            .is_some_and(|last| now.saturating_sub(*last) <= AUDIBLE_FOR_MS)
    }

    fn forget_old(&mut self, now: i64) {
        self.0
            .retain(|_, last| now.saturating_sub(*last) <= FORGET_AFTER_MS);
    }
}

fn main_program<'a>(
    pid: u32,
    own: &Own,
    programs: &'a HashMap<u32, &'a Program>,
) -> Option<&'a Program> {
    let mut chosen: Option<&Program> = None;
    let mut current = pid;
    for _ in 0..LONGEST_CHAIN {
        let Some(program) = programs.get(&current).filter(|_| current != own.pid) else {
            break;
        };
        match chosen {
            None if program.name.eq_ignore_ascii_case(WEB_VIEW) => {}
            Some(below) if !program.name.eq_ignore_ascii_case(&below.name) => break,
            _ => chosen = Some(program),
        }
        if program.parent == 0 || program.parent == current {
            break;
        }
        current = program.parent;
    }
    chosen
}

const ALIASES: &[(&str, &str)] = &[
    ("media.player", "zunemusic"),
    ("music.ui", "zunemusic"),
    ("video.ui", "zunevideo"),
];

fn alias(stem: &str) -> Option<&'static str> {
    ALIASES
        .iter()
        .find(|(program, _)| *program == stem)
        .map(|(_, target)| *target)
}

fn tokens(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect()
}

fn matches_app_id(stem: &str, app: &str) -> bool {
    if app == stem {
        return true;
    }
    let stem_tokens = tokens(stem);
    if stem_tokens.is_empty() {
        return false;
    }
    let (package, entry) = match app.split_once('!') {
        Some((package, entry)) => (package, Some(entry)),
        None => (app, None),
    };
    let family = package.split_once('_').map_or(package, |(head, _)| head);
    let in_tokens = |text: &str| {
        text == stem
            || tokens(text)
                .windows(stem_tokens.len())
                .any(|part| part == stem_tokens)
    };
    in_tokens(family) || entry.is_some_and(|entry| entry != "app" && in_tokens(entry))
}

fn covered(program: &str, apps: &[String]) -> bool {
    let program = program.to_lowercase();
    let stem = program.strip_suffix(".exe").unwrap_or(&program);
    if stem.is_empty() {
        return false;
    }
    let mapped = alias(stem);
    apps.iter().any(|app| {
        let app = app.to_lowercase();
        match app.strip_suffix(".exe") {
            Some(path) => path.rsplit(['\\', '/']).next() == Some(stem),
            None => {
                matches_app_id(stem, &app)
                    || mapped.is_some_and(|target| matches_app_id(target, &app))
            }
        }
    })
}

pub(super) fn sounding(
    outputs: &[Output],
    programs: &[Program],
    own: &Own,
    apps: &[String],
    audible: &mut Audible,
    now: i64,
) -> Vec<Sounding> {
    audible.forget_old(now);
    let by_pid: HashMap<u32, &Program> = programs.iter().map(|one| (one.pid, one)).collect();
    let mut found: BTreeMap<u32, Sounding> = BTreeMap::new();
    for output in outputs {
        let heard = audible.hear(output, now);
        let Some(program) = main_program(output.pid, own, &by_pid) else {
            continue;
        };
        let name = program.name.to_lowercase();
        if OF_THE_SYSTEM.contains(&name.as_str()) || own.is(&name) || covered(&name, apps) {
            continue;
        }
        found
            .entry(program.pid)
            .and_modify(|one| one.audible |= heard)
            .or_insert_with(|| Sounding::new().with_pid(program.pid).with_program(program.name.clone()).with_audible(heard));
    }
    let mut list: Vec<Sounding> = found.into_values().collect();
    list.sort_by(|a, b| {
        b.audible
            .cmp(&a.audible)
            .then_with(|| a.program.cmp(&b.program))
    });
    list
}
