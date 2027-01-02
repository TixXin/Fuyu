use std::{cell::{Cell, RefCell}, collections::{BTreeMap, HashMap}, rc::Rc, sync::Arc};

use app_kit::{Live, form::Form, icon::IconSource, image::Trouble, image_viewer::ImageViewer, input::Input, slider::{SlideEvent, SlidePhase}, table::Table, textarea::{Pasted, Textarea}, timeline::Timeline};
use fuyu_api::UserAct;
use fuyu_view::{Action, Node};
use gpui::{App, Entity, SharedString, Task};
use serde_json::Value;

use crate::{event::{DriveValue, Event, Writers}, kept::{Shown, Typed, Typing}};

type Svgs = Box<dyn Fn(&str) -> Option<IconSource>>;
type Pictures = Box<dyn Fn(&str) -> Option<SharedString>>;
pub(crate) type Keeps = Rc<dyn Fn(Pasted, &mut App) -> Task<Result<u64, Trouble>>>;

#[derive(Clone, Default)]
pub(crate) struct Resolved {
    svgs: HashMap<String, IconSource>,
    pictures: HashMap<String, SharedString>,
}

pub(crate) struct Shared {
    pub send: Box<dyn Fn(Event)>,
    pub still: bool,
    pub svgs: RefCell<Option<Svgs>>,
    pub pictures: RefCell<Option<Pictures>>,
    pub resolved: RefCell<Rc<Resolved>>,
    pub remote: app_kit::image::LoadPicture,
    pub keeps: RefCell<Option<Keeps>>,
    pub drawn: RefCell<Drawn>,
    pub typing: RefCell<BTreeMap<String, Typing>>,
    pub typed: RefCell<Vec<Typed>>,
    pub unread: Cell<bool>,
    pub is_shared_place: Cell<bool>,
    pub is_plain: Cell<bool>,
    pub is_calm: Cell<bool>,
    pub is_foot_lifted: Cell<bool>,
    pub moving: Cell<usize>,
    pub ghosts: RefCell<Vec<crate::leaving::Ghost>>,
}

#[derive(Default)]
pub(crate) struct Drawn {
    pub menus: crate::kept::Menus,
    pub read_presses: crate::page::read_press::ReadPresses,
    pub chats: HashMap<String, Entity<app_kit::chat::Chat>>,
    pub inputs: HashMap<String, Entity<Input>>,
    pub forms: HashMap<usize, Entity<Form>>,
    pub lists: HashMap<String, Shown>,
    pub tables: HashMap<String, Entity<Table>>,
    pub timelines: HashMap<String, Entity<Timeline>>,
    pub lives: HashMap<String, Entity<Live>>,
    pub writers: Writers,
    pub popovers: HashMap<usize, Rc<Node>>,
    pub input_slots: HashMap<(String, bool), Rc<Node>>,
    pub areas: HashMap<String, Entity<Textarea>>,
    pub viewers: HashMap<usize, Entity<ImageViewer>>,
}

impl Shared {
    pub fn set_read(&self, read: bool) -> bool {
        let unread = !read;
        if self.unread.replace(unread) == unread {
            return false;
        }
        if unread {
            self.drawn.borrow_mut().read_presses.revoke();
        }
        true
    }

    pub fn act(&self, action: &Action, list: Option<String>, row: Option<String>, value: Option<Value>) {
        if !self.still && !action.is_empty() {
            (self.send)(Event::Act(UserAct::new(action.clone()).with_list(list).with_row(row).with_value(value)));
        }
    }

    pub(crate) fn cache_picture(&self, path: &str) {
        if self.still || path.is_empty() || path.starts_with("https://") || path.starts_with("qr:") {
            return;
        }
        if self.resolved.borrow().pictures.contains_key(path) {
            return;
        }
        let Some(key) = self.pictures.borrow().as_ref().and_then(|find| find(path)) else {
            return;
        };
        let mut resolved = self.resolved.borrow_mut();
        if resolved.pictures.len() < fuyu_view::NODE_LIMIT && resolved.pictures.get(path) != Some(&key) {
            Rc::make_mut(&mut resolved).pictures.insert(path.to_owned(), key);
        }
    }

    pub(crate) fn cache_svg(&self, path: &str) {
        if self.still || path.is_empty() {
            return;
        }
        if self.resolved.borrow().svgs.contains_key(path) {
            return;
        }
        let Some(icon) = self.svgs.borrow().as_ref().and_then(|find| find(path)) else {
            return;
        };
        let mut resolved = self.resolved.borrow_mut();
        if resolved.svgs.len() < fuyu_view::NODE_LIMIT && resolved.svgs.get(path) != Some(&icon) {
            Rc::make_mut(&mut resolved).svgs.insert(path.to_owned(), icon);
        }
    }
}

