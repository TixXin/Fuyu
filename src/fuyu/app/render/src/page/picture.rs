use std::{collections::{BTreeMap, HashMap}, ops::Range, rc::Rc};

use app_kit::Live;
use fuyu_view::{List, Node, ROWS_PER_ASK, Row, text};
use gpui::{AnyElement, App, AppContext, Context, Entity, EntityId, IntoElement, Subscription, Window};

use super::{Kept, Page};
use crate::at::Resolved;

#[derive(Clone, Default)]
struct Changes {
    stale: bool,
    rows: BTreeMap<usize, Rc<Row>>,
}

#[derive(Default)]
pub(super) struct Frames {
    revision: u64,
    valid: bool,
    lists: Rc<HashMap<String, Changes>>,
}

impl Frames {
    pub(super) fn replace(&mut self) {
        self.valid = true;
        self.revision += 1;
        self.lists = Rc::default();
    }

    pub(super) fn received(&mut self, name: &str, range: Range<usize>, kept: &Kept) {
        let Some(list) = kept.lists.get(name) else { return };
        let end = range.end.min(ROWS_PER_ASK as usize);
        if !self.valid || range.start >= end {
            return;
        }
        let changes = Rc::make_mut(&mut self.lists).entry(name.to_owned()).or_default();
        changes.rows.extend(list.rows.range(range.start..end).map(|(&index, held)| (index, held.row.clone())));
        self.revision += 1;
    }

    pub(super) fn discard_rows(&mut self, name: &str) {
        let empty = Changes { stale: true, ..Changes::default() };
        Rc::make_mut(&mut self.lists).insert(name.to_owned(), empty);
        self.revision += 1;
    }
}

#[derive(Clone)]
pub struct PagePicture {
    source: EntityId,
    revision: u64,
    tree: Rc<Node>,
    lists: Rc<HashMap<String, Changes>>,
    live: Vec<(String, Live)>,
    resolved: Rc<Resolved>,
    tallest: f32,
}

struct CopyOfPage {
    revision: u64,
    view: Entity<Page>,
    _watch: Option<Subscription>,
}

impl Page {
    pub fn forget_picture(&mut self, cx: &mut Context<Self>) {
        if self.frames.valid {
            self.frames.valid = false;
            self.frames.lists = Rc::default();
            cx.notify();
        }
    }

    pub fn picture_of(real: &Entity<Self>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let frame = PagePicture::of(real, cx)?;
        Some(frame.draw(Some(real), window, cx))
    }
}

impl PagePicture {
    pub fn of(real: &Entity<Page>, cx: &App) -> Option<Self> {
        let page = real.read(cx);
        if page.shared.still || !page.frames.valid {
            return None;
        }
        let live = page.kept.lives.iter().map(|(name, entity)| {
            let mut value = entity.read(cx).clone();
            value.read_only = true;
            (name.clone(), value)
        }).collect();
        Some(Self {
            source: real.entity_id(),
            revision: page.frames.revision,
            tree: page.tree.clone()?,
            lists: page.frames.lists.clone(),
            live,
            resolved: page.shared.resolved.borrow().clone(),
            tallest: page.tallest,
        })
    }

    pub fn element(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        self.draw(None, window, cx)
    }

    fn draw(&self, source: Option<&Entity<Page>>, window: &mut Window, cx: &mut App) -> AnyElement {
        let slot = window.use_keyed_state(("plugin-picture", self.source), cx, |window, cx| {
            let watch = source.map(|real| cx.observe(real, |_: &mut CopyOfPage, _, cx| cx.notify()));
            CopyOfPage { revision: self.revision, view: self.make(window, cx), _watch: watch }
        });
        let view = slot.update(cx, |copy, cx| {
            if copy.revision != self.revision || !Rc::ptr_eq(&copy.view.read(cx).shared.resolved.borrow(), &self.resolved) {
                copy.view = self.make(window, cx);
                copy.revision = self.revision;
            }
            copy.view.clone()
        });
        if !self.live.is_empty() {
            view.update(cx, |page, cx| {
                for (name, value) in &self.live {
                    page.set_live(name, value.clone(), cx);
                }
            });
        }
        view.into_any_element()
    }

