use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::Wait;
use fuyu_system_desktop::windows::Window;
use fuyu_system_sound::media_session::Sounding;

use crate::players::{Custom, Match, file_name, is_browser, recognize};
use crate::uses::{MediaSession, Timer, Windows};

const SYSTEM: &[&str] = &[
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
    "fuyu.exe",
    "com.tixxin.fuyu",
];
const MOST_UNKNOWN: usize = 8;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sound {
    pub app: String,
    pub window: String,
    pub audible: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sounds {
    pub players: Vec<Sound>,
    pub unknown: Vec<String>,
    pub unclear: bool,
}

fn titles<'a>(one: &'a Sounding, windows: &'a [Window]) -> Vec<&'a str> {
    let of = |wanted: &dyn Fn(&Window) -> bool| -> Vec<&'a str> {
        let mut found: Vec<&str> =
            windows.iter().filter(|window| wanted(window)).map(|window| window.title.trim()).filter(|title| !title.is_empty()).collect();
        if let Some(longest) = (0..found.len()).max_by_key(|at| found[*at].chars().count()) {
            found.swap(0, longest);
        }
        found
    };
    let mine = of(&|window| window.pid == one.pid);
    if !mine.is_empty() {
        return mine;
    }
    let program = file_name(&one.program);
    of(&|window| window.app.as_ref().is_some_and(|app| app.file.eq_ignore_ascii_case(program)))
}

pub fn sort_out(heard: &[Sounding], windows: &[Window], custom: &[Custom]) -> Sounds {
    let mut sounds = Sounds::default();
    for one in heard {
        let program = file_name(&one.program);
        if program.is_empty() || SYSTEM.iter().any(|system| system.eq_ignore_ascii_case(program)) {
            continue;
        }
        let titles = titles(one, windows);
        let known = match recognize(program, "", custom) {
            Some(_) => Some((program.to_owned(), titles.first().copied().unwrap_or_default())),
            None => titles.iter().find_map(|title| match recognize(program, title, custom)? {
                Match::Page(known) if is_browser(program) => Some((known.needles[0].to_owned(), *title)),
                Match::Page(_) | Match::Own => Some((program.to_owned(), *title)),
            }),
        };
        let Some((app, window)) = known else {
            sounds.unclear |= one.audible;
            if !is_browser(program) && sounds.unknown.len() < MOST_UNKNOWN && !sounds.unknown.iter().any(|other| other == program) {
                sounds.unknown.push(program.to_owned());
            }
            continue;
        };
        match sounds.players.iter_mut().find(|sound| sound.app == app) {
            Some(sound) if one.audible && !sound.audible => *sound = Sound { app, window: window.to_owned(), audible: true },
            Some(_) => {}
            None => sounds.players.push(Sound { app, window: window.to_owned(), audible: one.audible }),
        }
    }
    sounds
}

pub fn could_play(window: &Window, custom: &[Custom]) -> bool {
    let program = window.app.as_ref().map(|app| app.file.as_str()).unwrap_or_default();
    recognize(program, &window.title, custom).is_some()
}

pub struct Listener {
    pub sessions: Arc<dyn MediaSession>,
    pub windows: Arc<dyn Windows>,
    pub timer: Arc<dyn Timer>,
    pub custom: Vec<Custom>,
    pub turns: Arc<AtomicU64>,
    pub turn: u64,
}

impl Listener {
    async fn ask(&self) -> Option<Sounds> {
        let heard = self.sessions.sounding(Caller::default(), ()).await.ok()?;
        if heard.is_empty() {
            return Some(Sounds::default());
        }
        let windows = self.windows.list(Caller::default(), ()).await.unwrap_or_default();
        Some(sort_out(&heard, &windows, &self.custom))
    }

    pub async fn once(self) -> Option<Sounds> {
        self.ask().await
    }

    pub async fn until_changed(self, before: Sounds, millis: u64) -> Option<Sounds> {
        loop {
            self.timer.wait(Caller::default(), Wait::new(millis)).await.ok()?;
            if self.turns.load(Ordering::Relaxed) != self.turn {
                return None;
            }
            let heard = self.ask().await?;
            if heard != before {
                return Some(heard);
            }
        }
    }
}
