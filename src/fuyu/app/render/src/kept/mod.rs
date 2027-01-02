mod area;
mod chat;
mod form;
mod input;
mod list;
mod menu;
mod row_drafts;
mod table;
mod timeline;
mod toast;
mod viewer;

use std::{collections::{HashMap, HashSet}, ops::Range, rc::Rc};

use app_kit::Live;
use gpui::{AppContext, Context, Entity, SharedString, Window};

use crate::{at::At, page::Page, walk::{Found, pop, walk, walk_empty, walk_moment, walk_row}};

pub(crate) use form::{FormKept, FormKey, Typed};
pub(crate) use input::{InputKept, Typing};
pub(crate) use list::{ListKept, Shown};
pub(crate) use menu::Menus;
pub(crate) use table::TableKept;
pub(crate) use timeline::TimelineKept;
use area::AreaKept;
use toast::Toasted;
use viewer::{ViewerKept, ViewerKey};

#[derive(Default)]
pub(crate) struct Kept {
    chats: HashMap<String, chat::ChatKept>,
    page_ids: HashSet<String>,
    row_drafts: row_drafts::RowDrafts,
    pub inputs: HashMap<String, InputKept>,
    pub forms: HashMap<FormKey, FormKept>,
    pub lists: HashMap<String, ListKept>,
    pub tables: HashMap<String, TableKept>,
    pub timelines: HashMap<String, TimelineKept>,
    pub lives: HashMap<String, Entity<Live>>,
    pub toasts: Option<Toasted>,
    pub areas: HashMap<String, AreaKept>,
    pub viewers: HashMap<ViewerKey, ViewerKept>,
}

impl Kept {
    pub(crate) fn chat_snapshots(&self) -> HashMap<String, fuyu_view::Chat> {
        self.chats.iter().filter_map(|(id, kept)| Some((id.clone(), kept.snapshot()?))).collect()
    }
}

pub(crate) enum Renew {
    All,
    Rows(SharedString, Range<usize>),
}

impl Drop for Page {
    fn drop(&mut self) {
        for kept in self.kept.forms.values_mut() {
            kept.let_go();
        }
        self.shared.drawn.take();
    }
}

