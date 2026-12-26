use std::sync::Arc;

use app_shell_core::arbiter::banner::{Banner, Button};

#[derive(Clone)]
pub struct CardKeyTarget(Arc<Binding>);

struct Binding {
    plugin: String,
    id: String,
    revision: u64,
    serial: u64,
    index: usize,
    key: String,
}

impl PartialEq for CardKeyTarget {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for CardKeyTarget {}

impl CardKeyTarget {
    pub fn key(&self) -> &str {
        &self.0.key
    }

    pub(crate) fn new(banner: &Banner, serial: u64, index: usize) -> Self {
        Self(Arc::new(Binding {
            plugin: banner.plugin.clone(),
            id: banner.id.clone(),
            revision: banner.revision,
            serial,
            index,
            key: banner.buttons[index].shortcut.clone(),
        }))
    }

    pub(crate) fn button<'a>(&self, banner: &'a Banner, serial: u64) -> Option<&'a Button> {
        let binding = &self.0;
        if serial != binding.serial || banner.revision != binding.revision
            || !banner.is(&binding.plugin, &binding.id)
        {
            return None;
        }
        banner.buttons.get(binding.index).filter(|button| button.shortcut == binding.key)
    }
}
