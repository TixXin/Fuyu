use gpui::{Context, SharedString, Window};
use serde::Deserialize;

use super::{SettingsWindow, conditions};
use crate::{
    Word, commands, deputy,
    pages::{self, CHANGED, MARKET, Now, OVERVIEW, PLUGINS, PROVIDERS, SHORTCUTS, UPDATES},
    spec,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    Overview,
    Page(&'static str),
    Plugin(String),
    Field {
        page: &'static str,
        plugin: Option<String>,
        key: String,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    requested_at: u64,
    section: String,
    plugin: Option<String>,
    tab: Option<String>,
    key: Option<String>,
    market_detail: Option<String>,
}

impl Target {
    pub fn take_focus(stored: &mut Option<String>, now_ms: u64) -> Option<Self> {
        let request: Request = serde_json::from_str(&stored.take()?).ok()?;
        if now_ms.checked_sub(request.requested_at)? >= 10_000 {
            return None;
        }
        let mut page = pages::find(&request.section).map(|page| page.id);
        if page == Some(UPDATES) {
            page = match request.tab.as_deref() {
                Some("plugins") => Some(PLUGINS),
                Some("help") => Some(pages::TROUBLE),
                _ => Some(UPDATES),
            };
        }
        let plugin = request.plugin.or(request.market_detail).filter(|id| !id.is_empty());
        let key = request.key.unwrap_or_default();
        if plugin.is_some() && !matches!(page, Some(MARKET | SHORTCUTS | PROVIDERS)) {
            page = Some(PLUGINS);
        }
        if key.is_empty() && plugin.is_none() {
            return page.map(Self::Page);
        }
        Some(Self::Field { page: page.unwrap_or(OVERVIEW), plugin, key })
    }

    fn parts(self) -> (&'static str, Option<String>, String) {
        let (page, plugin, key) = match self {
            Self::Overview => (OVERVIEW, None, String::new()),
            Self::Page(page) => (page, None, String::new()),
            Self::Plugin(plugin) => (PLUGINS, Some(plugin), String::new()),
            Self::Field { page, plugin, key } => (page, plugin, key),
        };
        let page = pages::find(page).map_or(OVERVIEW, |page| page.id);
        if page == PLUGINS && plugin.as_deref() == Some(deputy::KEY) {
            return (PROVIDERS, None, key);
        }
        (page, plugin, key)
    }
}

fn resolve(
    now: &Now,
    page: &'static str,
    plugin: Option<&str>,
    key: &str,
) -> Option<(&'static str, SharedString)> {
    if key.is_empty() {
        return None;
    }
    let key = match (page, plugin) {
        (SHORTCUTS, Some(id)) => {
            let name = commands::parts(key).map_or(key, |(_, name)| name);
            commands::key(id, name)
        }
        (PLUGINS, Some(id)) => {
            let name = spec::parts(key).map_or(key, |(_, name)| name);
            spec::key(id, name)
        }
        _ => SharedString::from(key.to_owned()),
    };
    let listed = pages::all().filter(|item| item.id != CHANGED && item.is_listed(now.facts));
    let mut candidates = listed.collect::<Vec<_>>();
    candidates.sort_by_key(|item| item.id != page);
    let parent = conditions::redirect(&key, now);
    let mut prerequisite = None;
    for item in candidates {
        for field in item.sections(now).into_iter().flat_map(|section| section.fields) {
            let bare = plugin.is_none() && field.key.split_once('/').is_some_and(|(_, path)| path == key.as_ref());
            if field.key == key || (bare && item.id != PLUGINS) {
                return Some((item.id, field.key));
            }
            if parent.as_ref() == Some(&field.key) {
                prerequisite = Some((item.id, field.key));
            }
        }
    }
    prerequisite
}

impl SettingsWindow {
    pub fn go(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.changes += 1;
        let (page, plugin, key) = target.parts();
        if page == PLUGINS && plugin.as_deref().is_some_and(|id| !self.facts.has_plugin(id)) {
            self.loaded = false;
        }
        self.turn(page, plugin.clone(), window, cx);
        self.landing = Some((page, plugin, key));
        self.reload(window, cx);
    }

    pub(super) fn land(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.shown().is_listed(&self.facts) {
            self.turn(OVERVIEW, None, window, cx);
            return;
        }
        let Some((mut page, mut plugin, key)) = self.landing.take() else {
            return;
        };
        let field = resolve(&self.now(), page, plugin.as_deref(), &key);
        if let Some((owner, ref field)) = field {
            page = owner;
            plugin = if page == PLUGINS {
                spec::parts(field).map(|(id, _)| id.to_owned())
            } else {
                None
            };
        }
        if page == PLUGINS
            && let Some(id) = &plugin
            && !self.facts.has_plugin(id)
        {
            self.turn(MARKET, plugin, window, cx);
            self.problem = Some(Word::NoLongerInstalled.shared(self.lang));
            return;
        }
        if self.page != page || self.first != plugin
            || (page == PLUGINS && plugin.is_some() && self.chosen != plugin)
        {
            self.turn(page, plugin, window, cx);
        }
        self.show_name(cx);
        if let Some((_, field)) = field {
            self.opened = None;
            self.point_at(field, window, cx);
        } else if !key.is_empty() {
            self.problem = Some(Word::NotVisible.shared(self.lang));
        }
    }

    pub(super) fn point_at(&mut self, field: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let scroll = self.scroll.clone();
        self.form.update(cx, |form, cx| form.point(field, Some(scroll), cx));
        window.focus(&self.handle, cx);
    }
}
