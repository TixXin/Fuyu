use app_kit::{Motion, Radius, Theme, Tone};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::FluentBuilder};

use super::{FreshSettings, pages, panels::Panel, ways};
use crate::{
    Target, Word, commands, deputy, island_keys,
    pages::{CHANGED, MARKET, PLUGINS, PROVIDERS, SHORTCUTS},
    spec::{self, said},
    search::redirect,
};

mod focus;
mod visit;

pub(super) use focus::{FocusIntent, ignore_held_activation};
pub(super) use visit::Later;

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
        pages::ENTRY.to_owned()
    }, str::to_owned)
}

fn stop(target: &Target) -> Stop {
    let (page, plugin, key) = match target {
        Target::Overview => return Stop { page: pages::ENTRY.to_owned(), key: None },
        Target::Plugin(plugin) if plugin == deputy::KEY => return Stop { page: PROVIDERS.to_owned(), key: None },
        Target::Plugin(plugin) => return Stop { page: pages::plugin_page(plugin), key: None },
        Target::Page(page) => return Stop { page: or_home(pages::home_of(page), page), key: None },
        Target::Field { page, plugin, key } => (old_id(page), plugin.as_deref(), key.as_str()),
    };
    let named = |key: SharedString| (!key.is_empty()).then_some(key);
    let kept = || named(SharedString::from(key.to_owned()));
    match plugin {
        None => Stop { page: or_home(pages::home_of_field(page, key), page), key: kept() },
        Some(deputy::KEY) if page == PLUGINS => Stop { page: PROVIDERS.to_owned(), key: kept() },
        Some(plugin) if page == SHORTCUTS => {
            let name = commands::parts(key).map_or(key, |(_, name)| name);
            let key = (!name.is_empty()).then(|| commands::key(plugin, name));
            Stop { page: if plugin == island_keys::OWNER { SHORTCUTS } else { pages::PLUGIN_KEYS }.to_owned(), key }
        }
        Some(_) if page == PROVIDERS || page == MARKET => Stop { page: or_home(pages::home_of(page), page), key: kept() },
        Some(plugin) => {
            let key = if key.is_empty() {
                None
            } else if let Some(name) = key.strip_prefix(plugin).and_then(|rest| rest.strip_prefix(' ')) {
                (!name.is_empty()).then(|| spec::key(plugin, name))
            } else if spec::parts(key).is_some_and(|(owner, _)| app_kernel::is_plugin_id(owner)) {
                Some(SharedString::from(key.to_owned()))
            } else {
                Some(spec::key(plugin, key))
            };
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
        self.cancel_locate_focus();
        self.land(window, cx);
        let is_missing = needs_plugin(&target).is_some_and(|plugin| !self.loaded || !self.known.facts.has_plugin(plugin));
        if is_missing {
            self.later = Some(Later::Plain(target));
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
        let Stop { mut page, key } = stop(target);
        if let Some(dest) = pages::plugin_of(&page)
            && let Some(key_ref) = key.as_deref()
        {
            let lang = Theme::of(cx).lang;
            if let Some(parent) = redirect(key_ref, &self.known.now(lang))
                && let Some((owner, _)) = spec::parts(&parent)
                && owner != dest
                && self.known.facts.has_plugin(owner)
            {
                page = pages::plugin_page(owner);
            } else if let Some((owner, name)) = spec::parts(key_ref)
                && dest == owner
                && let Some(block_id) = name.strip_prefix(spec::BLOCK)
                && let Some(host) = spec::block_host(&self.known.facts.entries, owner, block_id)
            {
                page = pages::plugin_page(host);
            }
        }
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
        let target = match self.later.take() {
            None => return self.point_wanted(window, cx),
            Some(Later::Checked(visit)) => return self.arrive_checked(*visit, window, cx),
            Some(Later::Plain(target)) => target,
        };
        if needs_plugin(&target).is_none_or(|plugin| self.known.facts.has_plugin(plugin)) {
            self.turn_to(&target, window, cx);
            self.point_wanted(window, cx);
        } else if !self.known.facts.trouble.is_running || self.plugin_form.kernel.is_none() && self.known.facts.cards.is_empty() {
            self.later = Some(Later::Plain(target));
        } else {
            self.offer_plugin(needs_plugin(&target).unwrap_or_default(), window, cx);
        }
    }

    fn offer_plugin(&mut self, plugin: &str, window: &mut Window, cx: &mut Context<Self>) {
        let lang = Theme::of(cx).lang;
        let good = self.known.facts.shop.iter().flat_map(|shop| &shop.goods).find(|good| good.id == plugin);
        let title = good.map(|good| said(&good.title, lang));
        self.go(MARKET.into(), window, cx);
        let (what, why) = match &title {
            Some(title) => {
                self.show_good(plugin.to_owned(), window, cx);
                (Word::NotInstalled.text(lang).replace("{}", title).into(), Word::NotInstalledHint)
            }
            None => {
                self.market.clear_opened();
                self.market.look_for(SharedString::default(), window, cx);
                (Word::NoSuchPlugin.shared(lang), Word::NoSuchPluginHint)
            }
        };
        self.say_note(what, why, cx);
    }

    pub(super) fn point_wanted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.wanted.take() else { return };
        let lang = Theme::of(cx).lang;
        if self.at == pages::MOTION && super::motion::is_curve_points(&key) {
            if !self.curves_open {
                self.curves_open = true;
                self.fill(window, cx);
            }
            self.point_card(key.clone(), cx);
            let scroll = self.scroll.clone();
            self.form.update(cx, |form, cx| form.point(key, Some(scroll), cx));
            return;
        }
        if pages::is_card(&key) || super::motion::is_card(&key) {
            self.point_card(key, cx);
            return;
        }
        if key == super::market::BY_ITSELF {
            self.options = true;
            self.clear_page_failure();
            self.read_node_cache(cx);
            self.read_page_files(cx);
            cx.notify();
            return;
        }
        if self.at == pages::FADE && !self.known.look.shown.fade {
            self.say_note(Word::FadeFirst.shared(lang), Word::TurnOnFirstHint, cx);
            return;
        }
        let find = |key: &str| self.rows.iter().find(|row| row.as_ref() == key || row.split_once('/').is_some_and(|(_, path)| path == key)).cloned();
        let is_unlisted = key.starts_with(ways::ONE_PAGE) && find(&key).is_none();
        let key = if is_unlisted { ways::ADD_PAGE.into() } else { key };
        let mut row = find(&key);
        if row.is_none() && let Some(parent) = redirect(&key, &self.known.now(lang)) {
            if let Some((owner, _)) = spec::parts(&parent)
                && pages::plugin_of(&self.at) != Some(owner)
                && self.known.facts.has_plugin(owner)
            {
                let had_focus = self.locate_focus.take();
                self.go(pages::plugin_page(owner).into(), window, cx);
                self.locate_focus = had_focus;
                self.say_note(Word::TurnOnFirst.shared(lang), Word::TurnOnFirstHint, cx);
                if let Some(target_row) = self.rows.iter().find(|r| r.as_ref() == parent.as_ref()).cloned() {
                    self.arm_locate_focus(target_row.clone());
                    let scroll = self.scroll.clone();
                    self.form.update(cx, |form, cx| form.point(target_row, Some(scroll), cx));
                } else {
                    self.cancel_locate_focus();
                }
                return;
            }
            row = find(&parent);
        }
        let is_there = row.as_ref().is_some_and(|row| find(&key).as_ref() == Some(row));
        if !is_there {
            let (what, why) = if row.is_some() { (Word::TurnOnFirst, Word::TurnOnFirstHint) } else { (Word::NotShown, Word::NotShownHint) };
            self.say_note(what.shared(lang), why, cx);
        }
        let Some(row) = row else {
            self.cancel_locate_focus();
            return;
        };
        if pages::is_shortcut_area(&self.at) {
            self.point_shortcut(row.clone(), window, cx);
        }
        self.arm_locate_focus(row.clone());
        let scroll = self.scroll.clone();
        self.form.update(cx, |form, cx| form.point(row, Some(scroll), cx));
    }

    pub(super) fn is_card_pointed(&self, key: &str) -> bool {
        self.pointed_card.as_ref().is_some_and(|(pointed, _)| pointed.as_ref() == key)
    }

    pub(super) fn highlight_card(&self, key: &str, child: impl IntoElement, theme: &Theme) -> AnyElement {
        let lit = self.is_card_pointed(key);
        div()
            .w_full()
            .rounded(theme.radius(Radius::Large))
            .border_1()
            .border_color(if lit { theme.colors.accent } else { gpui::transparent_black() })
            .when(lit, |made| made.bg(theme.wash(Tone::Accent)))
            .child(child)
            .into_any_element()
    }

    fn point_card(&mut self, key: SharedString, cx: &mut Context<Self>) {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Motion::STANDARD.encore).await;
            let _ = this.update(cx, |this, cx| {
                this.pointed_card = None;
                cx.notify();
            });
        });
        self.pointed_card = Some((key, timer));
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
