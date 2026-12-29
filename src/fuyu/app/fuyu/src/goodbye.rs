use std::{
    fs::File,
    sync::{Arc, Mutex, Once, PoisonError},
    time::Duration,
};

use app_kernel::home::Held;
use app_shell_core::tray::{Deed, IslandNow, MenuPick};
use app_shell_native::{Moment, TrayTold};
use app_shell_settings::Reopen;

use crate::app::Event;

const LINGER: Duration = Duration::from_secs(1);
const UNHEARD: Duration = Duration::from_secs(2);

type Locks = (Option<Held>, File);
static TURN: Mutex<Option<Locks>> = Mutex::new(None);

pub type Step = Box<dyn Fn() + Send + Sync>;

pub struct Goodbye {
    steps: Vec<Step>,
    said: Once,
}

impl Goodbye {
    pub fn new(steps: Vec<Step>) -> Self {
        Self { steps, said: Once::new() }
    }

    pub fn say(&self) {
        self.said.call_once(|| self.steps.iter().for_each(|step| step()));
    }

    pub fn is_said(&self) -> bool {
        self.said.is_completed()
    }

    pub fn hear(&self, moment: Moment) {
        if moment == Moment::SessionEnding {
            crate::update::closes_by_itself();
        }
        if moment == Moment::SessionStays {
            crate::update::stays_open();
        }
        if moment == Moment::SessionOver {
            self.say();
        }
    }
}

pub fn hold(turn: File, home: Option<Held>) {
    *TURN.lock().unwrap_or_else(PoisonError::into_inner) = Some((home, turn));
}

pub fn end() -> ! {
    crate::update::closes_by_itself();
    log::logger().flush();
    drop(TURN.lock().unwrap_or_else(PoisonError::into_inner).take());
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        drop(TerminateProcess(GetCurrentProcess(), 0));
    }
    #[cfg(target_os = "macos")]
    unsafe {
        libc::_exit(0)
    }
    #[cfg(not(target_os = "macos"))]
    std::process::exit(0)
}

pub fn do_not_linger() {
    let watch = std::thread::Builder::new().name("last-out".into()).spawn(|| {
        std::thread::sleep(LINGER);
        log::warn!("still here {LINGER:?} after closing, ending it");
        end()
    });
    if let Err(error) = watch {
        log::warn!("nobody makes sure it ends: {error}");
    }
}

pub fn say_and_see_it_end(goodbye: Arc<Goodbye>, said: impl FnOnce() + Send + 'static, unheard: impl FnOnce() + Send + 'static) {
    let work = move || {
        goodbye.say();
        said();
        std::thread::sleep(UNHEARD);
        log::warn!("the main thread did not close {UNHEARD:?} after the goodbye, ending it");
        unheard();
        end()
    };
    if let Err(error) = std::thread::Builder::new().name("goodbye".into()).spawn(work) {
        log::error!("nobody can say goodbye: {error}");
        end()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Quit,
    Restart(Reopen),
}

pub fn ending_deed(deed: &Deed) -> Option<Ending> {
    match deed {
        Deed::Quit => Some(Ending::Quit),
        Deed::Restart => Some(Ending::Restart(Reopen::Usual)),
        _ => None,
    }
}

pub fn ending(event: &Event) -> Option<Ending> {
    match event {
        Event::WindowGone | Event::Moment(Moment::AskedToClose) => Some(Ending::Quit),
        Event::Handed(asks) if asks.quit => Some(Ending::Quit),
        Event::Reopen(how) => Some(Ending::Restart(*how)),
        Event::TrayDeed(deed) => ending_deed(deed),
        Event::Tray(TrayTold::Picked(id)) => MenuPick::read(id).map(|pick| pick.deed(IslandNow::Shown)).as_ref().and_then(ending_deed),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goodbye() -> (Goodbye, Arc<Mutex<Vec<&'static str>>>) {
        let done = Arc::new(Mutex::new(Vec::new()));
        let step = |name: &'static str| -> Step {
            let done = Arc::clone(&done);
            Box::new(move || done.lock().unwrap().push(name))
        };
        (Goodbye::new(vec![step("plugins"), step("guard")]), done)
    }

    #[test]
    fn closing_the_window_quits() {
        assert_eq!(ending(&Event::WindowGone), Some(Ending::Quit));
    }

    #[test]
    fn an_installer_that_asks_gets_it_closed() {
        assert_eq!(ending(&Event::Moment(Moment::AskedToClose)), Some(Ending::Quit));
        let mut quit = crate::start::Asks::default();
        assert_eq!(ending(&Event::Handed(quit.clone())), None);
        quit.quit = true;
        assert_eq!(ending(&Event::Handed(quit)), Some(Ending::Quit));
    }

    #[test]
    fn the_tray_quits_and_restarts() {
        let picked = |id: &str| ending(&Event::Tray(TrayTold::Picked(id.to_owned())));
        assert_eq!(picked("quit"), Some(Ending::Quit));
        assert_eq!(picked("restart"), Some(Ending::Restart(Reopen::Usual)));
        assert_eq!(ending(&Event::Reopen(Reopen::Safe(app_shell_settings::Level::Official))), Some(Ending::Restart(Reopen::Safe(app_shell_settings::Level::Official))));
        assert_eq!(ending(&Event::Reopen(Reopen::Safe(app_shell_settings::Level::Nothing))), Some(Ending::Restart(Reopen::Safe(app_shell_settings::Level::Nothing))));
        assert_eq!(picked("island"), None);
        assert_eq!(ending(&Event::TrayDeed(Deed::Quit)), Some(Ending::Quit));
        assert_eq!(ending(&Event::TrayDeed(Deed::Restart)), Some(Ending::Restart(Reopen::Usual)));
        assert_eq!(ending(&Event::TrayDeed(Deed::Settings)), None);
    }

    #[test]
    fn the_end_of_the_session_says_it_before_the_system_goes_on() {
        let (goodbye, done) = goodbye();
        goodbye.hear(Moment::SessionEnding);
        goodbye.hear(Moment::SessionStays);
        assert!(done.lock().unwrap().is_empty());
        goodbye.hear(Moment::SessionOver);
        assert_eq!(*done.lock().unwrap(), ["plugins", "guard"]);
        assert_eq!(ending(&Event::Moment(Moment::SessionEnding)), None);
    }

    #[test]
    fn it_is_said_once_however_many_ways_lead_out() {
        let (goodbye, done) = goodbye();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| goodbye.say());
            }
        });
        goodbye.hear(Moment::SessionOver);
        assert_eq!(*done.lock().unwrap(), ["plugins", "guard"]);
    }
}
