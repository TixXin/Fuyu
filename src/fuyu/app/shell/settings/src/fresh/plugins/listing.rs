use std::{collections::{HashMap, HashSet}, rc::Rc};

use app_kit::{Lang, roll::Roll};
use gpui::{App, SharedString};

use super::views::{Category, Group, Line, View};

#[derive(PartialEq)]
pub(in crate::fresh) struct Asked<F, S> {
    pub(in crate::fresh) stamp: u64,
    pub(in crate::fresh) lang: Lang,
    pub(in crate::fresh) scale: f32,
    pub(in crate::fresh) query: SharedString,
    pub(in crate::fresh) filter: F,
    pub(in crate::fresh) sort: S,
    pub(in crate::fresh) group: Group,
    pub(in crate::fresh) shape: (View, usize),
    pub(in crate::fresh) held: HashMap<String, bool>,
    pub(in crate::fresh) closed: HashSet<&'static str>,
}

pub(in crate::fresh) struct Listing<F, S> {
    asked: Option<Asked<F, S>>,
    pub(in crate::fresh) categories: Vec<Category>,
    pub(in crate::fresh) order: Vec<usize>,
    pub(in crate::fresh) lines: Rc<Vec<Line>>,
    pub(in crate::fresh) roll: Roll,
}

impl<F, S> Default for Listing<F, S> {
    fn default() -> Self {
        Self { asked: None, categories: Vec::new(), order: Vec::new(), lines: Rc::default(), roll: Roll::default() }
    }
}

impl<F: PartialEq, S: PartialEq> Listing<F, S> {
    pub(in crate::fresh) fn answers(&self, asked: &Asked<F, S>) -> bool {
        self.asked.as_ref() == Some(asked)
    }

    pub(in crate::fresh) fn fill(&mut self, asked: Asked<F, S>, categories: Vec<Category>, order: Vec<usize>, lines: Vec<Line>, cx: &App) {
        self.roll.lay(lines.len(), cx);
        self.asked = Some(asked);
        self.categories = categories;
        self.order = order;
        self.lines = Rc::new(lines);
    }
}
