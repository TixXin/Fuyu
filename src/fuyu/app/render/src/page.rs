mod foot;
#[cfg(test)]
mod list_height;
mod picture;
pub(crate) mod read_press;
mod reading;
mod room;

use std::{cell::{Ref, RefCell}, rc::Rc};

use app_kit::{Live, Theme, scope, grid::Grid, image::Trouble, input::{Autofocus, Input}, list::List, table::Table, textarea::Pasted, timeline::Timeline, toast::Toasts};
use fuyu_api::Edit;
use fuyu_view::{Node, Row, Tone};
use gpui::{App, Context, Entity, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, Render, SharedString, Styled, Task, Window, div};

use crate::{at::{At, Drawn, Shared}, convert, draw, event::{Event, Writers}, kept::{Kept, Renew}, leaving};

pub use picture::PagePicture;
pub use reading::{ListEnd, ListGeneration};

const TALLEST_LIST: f32 = 360.0;

pub struct Page {
    pub(crate) shared: Rc<Shared>,
    pub(crate) tree: Option<Rc<Node>>,
    pub(crate) kept: Kept,
    pub(crate) tallest: f32,
    room: Option<Pixels>,
    pub(crate) autofocus: Autofocus,
    frames: picture::Frames,
    edgeless: bool,
}

fn without_edges(tree: Node) -> Node {
    match tree {
        Node::Stack(mut root) if root.padded && root.fill == fuyu_view::Fill::None && root.colors.is_none() => {
            root.padded = false;
            Node::Stack(root)
        }
        other => other,
    }
}

impl Page {
    pub fn new(send: impl Fn(Event) + 'static) -> Self {
        Self::with_sender(Some(Box::new(send)))
    }

    fn with_sender(send: Option<Box<dyn Fn(Event)>>) -> Self {
        let still = send.is_none();
        let shared = Shared {
            still,
            send: send.unwrap_or_else(|| Box::new(|_| {})),
            svgs: RefCell::new(None),
            pictures: RefCell::new(None),
            resolved: RefCell::default(),
            remote: if still { Rc::new(|_, _| Task::ready(Err(Trouble::Blocked))) } else { draw::remote_loader() },
            keeps: RefCell::new(None),
            drawn: RefCell::new(Drawn::default()),
            typing: RefCell::default(),
            typed: RefCell::default(),
            unread: Default::default(),
            is_shared_place: Default::default(),
            is_plain: Default::default(),
            is_calm: Default::default(),
            is_foot_lifted: Default::default(),
            moving: Default::default(),
            ghosts: Default::default(),
        };
        Self {
            shared: Rc::new(shared), tree: None, kept: Kept::default(), tallest: TALLEST_LIST, room: None,
            autofocus: Autofocus::default(), frames: picture::Frames::default(), edgeless: false,
        }
    }

    pub fn svgs(self, find: impl Fn(&str) -> Option<app_kit::icon::IconSource> + 'static) -> Self {
        *self.shared.svgs.borrow_mut() = Some(Box::new(find));
        self
    }

    pub fn pictures(self, find: impl Fn(&str) -> Option<SharedString> + 'static) -> Self {
        *self.shared.pictures.borrow_mut() = Some(Box::new(find));
        self
    }

    pub fn keeps(self, keep: impl Fn(Pasted, &mut App) -> Task<Result<u64, Trouble>> + 'static) -> Self {
        *self.shared.keeps.borrow_mut() = Some(Rc::new(keep));
        self
    }

    pub fn unread(self) -> Self {
        self.shared.set_read(false);
        self
    }

    pub fn edgeless(mut self, edgeless: bool) -> Self {
        self.edgeless = edgeless;
        self
    }

    pub fn shared_place(self, shared: bool) -> Self {
        self.shared.is_shared_place.set(shared);
        self
    }

    pub fn calm(self, calm: bool) -> Self {
        self.shared.is_calm.set(calm);
        self
    }

    pub fn plain(self, plain: bool) -> Self {
        self.shared.is_plain.set(plain);
        self
    }

    pub fn ground(&self, cx: &App) -> Option<Hsla> {
        let theme = Theme::of(cx);
        let Some(Node::Stack(root)) = self.tree.as_deref() else { return None };
        if self.is_plain() || self.shared.is_shared_place.get() || theme.contrast {
            return None;
        }
        let color = match &root.backdrop {
            Some(backdrop) => (backdrop.to.is_none() && backdrop.border.is_none()).then_some(backdrop.color),
            None => root.colors.as_ref().and_then(|colors| colors.base),
        };
        color.map(|color| theme.exact(convert::own(color, Tone::Plain)))
    }

    pub fn is_plain(&self) -> bool {
        self.shared.is_plain.get()
    }

    pub fn set_plain(&mut self, plain: bool, cx: &mut Context<Self>) {
        if self.shared.is_plain.replace(plain) != plain {
            cx.notify();
        }
    }

    pub fn set_read(&mut self, read: bool, cx: &mut Context<Self>) {
        if self.shared.set_read(read) {
            cx.notify();
        }
    }

    pub fn list_height(mut self, tallest: f32) -> Self {
        self.set_list_height(tallest);
        self
    }

    pub fn set_list_height(&mut self, tallest: f32) {
        self.tallest = tallest;
    }

    pub fn has_tree(&self) -> bool {
        self.tree.is_some()
    }

