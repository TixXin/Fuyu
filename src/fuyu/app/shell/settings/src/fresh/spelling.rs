use std::{cell::RefCell, collections::HashMap};

use app_kit::Lang;

use crate::search::{hits::cached, text::{Query, Spells}};

pub(super) struct Spelling {
    spells: Spells,
    sounds: RefCell<HashMap<String, String>>,
}

impl Spelling {
    pub(super) fn new(spells: Spells) -> Self {
        Self { spells, sounds: RefCell::default() }
    }

    pub(super) fn query(&self, text: &str) -> Option<Query> {
        Query::new(text, &self.spells)
    }

    pub(super) fn order(&self, title: &str, lang: Lang) -> String {
        if lang != Lang::Zh {
            return title.to_lowercase();
        }
        cached(&mut self.sounds.borrow_mut(), title, || self.spells.sound(title)).to_owned()
    }
}
