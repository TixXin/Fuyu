use gpui::{Context, SharedString, Window};

use super::{FreshSettings, pages, panels::Panel};
use crate::{
    Target, commands, deputy,
    pages::{CHANGED, MARKET, PLUGINS, PROVIDERS, SHORTCUTS},
    spec,
};

struct Stop {
    page: String,
    key: Option<SharedString>,
}

fn old_id(page: &str) -> &str {
    crate::pages::find(page).map_or(page, |page| page.id)
}

fn or_home(found: Option<&'static str>, old: &str) -> String {
    found.map_or_else(|| {
        log::warn!("the new settings window has no page for {old}");
        pages::HOME.to_owned()
    }, str::to_owned)
}

fn stop(target: &Target) -> Stop {
    let (page, plugin, key) = match target {
        Target::Overview => return Stop { page: pages::HOME.to_owned(), key: None },
        Target::Plugin(plugin) if plugin == deputy::KEY => return Stop { page: PROVIDERS.to_owned(), key: None },
        Target::Plugin(plugin) => return Stop { page: pages::plugin_page(plugin), key: None },
        Target::Page(page) => return Stop { page: or_home(pages::home_of(page), page), key: None },
        Target::Field { page, plugin, key } => (old_id(page), plugin.as_deref(), key.as_str()),
    };
    let named = |key: SharedString| (!key.is_empty()).then_some(key);
    let kept = || named(SharedString::from(key.to_owned()));
    match plugin {
        None if !key.is_empty() && pages::stays(pages::CLOSING, key) => Stop { page: pages::CLOSING.to_owned(), key: kept() },
        None => Stop { page: or_home(pages::home_of_field(page, key), page), key: kept() },
        Some(deputy::KEY) if page == PLUGINS => Stop { page: PROVIDERS.to_owned(), key: kept() },
        Some(plugin) if page == SHORTCUTS => {
            let name = commands::parts(key).map_or(key, |(_, name)| name);
            let key = (!name.is_empty()).then(|| commands::key(plugin, name));
            Stop { page: or_home(pages::home_of(page), page), key }
        }
        Some(_) if page == PROVIDERS || page == MARKET => Stop { page: or_home(pages::home_of(page), page), key: kept() },
        Some(plugin) => {
            let name = spec::parts(key).map_or(key, |(_, name)| name);
            let key = (!name.is_empty()).then(|| spec::key(plugin, name));
            Stop { page: pages::plugin_page(plugin), key }
        }
    }
}

fn needs_plugin(target: &Target) -> Option<&str> {
    let plugin = match target {
        Target::Plugin(plugin) => plugin,
        Target::Field { page, plugin: Some(plugin), .. } if old_id(page) != MARKET => plugin,
        _ => return None,
    };
    (plugin != deputy::KEY).then_some(plugin.as_str())
}

impl FreshSettings {
    pub fn visit(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.later = None;
        self.wanted = None;
        self.land(window, cx);
        let is_missing = needs_plugin(&target).is_some_and(|plugin| !self.loaded || !self.known.facts.has_plugin(plugin));
        if is_missing {
            self.later = Some(target);
        } else {
            self.turn_to(&target, window, cx);
        }
        self.reload(cx);
    }

    fn turn_to(&mut self, target: &Target, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(target, Target::Page(page) | Target::Field { page, plugin: None, .. } if *page == CHANGED) {
            self.sides.update(cx, |sides, cx| {
                if !sides.is_open() {
                    sides.toggle(cx);
                }
            });
            self.show(Panel::Changed, window, cx);
            return;
        }
        let Stop { page, key } = stop(target);
        let on_stage = key.as_ref().filter(|key| page == pages::HOME && pages::is_placed_at_home(key));
        let shows_tabs = on_stage.map(|key| key.ends_with(pages::TABS));
        self.go(page.into(), window, cx);
        if !self.loaded {
            self.trail = super::trail::Trail::default();
        }
        match shows_tabs {
            Some(tabs) => self.show_stage(tabs, window, cx),
            None => self.wanted = key,
        }
        cx.notify();
    }

    pub(super) fn arrive_at_target(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.later.take() else {
            self.point_wanted(cx);
            return;
        };
        if needs_plugin(&target).is_none_or(|plugin| self.known.facts.has_plugin(plugin)) {
            self.turn_to(&target, window, cx);
            self.reload(cx);
        } else if self.plugin_form.kernel.is_none() {
            self.later = Some(target);
        } else {
            log::warn!("the plugin asked for in the new settings window is not installed: {target:?}");
            self.go(pages::HOME.into(), window, cx);
        }
    }

    fn point_wanted(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.wanted.take() else { return };
        let is_wanted = |row: &&SharedString| **row == key || row.split_once('/').is_some_and(|(_, path)| path == key.as_ref());
        let Some(row) = self.rows.iter().find(is_wanted).cloned() else {
            log::info!("the setting asked for is not shown on its page: {key}");
            return;
        };
        let scroll = self.scroll.clone();
        self.form.update(cx, |form, cx| form.point(row, Some(scroll), cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::LOOK;

    fn field(page: &'static str, plugin: Option<&str>, key: &str) -> (String, Option<String>) {
        let Stop { page, key } = stop(&Target::Field { page, plugin: plugin.map(str::to_owned), key: key.into() });
        (page, key.map(|key| key.to_string()))
    }

    #[test]
    fn an_old_page_is_turned_into_the_page_that_took_it_over() {
        assert_eq!(stop(&Target::Overview).page, pages::HOME);
        assert_eq!(stop(&Target::Page(LOOK)).page, LOOK);
        assert_eq!(stop(&Target::Page("no such page")).page, pages::HOME);
        assert_eq!(stop(&Target::Plugin("a/b".into())).page, pages::plugin_page("a/b"));
        assert_eq!(stop(&Target::Plugin(deputy::KEY.into())).page, PROVIDERS);
    }

    #[test]
    fn a_setting_keeps_its_name_on_the_page_it_moved_to() {
        assert_eq!(field(LOOK, None, "look/font"), (pages::TEXT.to_owned(), Some("look/font".to_owned())));
        assert_eq!(field(LOOK, None, "look/font_scale"), (pages::TEXT.to_owned(), Some("look/font_scale".to_owned())));
        assert_eq!(field("bar", None, "island/screen"), (pages::BEHAVIOR.to_owned(), Some("island/screen".to_owned())));
        assert_eq!(field("opening", None, "island/collapse_by_page.a").0, pages::CLOSING);
        assert_eq!(field(PLUGINS, Some("a/b"), "size"), (pages::plugin_page("a/b"), Some(spec::key("a/b", "size").to_string())));
        assert_eq!(field(SHORTCUTS, Some("a/b"), "open"), (SHORTCUTS.to_owned(), Some(commands::key("a/b", "open").to_string())));
        assert_eq!(field(PLUGINS, Some("a/b"), "").1, None);
    }

    #[test]
    fn only_a_page_that_needs_a_plugin_waits_for_one() {
        assert_eq!(needs_plugin(&Target::Plugin("a/b".into())), Some("a/b"));
        assert_eq!(needs_plugin(&Target::Plugin(deputy::KEY.into())), None);
        assert_eq!(needs_plugin(&Target::Field { page: MARKET, plugin: Some("a/b".into()), key: String::new() }), None);
        assert_eq!(needs_plugin(&Target::Page(SHORTCUTS)), None);
    }
}
