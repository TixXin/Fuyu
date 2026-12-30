mod places;

use std::{collections::HashMap, rc::{Rc, Weak}};

use fuyu_view::{Menu, MenuGroup, Node};
use gpui::{EntityId, SharedString};

use super::{Kept, Renew};

type Row = Option<(SharedString, SharedString)>;
type Path = Vec<Step>;

#[derive(Clone, Hash, Eq, PartialEq)]
enum Step {
    KeyedStack(SharedString, Option<bool>),
    Stack { name: SharedString, title: SharedString, action: SharedString, open: Option<bool> },
    Menu(String, String),
    Child(usize, usize),
    Popover(String, bool),
    Input(String, bool),
    Empty(EntityId),
    Row(EntityId, usize),
    Moment(EntityId),
    Part(&'static str),
    Cell(EntityId, String),
}

#[derive(Hash, Eq, PartialEq)]
struct Place {
    row: Row,
    site: Site,
}

#[derive(Hash, Eq, PartialEq)]
enum Site {
    Original(Path),
    TableCopy(SharedString, String, String),
}

struct Declaration<T> {
    path: Path,
    menu: T,
}

struct MenuTicket {
    number: u64,
    row: Row,
    declarations: Vec<Declaration<Rc<Menu>>>,
}

#[derive(Default)]
pub(crate) struct Menus {
    serial: u64,
    live: HashMap<Place, Rc<MenuTicket>>,
    sites: HashMap<usize, Weak<MenuTicket>>,
}

fn update_checks(before: &mut [MenuGroup], after: &[MenuGroup]) {
    for (left, right) in before.iter_mut().zip(after) {
        for (a, b) in left.items.iter_mut().zip(&right.items) {
            if a.stays && a.checked.is_some() && b.checked.is_some() {
                a.checked = b.checked;
            }
            update_checks(&mut a.inside, &b.inside);
        }
    }
}

fn same_choices(before: &Menu, after: &Menu) -> bool {
    if before.find(|item| item.stays && item.checked.is_some()).is_none() {
        return before == after;
    }
    let mut before = before.clone();
    update_checks(&mut before.groups, &after.groups);
    &before == after
}

impl MenuTicket {
    fn matches(&self, next: &[Declaration<&Menu>], same: fn(&Menu, &Menu) -> bool) -> bool {
        self.declarations.len() == next.len() && self.declarations.iter().zip(next).all(|(a, b)| {
            a.path == b.path && same(&a.menu, b.menu)
        })
    }
}

impl Menus {
    pub fn ticket(&self, made: &Menu, row: &Row, cell: Option<&SharedString>) -> Option<(u64, Weak<Menu>)> {
        let addr = std::ptr::from_ref(made).addr();
        let ticket = match self.sites.get(&addr) {
            Some(site) => site.upgrade()?,
            None => {
                let site = Site::TableCopy(cell?.clone(), made.name.clone(), made.label.clone());
                self.live.get(&Place { row: row.clone(), site })?.clone()
            }
        };
        if ticket.row != *row {
            return None;
        }
        let declaration = ticket.declarations.iter().find(|one| one.menu.as_ref() == made)?;
        Some((ticket.number, Rc::downgrade(&declaration.menu)))
    }

    pub fn forget_rows(&mut self, list: &str) {
        self.live.retain(|place, _| place.row.as_ref().is_none_or(|(name, _)| name != list));
        self.sites.retain(|_, ticket| ticket.strong_count() > 0);
    }

    pub(super) fn rebuild(&mut self, tree: Option<&Node>, kept: &Kept, popovers: &HashMap<usize, Rc<Node>>, renew: &Renew) {
        self.sites.clear();
        let Some(tree) = tree else {
            self.live.clear();
            return;
        };
        let places = places::collect(tree, kept, popovers, renew, self);
        let mut live = HashMap::with_capacity(places.len());
        for (place, next) in places {
            let address = match (&place.site, next.as_slice()) {
                (Site::Original(_), [one]) => Some(std::ptr::from_ref(one.menu).addr()),
                _ => None,
            };
            let ticket = match self.live.remove(&place) {
                Some(old) if old.matches(&next, Menu::eq) => old,
                old => {
                    let number = match old.filter(|old| old.matches(&next, same_choices)) {
                        Some(old) => old.number,
                        None => {
                            self.serial += 1;
                            self.serial
                        }
                    };
                    let declarations = next.into_iter().map(|one| Declaration { path: one.path, menu: Rc::new(one.menu.clone()) }).collect();
                    Rc::new(MenuTicket { number, row: place.row.clone(), declarations })
                }
            };
            if let Some(addr) = address {
                self.sites.insert(addr, Rc::downgrade(&ticket));
            }
            live.insert(place, ticket);
        }
        self.live = live;
    }
}
