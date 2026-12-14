use std::sync::Arc;

use crate::{
    builtins::{self, Background},
    events::EventSink,
};

use super::{events, PLUGIN_ID};

pub const SESSION: &str = "session";

struct Session(Arc<dyn EventSink>);

impl Background for Session {
    fn start(&self) -> Result<(), String> {
        events::start(&self.0)
    }

    fn stop(&self) {
        events::stop();
    }

    fn running(&self) -> bool {
        events::running()
    }
}

pub fn register(events: Arc<dyn EventSink>) {
    if let Err(error) = builtins::register(PLUGIN_ID, SESSION, Arc::new(Session(events))) {
        eprintln!("[plugins-v3] {error}");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_media_session_is_the_background_listed_for_music() {
        let catalog = crate::builtins::catalog();
        let Some(music) = catalog.iter().find(|plugin| plugin.id == super::PLUGIN_ID) else {
            panic!("music is a built-in plugin");
        };
        assert_eq!(music.background.as_deref(), Some(&[super::SESSION.to_owned()][..]));
    }
}