    fn make(&self, window: &mut Window, cx: &mut App) -> Entity<Page> {
        let mut tree = self.tree.as_ref().clone();
        self.prepare(&mut tree);
        cx.new(|cx| {
            let mut page = Page::with_sender(None).list_height(self.tallest);
            page.shared.resolved.replace(self.resolved.clone());
            page.set(tree, window, cx);
            page
        })
    }

    fn list(&self, list: &mut List) {
        let changes = self.lists.get(&list.id);
        let mut original = std::mem::take(&mut list.rows).into_iter();
        let stale = changes.is_some_and(|changes| changes.stale);
        for index in 0..(list.total.min(ROWS_PER_ASK) as usize) {
            let given = original.next().filter(|_| !stale);
            let newer = changes.and_then(|changes| changes.rows.get(&index));
            let Some(mut row) = newer.map(|row| row.as_ref().clone()).or(given) else { break };
            row.menu = None;
            row.files.clear();
            let slots = [row.lead.as_deref_mut(), row.extra.as_deref_mut()];
            for node in slots.into_iter().flatten().chain(&mut row.meta).chain(&mut row.trail).chain(&mut row.below).chain(&mut row.children) {
                self.prepare(node);
            }
            list.rows.push(row);
        }
        if list.rows.is_empty() && list.total > 0 {
            list.empty = Some(Box::new(text("…").dim().into()));
        } else if let Some(empty) = &mut list.empty {
            self.prepare(empty);
        }
        list.total = list.rows.len() as u32;
        let mut left = list.total;
        list.groups.retain_mut(|group| {
            if group.count > left {
                group.badge.get_or_insert_with(|| group.count.to_string());
                group.count = left;
            }
            left -= group.count;
            group.count != 0
        });
        list.keys_from = None;
        list.digits = None;
        list.sorts = false;
        list.renames = false;
        list.peeks = false;
        list.takes = false;
    }

