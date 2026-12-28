use std::sync::{Arc, Mutex};

use app_system_base::flow::PerPlugin;
use fuyu_system_integration::notify::Post;

use super::{Book, Native, Routes};

const NAME: &str = "Fuyu";

pub trait Plugins: Send + Sync {
    fn installation(&self, plugin: &str) -> Option<String>;
    fn name(&self, plugin: &str) -> Option<String>;
    fn locale(&self) -> String;
}

impl Routes {
    pub(super) fn new(native: Box<dyn Native>, plugins: Arc<dyn Plugins>) -> Self {
        Self {
            book: Mutex::new(Book::default()),
            pressed: PerPlugin::default(),
            native,
            plugins,
            sending: Mutex::default(),
        }
    }

    pub(super) fn covered(&self, plugin: &str, post: &Post) -> Option<Post> {
        if self.native.locked() == Some(false) {
            return None;
        }
        let mut shown = post.clone();
        shown.buttons.clear();
        if !self.native.words_when_locked() {
            let name = self.plugins.name(plugin).filter(|name| !name.trim().is_empty());
            shown.title = name.unwrap_or_else(|| NAME.to_owned());
            shown.body = if self.plugins.locale().starts_with("zh") {
                "有一条新提醒".to_owned()
            } else {
                "1 new reminder".to_owned()
            };
            shown.image = None;
        }
        (shown != *post).then_some(shown)
    }
}