impl Page {
    pub(crate) fn keep(&mut self, renew: &Renew, window: &mut Window, cx: &mut Context<Self>) {
        if let Renew::Rows(name, _) = renew
            && self.kept.lists.get(name.as_ref()).is_some_and(|list| !list.controls_changed)
        {
            return;
        }
        let tree = self.tree.clone();
        let all = matches!(renew, Renew::All);
        let top = At::top(&self.shared);
        let mut sources = Vec::new();
        let mut rows = Vec::new();
        let mut empties = Vec::new();
        for (name, list) in &self.kept.lists {
            empties.extend(list.empty.clone().map(|empty| (empty, None)));
            for (place, held) in list.rows.iter().filter(|(_, held)| held.stateful) {
                let new = match renew {
                    Renew::All => true,
                    Renew::Rows(changed, range) => changed == name && range.contains(place),
                };
                rows.push((SharedString::from(name.clone()), held.row.clone(), new));
            }
        }
        let mut moments = Vec::new();
        empties.extend(self.kept.tables.iter().filter_map(|(id, table)| Some((table.empty.clone()?, Some(id.clone())))));
        for (name, timeline) in &self.kept.timelines {
            empties.extend(timeline.empty.clone().map(|empty| (empty, None)));
            moments.extend(timeline.moments.iter().map(|moment| (SharedString::from(name.clone()), moment.clone())));
        }
        if let Some(tree) = &tree {
            walk(tree, &mut |found| sources.push((found, None, all)));
        }
        for (empty, table) in &empties {
            walk_empty(empty, table.as_deref(), &mut |found| sources.push((found, None, all)));
        }
        for (list, row, new) in &rows {
            let place = (list.clone(), SharedString::from(row.id.clone()));
            walk_row(row, &mut |found| sources.push((found, Some(place.clone()), *new)));
        }
        for (timeline, moment) in &moments {
            let place = (timeline.clone(), SharedString::from(moment.id.clone()));
            walk_moment(moment, &mut |found| sources.push((found, Some(place.clone()), all)));
        }

        let mut popped = Vec::new();
        for (found, row, new) in &sources {
            let mut contents = Vec::new();
            pop(found, &mut contents);
            popped.extend(contents.into_iter().map(|one| (one, row.clone(), *new)));
        }
        for (one, row, new) in &popped {
            walk(&one.content, &mut |found| sources.push((found, row.clone(), *new)));
        }
        let popovers = popped.iter().map(|(one, _, _)| (one.of, Rc::clone(&one.content))).collect();
        let input_slots = popped
            .iter()
            .filter_map(|(one, _, _)| Some((one.input_slot.clone()?, Rc::clone(&one.content))))
            .collect();
        let mut toasts = Vec::new();

        let mut chats = HashSet::new();
        let mut inputs = HashSet::new();
        let mut forms = HashSet::new();
        let mut lives = HashSet::new();
        let mut areas = HashSet::new();
        let mut viewers = HashSet::new();
        let mut has_menus = false;
        let mut counted = HashMap::<(Option<(SharedString, SharedString)>, String), usize>::new();
        let mut shown = HashMap::<(Option<(SharedString, SharedString)>, String), usize>::new();
        if !top.still {
            self.shared.drawn.borrow_mut().writers.rebuild(&sources);
        }
        self.shared.drawn.borrow_mut().forms.clear();
        self.shared.drawn.borrow_mut().viewers.clear();
        for (found, row, new) in sources {
            let at = At { row: row.clone(), ..top.clone() };
            let key = match &found {
                Found::Input(input) => Some(&input.key),
                Found::Textarea(area) => Some(&area.key),
                _ => None,
            };
            if let Some(key) = key
                && self.shared.typing.borrow().get(key).is_some_and(|old| old.row != row)
            {
                self.kept.inputs.remove(key);
                self.kept.areas.remove(key);
            }
            match found {
                Found::Menu => has_menus = true,
                Found::Input(input) => {
                    inputs.insert(input.key.clone());
                    self.keep_input(input, at, new.then_some(renew), window, cx);
                }
                Found::Form(form, _) => {
                    let ordinal = counted.entry((row.clone(), form.on.0.clone())).or_default();
                    let key = FormKey { row, action: form.on.0.clone(), ordinal: *ordinal };
                    *ordinal += 1;
                    forms.insert(key.clone());
                    let entity = self.keep_form(key, form, &at, new, window, cx);
                    self.shared.drawn.borrow_mut().forms.insert(std::ptr::from_ref(form).addr(), entity);
                }
                Found::Chat(chat) => {
                    chats.insert(chat.id.clone());
                    if new {
                        self.keep_chat(chat, cx);
                    }
                }
                Found::Channel(channel) => {
                    lives.insert(channel.to_owned());
                    self.kept.lives.entry(channel.to_owned()).or_insert_with(|| cx.new(|_| Live::default()));
                }
                Found::Toast(toast) if row.is_none() => toasts.push(toast),
                Found::Textarea(area) => {
                    areas.insert(area.key.clone());
                    self.keep_area(area, at, new, window, cx);
                }
                Found::Viewer(viewer) => {
                    let ordinal = shown.entry((row.clone(), viewer.name.clone())).or_default();
                    let key = ViewerKey { row, name: viewer.name.clone(), ordinal: *ordinal };
                    *ordinal += 1;
                    viewers.insert(key.clone());
                    let entity = self.keep_viewer(key, viewer, &at, new, cx);
                    self.shared.drawn.borrow_mut().viewers.insert(std::ptr::from_ref(viewer).addr(), entity);
                }
                Found::Slider(..) | Found::List(_) | Found::Table(_) | Found::Timeline(_) | Found::Popover(_) | Found::Toast(_) => {}
            }
        }
        self.kept.chats.retain(|key, _| chats.contains(key));
        self.keep_toasts(&toasts, cx);
        self.release_inputs(renew, &inputs, cx);
        self.feed_lists(cx);
        self.shared.typed.borrow_mut().retain(|one| forms.contains(&one.form));
        self.kept.areas.retain(|key, _| areas.contains(key));
        self.shared.typing.borrow_mut().retain(|key, _| inputs.contains(key) || areas.contains(key));
        self.kept.viewers.retain(|key, _| viewers.contains(key));
        self.kept.forms.retain(|key, kept| {
            let stays = forms.contains(key);
            if !stays {
                kept.let_go();
            }
            stays
        });
        self.kept.lives.retain(|channel, _| lives.contains(channel));
        let mut drawn = self.shared.drawn.borrow_mut();
        if !top.still {
            drawn.menus.rebuild(tree.as_deref().filter(|_| has_menus), &self.kept, &popovers, renew);
        }
        for (name, entity) in &self.kept.lives {
            let live = entity.read(cx);
            drawn.writers.enable(name, !live.read_only && !live.unknown, false);
        }
        drawn.chats = self.kept.chats.iter().map(|(key, kept)| (key.clone(), kept.entity.clone())).collect();
        drawn.inputs = self.kept.inputs.iter().map(|(key, kept)| (key.clone(), kept.entity.clone())).collect();
        drawn.lists = self.kept.lists.iter().map(|(name, kept)| (name.clone(), kept.entity.clone())).collect();
        drawn.tables = self.kept.tables.iter().map(|(name, kept)| (name.clone(), kept.entity.clone())).collect();
        drawn.timelines = self.kept.timelines.iter().map(|(name, kept)| (name.clone(), kept.entity.clone())).collect();
        drawn.lives = self.kept.lives.clone();
        drawn.popovers = popovers;
        drawn.input_slots = input_slots;
        drawn.areas = self.kept.areas.iter().map(|(key, kept)| (key.clone(), kept.entity.clone())).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fuyu_view::{List, button, row_item};
    use gpui::TestAppContext;

    #[gpui::test]
    fn dropping_a_page_releases_a_list_with_child_controls(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Page::new(|_| {}));
        let (list, shared) = cx.update(|window, cx| {
            let page = cx.new(|_| Page::new(|_| {}));
            page.update(cx, |page, cx| {
                let row = row_item("a", "甲").button(button("打开").on("open"));
                page.set(List::of("files", [row]).into(), window, cx);
                (page.list("files").expect("the list is kept").downgrade(), Rc::downgrade(&page.shared))
            })
        });
        cx.run_until_parked();
        assert!(list.upgrade().is_none());
        assert!(shared.upgrade().is_none());
    }
}
