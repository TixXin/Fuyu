use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use fuyu_api::{Closed, DeliveryState, Point, Surface};
use serde_json::value::RawValue;

use crate::{Kernel, lock, unit::Msg};

#[derive(Debug, Clone)]
pub struct Placed {
    pub plugin: Arc<str>,
    pub surface: Surface,
    pub content: Arc<RawValue>,
    pub revision: u64,
    pub by_user: bool,
}

struct Stored {
    delivery: Option<DeliveryState>,
    acted: bool,
    content: Arc<RawValue>,
    revision: u64,
    run: u64,
    by_user: bool,
}

#[derive(Default)]
struct Table {
    revision: u64,
    notices: BTreeMap<(Arc<str>, Surface), u64>,
    all: BTreeMap<(Arc<str>, Surface), Stored>,
}

#[derive(Default)]
pub(crate) struct Board(Mutex<Table>);

pub const fn most(point: Point) -> usize {
    match point {
        Point::Header | Point::Center | Point::Hover | Point::Tray => 1,
        Point::IslandPage | Point::Collapsed | Point::Line | Point::Onboarding => 2,
        Point::SideDock | Point::Settings => 4,
        Point::Banner | Point::Widget | Point::Window => 8,
        Point::Unknown => 0,
    }
}

impl Board {
    pub fn put(
        &self,
        plugin: &Arc<str>,
        surface: &Surface,
        content: Arc<RawValue>,
        run: u64,
        by_user: bool,
    ) -> Result<Option<u64>, (u64, String)> {
        let mut table = lock(&self.0);
        table.revision += 1;
        let revision = table.revision;
        let key = (Arc::clone(plugin), surface.clone());
        if table.notices.contains_key(&key) {
            return Err((revision, "this notification is already on the system".into()));
        }
        if !table.all.contains_key(&key) {
            let there = table
                .all
                .keys()
                .filter(|(owner, other)| owner == plugin && other.point == surface.point)
                .count();
            let most = most(surface.point);
            if there >= most {
                return Err((revision, format!(
                    "{} takes {most} at most, so {} is left out",
                    surface.point.name(),
                    surface.id
                )));
            }
        }
        let before = table.all.insert(
            key,
            Stored {
                delivery: None,
                acted: false,
                content,
                revision,
                run,
                by_user,
            },
        );
        Ok(before.filter(|stored| stored.delivery.is_none()).map(|stored| stored.revision))
    }

    pub fn remove(&self, plugin: &Arc<str>, surface: &Surface) -> Option<(u64, bool)> {
        lock(&self.0)
            .all
            .remove(&(Arc::clone(plugin), surface.clone()))
            .map(|item| (item.revision, item.delivery.is_some()))
    }

    pub fn holds(&self, plugin: &str) -> bool {
        let table = lock(&self.0);
        table.all.keys().any(|(owner, _)| **owner == *plugin)
    }

    pub fn still(
        &self,
        plugin: &Arc<str>,
        surface: &Surface,
        content: &RawValue,
        run: u64,
    ) -> bool {
        let mut table = lock(&self.0);
        let there = table.all.get_mut(&(Arc::clone(plugin), surface.clone()));
        let same = there.filter(|stored| stored.content.get() == content.get());
        same.map(|stored| stored.run = run).is_some()
    }

    pub fn drop_older(
        &self,
        plugin: &str,
        run: u64,
        keep: &dyn Fn(&Surface) -> bool,
    ) -> Vec<Surface> {
        let mut gone = Vec::new();
        lock(&self.0).all.retain(|(owner, surface), stored| {
            let stays = **owner != *plugin || stored.run >= run || keep(surface);
            if !stays {
                gone.push(surface.clone());
            }
            stays
        });
        gone
    }

    pub fn at(&self, point: Point) -> Vec<Placed> {
        let table = lock(&self.0);
        let here = table
            .all
            .iter()
            .filter(|((_, surface), _)| surface.point == point);
        here.map(|((plugin, surface), stored)| Placed {
            plugin: Arc::clone(plugin),
            surface: surface.clone(),
            content: Arc::clone(&stored.content),
            revision: stored.revision,
            by_user: stored.by_user,
        })
        .collect()
    }
}

impl Kernel {
    pub fn reserve_notification(&self, plugin: &str, id: &str, seq: u64) -> bool {
        let mut table = lock(&self.0.board.0);
        let key = (Arc::from(plugin), Surface::new(Point::Banner, id));
        if table.all.contains_key(&key) || table.notices.contains_key(&key) {
            return false;
        }
        table.notices.insert(key, seq);
        true
    }

    pub fn release_notification(&self, plugin: &str, id: &str, seq: u64) {
        let mut table = lock(&self.0.board.0);
        let key = (Arc::from(plugin), Surface::new(Point::Banner, id));
        if table.notices.get(&key) == Some(&seq) {
            table.notices.remove(&key);
        }
    }

    pub fn banner_revision(&self, plugin: &str, id: &str) -> Option<u64> {
        let key = (Arc::from(plugin), Surface::new(Point::Banner, id));
        lock(&self.0.board.0).all.get(&key).map(|item| item.revision)
    }

    pub fn banner_delivery(&self, plugin: &str, id: &str, revision: u64, state: DeliveryState) {
        let surface = Surface::new(Point::Banner, id);
        let key = (Arc::from(plugin), surface.clone());
        let mut table = lock(&self.0.board.0);
        let Some(item) = table.all.get_mut(&key) else { return };
        if item.revision != revision || item.delivery == Some(state) || item.delivery == Some(DeliveryState::Shown) {
            return;
        }
        item.delivery = Some(state);
        if state == DeliveryState::Unavailable {
            table.all.remove(&key);
        }
        drop(table);
        self.0.send(plugin, Msg::Delivery { surface, revision, state });
    }

    pub fn take_banner_action(&self, plugin: &str, id: &str, revision: u64) -> bool {
        let key = (Arc::from(plugin), Surface::new(Point::Banner, id));
        let mut table = lock(&self.0.board.0);
        let Some(item) = table.all.get_mut(&key) else { return false };
        item.revision == revision && !std::mem::replace(&mut item.acted, true)
    }

    pub fn finish_banner(&self, plugin: &str, id: &str, revision: u64, why: Closed) {
        let surface = Surface::new(Point::Banner, id);
        let key = (Arc::from(plugin), surface.clone());
        let mut table = lock(&self.0.board.0);
        if table.all.get(&key).is_none_or(|item| item.revision != revision) {
            return;
        }
        let removed = table.all.remove(&key);
        drop(table);
        if removed.is_some_and(|item| item.delivery.is_none()) {
            self.0.send(plugin, Msg::Delivery {
                surface: surface.clone(), revision, state: DeliveryState::Unavailable,
            });
        }
        self.closed(plugin, surface, why);
    }
}
