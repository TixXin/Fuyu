use std::{cell::RefCell, rc::Rc, sync::Arc};

use app_kit::{Live, input::Input, list::List};
use fuyu_api::Edit;
use fuyu_view::{Node, Row};
use gpui::{Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, SharedString, Styled, Window, div};

use crate::{at::{At, Drawn, Shared}, draw, event::Event, kept::{Kept, Renew}};

const TALLEST_LIST: f32 = 360.0;

pub struct Page {
    pub(crate) shared: Rc<Shared>,
    pub(crate) tree: Option<Rc<Node>>,
    pub(crate) kept: Kept,
    pub(crate) tallest: f32,
}

impl Page {
    pub fn new(send: impl Fn(Event) + 'static) -> Self {
        let shared = Shared { send: Box::new(send), svgs: RefCell::new(None), drawn: RefCell::new(Drawn::default()), typing: RefCell::default() };
        Self { shared: Rc::new(shared), tree: None, kept: Kept::default(), tallest: TALLEST_LIST }
    }

    pub fn svgs(self, find: impl Fn(&str) -> Option<Arc<[u8]>> + 'static) -> Self {
        *self.shared.svgs.borrow_mut() = Some(Box::new(find));
        self
    }

    pub fn list_height(mut self, tallest: f32) -> Self {
        self.tallest = tallest;
        self
    }

    pub fn set(&mut self, tree: Node, window: &mut Window, cx: &mut Context<Self>) {
        self.tree = Some(Rc::new(tree));
        self.keep_lists(cx);
        self.keep(&Renew::All, window, cx);
        cx.notify();
    }

    pub fn put_rows(&mut self, list: &str, from: u32, rows: Vec<Row>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let from = from as usize;
        let Some(end) = self.take_rows(list, from, rows, cx) else {
            return false;
        };
        self.keep(&Renew::Rows(SharedString::from(list.to_owned()), from..end), window, cx);
        cx.notify();
        true
    }

    pub fn rows_changed(&mut self, list: &str, cx: &mut Context<Self>) -> bool {
        self.mark_stale(list, cx)
    }

    pub fn edit(&mut self, key: &str, edit: Edit, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(kept) = self.kept.inputs.get(key) else {
            return false;
        };
        let inserted = matches!(edit, Edit::Insert(_));
        let text = kept.entity.update(cx, |input, cx| {
            match edit {
                Edit::Clear => input.set_text("", window, cx),
                Edit::Set(text) => input.set_text(text, window, cx),
                Edit::Insert(text) => input.insert(text, window, cx),
            }
            input.text(cx)
        });
        if let Some(typing) = self.shared.typing.borrow_mut().get_mut(key) {
            typing.edited(text, inserted);
        }
        true
    }

    pub fn channels(&self) -> Vec<String> {
        let mut channels: Vec<_> = self.kept.lives.keys().cloned().collect();
        channels.sort();
        channels
    }

    pub fn set_live(&mut self, channel: &str, live: Live, cx: &mut Context<Self>) -> bool {
        let Some(kept) = self.kept.lives.get(channel) else {
            return false;
        };
        kept.update(cx, |kept, cx| {
            if *kept != live {
                *kept = live;
                cx.notify();
            }
        });
        cx.notify();
        true
    }

    pub fn input(&self, key: &str) -> Option<Entity<Input>> {
        self.kept.inputs.get(key).map(|kept| kept.entity.clone())
    }

    pub fn list(&self, id: &str) -> Option<Entity<List>> {
        self.kept.lists.get(id).map(|kept| kept.entity.clone())
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let at = At::top(&self.shared);
        let tree = self.tree.clone().map(|tree| draw::node(&tree, "root".into(), &at, window, cx));
        div().id(("page", cx.entity_id())).w_full().min_w_0().flex().flex_col().children(tree)
    }
}
