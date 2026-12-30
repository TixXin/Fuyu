use std::{
    collections::BTreeSet,
    sync::{Arc, Weak},
};

use crate::{Kernel, lock, news::News, shared::Shared};

const HOOKS: &str = "hooks/";

#[derive(Clone)]
pub struct Deputies(Weak<Shared>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hooked {
    pub agent: String,
    pub taker: Option<Arc<str>>,
    pub able: Vec<Arc<str>>,
}

pub(crate) fn hooks_of(agent: &str) -> String {
    format!("{HOOKS}{agent}")
}

impl Deputies {
    pub fn now(&self) -> Option<Arc<str>> {
        self.0.upgrade()?.deputy()
    }

    pub fn taker(&self, agent: &str) -> Option<Arc<str>> {
        self.0.upgrade()?.hooked(agent).taker
    }

    pub fn head(&self, plugin: &str) -> Option<String> {
        let shared = self.0.upgrade()?;
        let book = lock(&shared.book);
        book.packages.get(plugin)?.manifest.part_of().map(str::to_owned)
    }
}

impl Shared {
    pub fn deputy(&self) -> Option<Arc<str>> {
        lock(&self.book).roster.deputy().map(Arc::from)
    }

    fn hooked(&self, agent: &str) -> Hooked {
        let book = lock(&self.book);
        let holders = book.roster.holders(&hooks_of(agent)).iter();
        let able: Vec<Arc<str>> = holders
            .filter(|id| book.roster.on(id))
            .filter_map(|id| book.packages.get(id.as_str()))
            .filter(|package| package.hooks().any(|name| name == agent) && book.has_head(&package.manifest))
            .map(|package| Arc::clone(&package.id))
            .collect();
        Hooked {
            agent: agent.to_owned(),
            taker: able.first().cloned(),
            able,
        }
    }
}

impl Kernel {
    pub fn deputy(&self) -> Option<Arc<str>> {
        self.0.deputy()
    }

    pub fn lapsed_deputy(&self) -> Option<Arc<str>> {
        lock(&self.0.book).roster.lapsed().map(Arc::from)
    }

    pub fn deputies(&self) -> Deputies {
        Deputies(Arc::downgrade(&self.0))
    }

    pub fn choose_deputy(&self, plugin: Option<&str>) -> Result<(), String> {
        let changing = self
            .0
            .changes
            .try_read()
            .map_err(|_| "a backup is in progress".to_owned())?;
        let chosen = lock(&self.0.book)
            .roster
            .change(|roster| roster.choose_deputy(plugin));
        drop(changing);
        if !chosen.map_err(|error| error.to_string())? {
            let plugin = plugin.unwrap_or_default();
            return Err(format!("{plugin} is not there or is off"));
        }
        self.0.tell(News::Plugins);
        Ok(())
    }

    pub fn hooks(&self) -> Vec<Hooked> {
        let agents: BTreeSet<String> = {
            let book = lock(&self.0.book);
            let all = book.packages.values().flat_map(|package| package.hooks());
            all.map(str::to_owned).collect()
        };
        agents.iter().map(|agent| self.0.hooked(agent)).collect()
    }

    pub fn choose_hooks(&self, agent: &str, plugin: &str) -> Result<(), String> {
        self.choose(&hooks_of(agent), plugin)
    }
}
