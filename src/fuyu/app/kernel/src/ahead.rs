use std::{
    any::Any,
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex},
};

use crate::{caught::words, lock, package::Package, shared::Shared};

pub(crate) type Held = Box<dyn Any + Send>;
pub(crate) type Listener = Arc<dyn Fn() -> Result<Held, String> + Send + Sync>;

#[derive(Default)]
pub(crate) struct Ahead(Mutex<BTreeMap<String, Option<Held>>>);

impl Shared {
    fn wanted_ahead(&self) -> BTreeMap<String, Arc<str>> {
        let on: Vec<(Arc<str>, Arc<Package>)> = {
            let book = lock(&self.book);
            let on = book.packages.iter().filter(|(id, _)| book.roster.on(id));
            on.map(|(id, package)| (Arc::clone(id), Arc::clone(package)))
                .collect()
        };
        let mut wanted = BTreeMap::new();
        for (id, package) in on {
            let names: Vec<&str> = package.listens().collect();
            if !names.is_empty() && self.is_needed(&package) {
                for name in names {
                    wanted.insert(name.to_owned(), Arc::clone(&id));
                }
            }
        }
        wanted
    }

    pub fn listen_ahead(&self) {
        let mut held = lock(&self.ahead.0);
        let wanted = self.wanted_ahead();
        held.retain(|name, _| wanted.contains_key(name));
        for (name, plugin) in wanted {
            if held.get(&name).is_some_and(Option::is_some) {
                continue;
            }
            let listener = lock(&self.systems).listeners.get(name.as_str()).cloned();
            let started = listener.map_or_else(
                || Err("nothing of that name can be listened to".to_owned()),
                |listener| {
                    catch_unwind(AssertUnwindSafe(|| listener()))
                        .unwrap_or_else(|panic| Err(words(&*panic)))
                },
            );
            let failed = started.as_ref().err().cloned();
            let known = held.insert(name.clone(), started.ok()).is_some();
            if let Some(error) = failed.filter(|_| !known) {
                self.trouble(
                    Some(&plugin),
                    format!("{name} is not listened to before it starts: {error}"),
                );
            }
        }
    }
}