#[derive(Clone)]
pub(crate) struct At {
    pub shared: Rc<Shared>,
    pub row: Option<(SharedString, SharedString)>,
    pub menu_cell: Option<SharedString>,
    pub still: bool,
    pub path: Option<SharedString>,
}

impl At {
    pub fn top(shared: &Rc<Shared>) -> Self {
        Self { shared: Rc::clone(shared), row: None, menu_cell: None, still: shared.still, path: (!shared.ghosts.borrow().is_empty()).then(|| "root".into()) }
    }

    fn place(&self) -> (Option<String>, Option<String>) {
        self.row.as_ref().map(|(list, row)| (list.to_string(), row.to_string())).unzip()
    }

    pub fn act(&self, action: &Action, value: Option<Value>) {
        let (list, row) = self.place();
        self.tell(action, list, row, value);
    }

    pub fn read(&self) -> bool {
        !self.shared.unread.get()
    }

    pub fn press(&self, action: &Action, seal: &str) {
        if self.still {
            return;
        }
        if seal.is_empty() || action.is_empty() {
            return self.act(action, None);
        }
        let (list, row) = self.place();
        self.shared.hand_over();
        let act = UserAct::new(action.clone()).with_list(list).with_row(row).with_value(None);
        (self.shared.send)(Event::Press { act, seal: seal.to_owned() });
    }

    pub fn tell(&self, action: &Action, list: Option<String>, row: Option<String>, value: Option<Value>) {
        if !self.still && !action.is_empty() {
            self.shared.hand_over();
            self.shared.act(action, list, row, value);
        }
    }

    pub fn report(&self, action: &Action, value: Option<Value>) {
        if !self.still {
            let (list, row) = self.place();
            self.shared.act(action, list, row, value);
        }
    }

    pub fn drive(&self, slot: &str, value: f64, final_value: bool) {
        if self.still {
            return;
        }
        let channel = self.shared.drawn.borrow().writers.ticket(slot).cloned();
        if let Some(channel) = channel {
            (self.shared.send)(Event::Drive { channel, value: DriveValue::Form(value), final_value });
        }
    }

    pub fn slide(&self, slot: SharedString) -> Option<impl Fn(SlideEvent) + use<>> {
        if self.still {
            return None;
        }
        let channel = self.shared.drawn.borrow().writers.ticket(&slot)?.clone();
        let shared = self.shared.clone();
        Some(move |event: SlideEvent| {
            if shared.drawn.borrow().writers.ticket(&slot).is_some_and(|current| Arc::ptr_eq(current, &channel)) {
                (shared.send)(Event::Drive {
                    channel: channel.clone(),
                    value: DriveValue::Slide(event),
                    final_value: event.phase == SlidePhase::Commit,
                });
            }
        })
    }

    pub fn link(&self, url: &str) {
        if !self.still {
            (self.shared.send)(Event::Link(url.to_owned()));
        }
    }

    pub fn live(&self, channel: &str) -> Option<Entity<Live>> {
        self.shared.drawn.borrow().lives.get(channel).cloned()
    }

    pub fn picture(&self, path: &str) -> Option<SharedString> {
        if self.shared.still {
            return self.shared.resolved.borrow().pictures.get(path).cloned();
        }
        let key = self.shared.pictures.borrow().as_ref().and_then(|find| find(path))?;
        let mut resolved = self.shared.resolved.borrow_mut();
        if resolved.pictures.len() < fuyu_view::NODE_LIMIT && resolved.pictures.get(path) != Some(&key) {
            Rc::make_mut(&mut resolved).pictures.insert(path.to_owned(), key.clone());
        }
        Some(key)
    }

    pub fn svg(&self, path: &str) -> Option<IconSource> {
        if self.shared.still {
            return self.shared.resolved.borrow().svgs.get(path).cloned();
        }
        let icon = self.shared.svgs.borrow().as_ref().and_then(|find| find(path))?;
        let mut resolved = self.shared.resolved.borrow_mut();
        if resolved.svgs.len() < fuyu_view::NODE_LIMIT && resolved.svgs.get(path) != Some(&icon) {
            Rc::make_mut(&mut resolved).svgs.insert(path.to_owned(), icon.clone());
        }
        Some(icon)
    }
}
