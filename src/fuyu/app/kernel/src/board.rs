use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use fuyu_api::{Point, Surface};
use serde_json::value::RawValue;

use crate::lock;

#[derive(Debug, Clone)]
pub struct Placed {
    pub plugin: Arc<str>,
    pub surface: Surface,
    pub content: Arc<RawValue>,
    pub revision: u64,
    pub by_user: bool,
}

struct Stored {
    content: Arc<RawValue>,
    revision: u64,
    run: u64,
    by_user: bool,
}

#[derive(Default)]
struct Table {
    revision: u64,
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
    ) -> Result<(), String> {
        let mut table = lock(&self.0);
        let key = (Arc::clone(plugin), surface.clone());
        if !table.all.contains_key(&key) {
            let there = table
                .all
                .keys()
                .filter(|(owner, other)| owner == plugin && other.point == surface.point)
                .count();
            let most = most(surface.point);
            if there >= most {
                return Err(format!(
                    "{} takes {most} at most, so {} is left out",
                    surface.point.name(),
                    surface.id
                ));
            }
        }
        table.revision += 1;
        let revision = table.revision;
        table.all.insert(
            key,
            Stored {
                content,
                revision,
                run,
                by_user,
            },
        );
        Ok(())
    }

    pub fn remove(&self, plugin: &Arc<str>, surface: &Surface) -> bool {
        lock(&self.0)
            .all
            .remove(&(Arc::clone(plugin), surface.clone()))
            .is_some()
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
