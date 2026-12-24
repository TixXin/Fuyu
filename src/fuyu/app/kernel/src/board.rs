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
}

struct Stored {
    content: Arc<RawValue>,
    revision: u64,
    run: u64,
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
    }
}

impl Board {
    pub fn put(
        &self,
        plugin: &Arc<str>,
        surface: &Surface,
        content: Arc<RawValue>,
        run: u64,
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

    pub fn drop_older(&self, plugin: &str, run: u64) -> Vec<Surface> {
        let mut gone = Vec::new();
        lock(&self.0).all.retain(|(owner, surface), stored| {
            let keep = **owner != *plugin || stored.run >= run;
            if !keep {
                gone.push(surface.clone());
            }
            keep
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
        })
        .collect()
    }
}
