use std::path::PathBuf;

use app_shell_settings::{Helper, Reopen, Safe};
use app_system_input::clipboard::Clipboard;
use futures::channel::mpsc::UnboundedSender;
use fuyu_system_input::clipboard::{Content, Write};

use crate::{
    app::{Event, Running},
    engine::Engine,
    revival::Mood,
};

pub struct Help {
    pub mood: Mood,
    pub log: PathBuf,
    pub engine: Running,
    pub events: UnboundedSender<Event>,
}

fn write(clipboard: &Clipboard, text: &str) -> bool {
    let written = clipboard.write("", Write::new(Content::text(text)).with_unrecorded(true));
    written.inspect_err(|error| log::warn!("the diagnostics were not copied: {error}")).is_ok()
}

impl Helper for Help {
    fn safe(&self) -> Option<Safe> {
        match self.mood {
            Mood::Safe(safe) => Some(safe),
            Mood::Usual | Mood::Reopened => None,
        }
    }

    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }

    fn log(&self) -> PathBuf {
        log::logger().flush();
        self.log.clone()
    }

    fn request_quit(&self) -> bool {
        self.events.unbounded_send(Event::Moment(app_shell_native::Moment::AskedToClose)).is_ok()
    }

    fn arrange_glance(&self) -> bool {
        self.events.unbounded_send(Event::ArrangeGlance).is_ok()
    }

    fn reopen(&self, how: Reopen) {
        drop(self.events.unbounded_send(Event::Reopen(how)));
    }

    fn copy_unrecorded(&self, text: &str) -> bool {
        self.engine.get().and_then(Engine::clipboard).is_some_and(|clipboard| write(clipboard, text))
    }
}

#[cfg(test)]
mod tests {
    use app_shell_settings::Level;

    use super::*;

    #[test]
    fn it_reopens_through_the_program_and_copies_nothing_without_plugins() {
        let (events, mut inbox) = futures::channel::mpsc::unbounded();
        let safe = Safe { level: Level::Official, crashed: true };
        let help = |mood| Help { mood, log: PathBuf::new(), engine: Running::default(), events: events.clone() };
        assert_eq!(help(Mood::Safe(safe)).safe(), Some(safe));
        assert_eq!(help(Mood::Reopened).safe(), None);
        assert!(!help(Mood::Usual).copy_unrecorded("text"));
        help(Mood::Usual).reopen(Reopen::Safe(Level::Official));
        assert!(matches!(inbox.try_recv(), Ok(Event::Reopen(Reopen::Safe(Level::Official)))));
        help(Mood::Usual).reopen(Reopen::Safe(Level::Nothing));
        assert!(matches!(inbox.try_recv(), Ok(Event::Reopen(Reopen::Safe(Level::Nothing)))));
    }
}
