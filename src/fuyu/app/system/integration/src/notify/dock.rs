use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use app_system_base::{Result, contract::Out, flow::Latest, subscription::Subscription};
use fuyu_system_integration::notify::{Access, Badge, Badges};

use super::{
    marks::{Icon, Mark, same_path},
    watchers::Watchers,
};

pub(super) const EVERY: Duration = Duration::from_secs(3);
const FIND_AGAIN_AFTER: u32 = 10;

pub trait Dock: Send + Sync + 'static {
    fn access(&self) -> Access;
    fn ask(&self) -> Result<Access>;
    fn path(&self, app: &str) -> Option<String>;
    fn is_running(&self, app: &str) -> bool;
    fn icons(&self, wanted: &dyn Fn(&str) -> bool) -> Option<Vec<Icon>>;
}

struct Watcher {
    apps: Vec<String>,
    latest: Arc<Latest<Badges>>,
}

#[derive(Default)]
struct App {
    path: Option<String>,
    looks: u32,
    mark: Mark,
}

#[derive(Default)]
struct Book {
    apps: HashMap<String, App>,
    was_read: bool,
}

pub(super) struct DockWatch {
    dock: Arc<dyn Dock>,
    watchers: Watchers<Watcher>,
    book: Mutex<Book>,
}

impl DockWatch {
    pub fn new(dock: Arc<dyn Dock>, every: Duration) -> Arc<Self> {
        Arc::new(Self {
            dock,
            watchers: Watchers::new(every),
            book: Mutex::default(),
        })
    }

    pub fn access(&self) -> Access {
        self.dock.access()
    }

    pub fn ask(&self) -> Result<Access> {
        match self.dock.access() {
            Access::Denied | Access::Undecided => self.dock.ask(),
            settled => Ok(settled),
        }
    }

    pub fn watch(self: &Arc<Self>, wanted: Vec<String>, out: Out<Badges>) -> Subscription {
        let mut apps: Vec<String> = Vec::with_capacity(wanted.len());
        for app in wanted {
            if !app.is_empty() && !apps.contains(&app) {
                apps.push(app);
            }
        }
        let watcher = Watcher {
            apps,
            latest: Latest::new(out),
        };
        let looking = Arc::clone(self);
        let id = self.watchers.join(watcher, move || looking.look());
        let left = Arc::clone(self);
        Subscription::new(move || left.watchers.leave(id))
    }

    pub fn look(&self) {
        let watchers = self.watchers.all();
        let mut book = self.book.lock().unwrap_or_else(PoisonError::into_inner);
        let access = self.dock.access();
        if access == Access::Allowed {
            self.read(&watchers, &mut book);
            if !book.was_read {
                return;
            }
        } else {
            *book = Book::default();
        }
        for watcher in watchers {
            let badges = watcher.apps.iter().filter_map(|app| book.badge(app));
            watcher.latest.publish(Badges {
                access,
                badges: badges.collect(),
            });
        }
    }

    fn read(&self, watchers: &[Arc<Watcher>], book: &mut Book) {
        let watched = |app: &str| {
            let mut all = watchers.iter().flat_map(|watcher| &watcher.apps);
            all.any(|watched| watched == app)
        };
        book.apps.retain(|app, _| watched(app));
        for name in watchers.iter().flat_map(|watcher| &watcher.apps) {
            if !book.apps.contains_key(name) {
                book.apps.insert(name.clone(), App::default());
            }
        }
        for (name, app) in &mut book.apps {
            if app.looks.is_multiple_of(FIND_AGAIN_AFTER) {
                app.path = self.dock.path(name);
            }
            app.looks = app.looks.wrapping_add(1);
        }
        let paths: Vec<&String> = book
            .apps
            .values()
            .filter_map(|app| app.path.as_ref())
            .collect();
        let icons = self
            .dock
            .icons(&|path| paths.iter().any(|wanted| same_path(wanted, path)));
        book.was_read |= icons.is_some();
        for (name, app) in &mut book.apps {
            let running = self.dock.is_running(name);
            app.mark
                .see(name, app.path.as_deref(), running, icons.as_deref());
        }
    }

    #[cfg(test)]
    pub fn is_polling(&self) -> bool {
        self.watchers.is_polling()
    }
}

impl Book {
    fn badge(&self, app: &str) -> Option<Badge> {
        self.apps.get(app)?.mark.badge().cloned()
    }
}