    fn prepare(&self, node: &mut Node) {
        match node {
            Node::Stack(stack) => {
                stack.children.retain(|child| !matches!(child, Node::Toast(_)));
                for child in &mut stack.children {
                    self.prepare(child);
                }
            }
            Node::List(list) => self.list(list),
            Node::Input(input) => {
                input.autofocus = false;
                input.history = false;
                for slot in [&mut input.before, &mut input.after].into_iter().flatten() {
                    self.prepare(slot);
                }
            }
            Node::Textarea(area) => {
                area.autofocus = false;
                area.history = false;
            }
            Node::Table(table) => {
                for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells).chain(&mut table.totals) {
                    if let Some(child) = &mut cell.node {
                        self.prepare(child);
                    }
                }
                if let Some(empty) = &mut table.empty {
                    self.prepare(empty);
                }
            }
            Node::Timeline(timeline) => {
                for moment in &mut timeline.moments {
                    for child in moment.meta.iter_mut().chain(&mut moment.inside) {
                        self.prepare(child);
                    }
                }
                if let Some(empty) = &mut timeline.empty {
                    self.prepare(empty);
                }
            }
            Node::Popover(popover) => {
                *node = popover.trigger.as_ref().clone();
                self.prepare(node);
            }
            Node::Preview(preview) => self.prepare(&mut preview.content),
            Node::Image(image) if image.asset.starts_with("https://") => *node = text(image.name.clone()).dim().into(),
            Node::Text(words) => words.selectable = false,
            Node::Toast(_) => *node = fuyu_view::Stack::new().into(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use app_kit::{form::FormEvent, input::InputSent, list::ListEvent};
    use fuyu_api::Edit;
    use fuyu_view::{Action, Control, Field, Section, column, form, input, list, row_item};
    use gpui::TestAppContext;

    use super::*;
    use crate::{Event, at::At};

    #[gpui::test]
    fn late_control_events_in_a_picture_cannot_drive_the_real_page(cx: &mut TestAppContext) {
        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let events = Rc::new(RefCell::new(Vec::new()));
        let sent = events.clone();
        let (_, cx) = cx.add_window_view(|_, _| Page::new(|_| {}));
        let (real, copy) = cx.update(|window, cx| {
            let real = cx.new(|_| Page::new(move |event| sent.borrow_mut().push(event)));
            let fields = form([Section::new(vec![Field::new("save", "保存", Control::button("保存".into()))])]).on("set");
            let tree = column([
                Node::from(input("query", "查找").value("原文").autofocus().submit("submit")),
                fields.into(),
                list("items", 500).into(),
            ]);
            real.update(cx, |page, cx| page.set(tree.into(), window, cx));
            let copy = PagePicture::of(&real, cx).unwrap().make(window, cx);
            (real, copy)
        });
        cx.update(|window, cx| {
            let editor = copy.read(cx).input("query").unwrap();
            let items = copy.read(cx).list("items").unwrap();
            let form = copy.read(cx).shared.drawn.borrow().forms.values().next().unwrap().clone();
            assert_ne!(real.read(cx).input("query").unwrap().entity_id(), editor.entity_id());
            assert_ne!(real.read(cx).list("items").unwrap().entity_id(), items.entity_id());
            assert!(!editor.read(cx).wants_focus());
            let at = At::top(&copy.read(cx).shared);
            at.press(&Action::of(&"open"), "seal");
            at.link("https://example.org");
            at.drive("sound", 1.0, true);
            editor.update(cx, |_, cx| cx.emit(InputSent::Entered("副本".into())));
            form.update(cx, |_, cx| cx.emit(FormEvent::Press("save".into())));
            items.update(cx, |_, cx| cx.emit(ListEvent::Need(0..40)));
            assert!(!copy.update(cx, |page, cx| page.edit("query", Edit::Clear, window, cx)));
        });
        cx.run_until_parked();
        assert!(events.borrow().is_empty());
        cx.update(|window, cx| {
            let editor = real.read(cx).input("query").unwrap();
            assert_eq!(editor.read(cx).text(cx), "原文");
            assert!(real.update(cx, |page, cx| page.edit("query", Edit::Set("新值".into()), window, cx)));
            assert_eq!(editor.read(cx).text(cx), "新值");
            let list = real.read(cx).list("items").unwrap();
            list.update(cx, |_, cx| cx.emit(ListEvent::Need(0..40)));
        });
        cx.run_until_parked();
        assert!(events.borrow().iter().any(|event| matches!(event, Event::Rows { from: 0, to: 40, .. })));
    }

    #[gpui::test]
    fn only_rows_received_for_the_current_tree_are_pictured(cx: &mut TestAppContext) {
        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let (_, cx) = cx.add_window_view(|_, _| Page::new(|_| {}));
        cx.update(|window, cx| {
            let real = cx.new(|_| Page::new(|_| {}));
            let row = |key| row_item("one", "第一行").extra(input(key, "回复"));
            let initial = list("items", 200).with_rows(vec![row("before")]);
            real.update(cx, |page, cx| page.set(initial.into(), window, cx));
            let picture = |window: &mut Window, cx: &mut App| PagePicture::of(&real, cx).unwrap().make(window, cx);
            assert!(picture(window, cx).read(cx).input("before").is_some());
            real.update(cx, |page, cx| {
                assert!(page.rows_changed("items", cx));
            });
            assert!(picture(window, cx).read(cx).input("before").is_none());
            real.update(cx, |page, cx| {
                assert!(page.put_rows("items", 0, vec![row("after")], window, cx));
            });
            assert!(picture(window, cx).read(cx).input("after").is_some());
            real.update(cx, Page::forget_picture);
            assert!(PagePicture::of(&real, cx).is_none());
            real.update(cx, |page, cx| page.set(list("items", 200).into(), window, cx));
            assert!(picture(window, cx).read(cx).input("after").is_none());
        });
    }
}
