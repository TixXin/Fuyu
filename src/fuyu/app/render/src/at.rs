use std::{cell::RefCell, collections::{BTreeMap, HashMap}, rc::Rc, sync::Arc};

use app_kit::{Live, form::Form, input::Input, list::List};
use fuyu_api::UserAct;
use fuyu_view::Action;
use gpui::{Entity, SharedString};
use serde_json::Value;

use crate::{event::Event, kept::Typing};

type Svgs = Box<dyn Fn(&str) -> Option<Arc<[u8]>>>;

pub(crate) struct Shared {
    pub send: Box<dyn Fn(Event)>,
    pub svgs: RefCell<Option<Svgs>>,
    pub drawn: RefCell<Drawn>,
    pub typing: RefCell<BTreeMap<String, Typing>>,
}

#[derive(Default)]
pub(crate) struct Drawn {
    pub inputs: HashMap<String, Entity<Input>>,
    pub forms: HashMap<usize, Entity<Form>>,
    pub lists: HashMap<String, Entity<List>>,
    pub lives: HashMap<String, Entity<Live>>,
}

impl Shared {
    pub fn act(&self, action: &Action, list: Option<String>, row: Option<String>, value: Option<Value>) {
        if !action.is_empty() {
            (self.send)(Event::Act(UserAct { action: action.clone(), list, row, value }));
        }
    }
}

#[derive(Clone)]
pub(crate) struct At {
    pub shared: Rc<Shared>,
    pub row: Option<(SharedString, SharedString)>,
}

impl At {
    pub fn top(shared: &Rc<Shared>) -> Self {
        Self { shared: Rc::clone(shared), row: None }
    }

    pub fn act(&self, action: &Action, value: Option<Value>) {
        let (list, row) = match &self.row {
            Some((list, row)) => (Some(list.to_string()), Some(row.to_string())),
            None => (None, None),
        };
        self.tell(action, list, row, value);
    }

    pub fn tell(&self, action: &Action, list: Option<String>, row: Option<String>, value: Option<Value>) {
        if !action.is_empty() {
            self.shared.hand_over();
            self.shared.act(action, list, row, value);
        }
    }

    pub fn drive(&self, channel: &str, value: f64) {
        (self.shared.send)(Event::Drive { channel: channel.to_owned(), value });
    }

    pub fn link(&self, url: &str) {
        (self.shared.send)(Event::Link(url.to_owned()));
    }

    pub fn live(&self, channel: &str) -> Option<Entity<Live>> {
        self.shared.drawn.borrow().lives.get(channel).cloned()
    }

    pub fn svg(&self, path: &str) -> Option<Arc<[u8]>> {
        self.shared.svgs.borrow().as_ref().and_then(|find| find(path))
    }
}