    pub fn set(&mut self, tree: Node, window: &mut Window, cx: &mut Context<Self>) {
        let tree = if self.edgeless { without_edges(tree) } else { tree };
        if !self.shared.still {
            self.shared.resolved.take();
        }
        self.frames.replace();
        if !self.shared.still && !cx.reduce_motion() {
            leaving::replaced(&mut self.shared.ghosts.borrow_mut(), self.tree.as_deref(), &tree, cx.background_executor().now());
        }
        self.tree = Some(Rc::new(tree));
        self.keep_lists(window, cx);
        self.keep_data(cx);
        self.keep(&Renew::All, window, cx);
        self.bind_read_presses(&Renew::All);
        cx.notify();
    }

    pub fn put_rows(&mut self, list: &str, from: u32, rows: Vec<Row>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.shared.still {
            return false;
        }
        let from = from as usize;
        let Some(end) = self.take_rows(list, from, rows, cx) else {
            return false;
        };
        self.frames.received(list, from..end, &self.kept);
        let renew = Renew::Rows(SharedString::from(list.to_owned()), from..end);
        self.keep(&renew, window, cx);
        self.discard_claimed_drafts();
        self.bind_read_presses(&renew);
        cx.notify();
        true
    }

    pub fn rows_changed(&mut self, list: &str, cx: &mut Context<Self>) -> bool {
        if self.shared.still || !self.mark_stale(list, cx) {
            return false;
        }
        self.frames.discard_rows(list);
        self.shared.drawn.borrow_mut().menus.forget_rows(list);
        self.shared.drawn.borrow_mut().read_presses.forget_rows(list);
        cx.notify();
        true
    }

    pub fn edit(&mut self, key: &str, edit: Edit, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.shared.still || edit == Edit::Unknown {
            return false;
        }
        let inserted = matches!(edit, Edit::Insert(_));
        let text = if let Some(kept) = self.kept.inputs.get(key) {
            kept.entity.update(cx, |input, cx| {
                match edit {
                    Edit::Clear => input.set_text("", window, cx),
                    Edit::Set(text) => input.set_text(text, window, cx),
                    Edit::Insert(text) => input.insert(text, window, cx),
                    _ => {}
                }
                input.text(cx)
            })
        } else if let Some(kept) = self.kept.areas.get(key) {
            if matches!(edit, Edit::Clear) {
                kept.clear_pictures();
            }
            kept.entity.update(cx, |area, cx| {
                match edit {
                    Edit::Clear => area.clear(window, cx),
                    Edit::Set(text) => area.set_text(text, window, cx),
                    Edit::Insert(text) => area.insert(text, window, cx),
                    _ => {}
                }
                area.text(cx)
            })
        } else {
            return self.edit_row_draft(key, edit);
        };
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

    pub fn writers(&self) -> Ref<'_, Writers> {
        Ref::map(self.shared.drawn.borrow(), |drawn| &drawn.writers)
    }

    pub fn set_live(&mut self, channel: &str, live: Live, cx: &mut Context<Self>) -> bool {
        self.bind_live(channel, live, false, cx)
    }

    pub fn bind_live(&mut self, channel: &str, live: Live, rebound: bool, cx: &mut Context<Self>) -> bool {
        let Some(kept) = self.kept.lives.get(channel) else {
            return false;
        };
        self.shared.drawn.borrow_mut().writers.enable(channel, !live.read_only && !live.unknown, rebound);
        if *kept.read(cx) != live {
            kept.update(cx, |kept, cx| {
                *kept = live;
                cx.notify();
            });
            cx.notify();
        }
        true
    }

    pub fn toasts(&self) -> Option<Entity<Toasts>> {
        self.kept.toasts.as_ref().map(|toasted| toasted.entity.clone())
    }

    pub fn focus_box_once_drawn(&mut self, cx: &mut Context<Self>) {
        self.autofocus.request();
        cx.notify();
    }

    pub fn input(&self, key: &str) -> Option<Entity<Input>> {
        self.kept.inputs.get(key).map(|kept| kept.entity.clone())
    }

    pub fn list(&self, id: &str) -> Option<Entity<List>> {
        self.kept.lists.get(id).and_then(|kept| kept.entity.list())
    }

    pub fn grid(&self, id: &str) -> Option<Entity<Grid>> {
        self.kept.lists.get(id).and_then(|kept| kept.entity.grid())
    }

    pub fn table(&self, id: &str) -> Option<Entity<Table>> {
        self.kept.tables.get(id).map(|kept| kept.entity.clone())
    }

    pub fn timeline(&self, id: &str) -> Option<Entity<Timeline>> {
        self.kept.timelines.get(id).map(|kept| kept.entity.clone())
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        leaving::forget_gone(&mut self.shared.ghosts.borrow_mut(), cx.background_executor().now());
        self.shared.moving.set(0);
        let at = At::top(&self.shared);
        let tree = self.tree.clone().map(|tree| draw::node(&tree, draw::ROOT.into(), &at, window, cx));
        let measured = self.measured(window, cx);
        let page = div().id(("page", cx.entity_id())).relative().w_full().min_w_0().flex().flex_col().children(tree).children(measured);
        if self.shared.is_plain.get() {
            return scope(Rc::new(Theme::of(cx).plainly()), page).into_any_element();
        }
        page.into_any_element()
    }
}
