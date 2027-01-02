mod index;

use app_kit::{
    Lang,
    side_nav::{NavItem, NavSection},
};
use gpui::SharedString;

use app_shell_core::settings::Side;

use super::{SettingsLayout, ways};
#[cfg(test)]
use super::known::Known;
use crate::{
    Card, Facts, Word, look,
    pages::{
        DESKTOP, DEVELOPER, GENERAL, LAYOUT, LOOK, MARKET, NETWORK, NOTICES, OVERVIEW, PERMISSIONS,
        PLUGINS, PROVIDERS, SHORTCUTS, TRAY, TROUBLE, UPDATES, WINGS,
    },
    spec::said,
};

pub(super) use index::{Index, asks_to_reset, good_of};

pub(super) const HOME: &str = "home";
pub(super) const ENTRY: &str = LOOK;
pub(super) const TEXT: &str = "text";
pub(super) const PLACE: &str = "place";
pub(super) const DEMO: &str = "demo";
pub(super) const BAR: &str = "bar";
pub(super) const GLANCE_SIZE: &str = "glance";
pub(super) const MOTION: &str = "motion";
pub(super) const MATERIAL: &str = "look-material";
pub(super) const COLORS: &str = "look-colors";
pub(super) const FADE: &str = "look-fade";
pub(super) const GESTURES: &str = "gestures";
pub(super) const OPENING: &str = "ways-open";
pub(super) const TUCK: &str = "tuck";
pub(super) const SOURCES: &str = "notice-sources";
pub(super) const PLUGIN_KEYS: &str = "plugin-keys";
pub(super) const WINDOW_KEYS: &str = "window-keys";
const PLUGIN: &str = "plugin:";
pub(super) const PLUGIN_LIST: &str = "plugin-list";
type Page = (&'static str, &'static str, Word, &'static [&'static str]);
pub(super) const PAGES: [Page; 16] = [
    (HOME, "house", Word::TabHome, &[OVERVIEW]),
    (GENERAL, "sliders-horizontal", Word::TabGeneral, &[GENERAL]),
    (NOTICES, "bell", Word::TabNotices, &[NOTICES]),
    (SHORTCUTS, "keyboard", Word::TabShortcuts, &[SHORTCUTS]),
    (PLUGIN_LIST, "blocks", Word::TabPlugins, &[PLUGINS]),
    (MARKET, "package", Word::TabMarket, &[MARKET]),
    (LAYOUT, "layout-panel-left", Word::TabLayout, &[LAYOUT]),
    (WINGS, "panel-right", Word::TabWings, &[WINGS]),
    (DESKTOP, "layout-grid", Word::TabDesktop, &[DESKTOP]),
    (TRAY, "panel-bottom", if cfg!(target_os = "macos") { Word::TabMenuBar } else { Word::TabTray }, &[TRAY]),
    (NETWORK, "globe", Word::TabNetwork, &[NETWORK]),
    (PROVIDERS, "arrow-left-right", Word::TabHandlers, &[PROVIDERS]),
    (PERMISSIONS, "shield-check", Word::TabPermissions, &[PERMISSIONS]),
    (super::backup::PAGE, "archive", Word::TabBackup, &[]),
    (TROUBLE, "life-buoy", Word::TabTrouble, &[TROUBLE]),
    (DEVELOPER, "code", Word::TabDeveloper, &[DEVELOPER]),
];

pub(super) const INSIDE: [(&str, Page); 20] = [
    (HOME, (LOOK, "palette", Word::TabLook, &[LOOK])),
    (HOME, (TEXT, "type", Word::TabText, &[])),
    (HOME, (PLACE, "move", Word::TabPlace, &[])),
    (HOME, (DEMO, "play", Word::TabDemo, &[])),
    (HOME, (BAR, "scaling", Word::TabClosed, &["bar"])),
    (HOME, (OPEN_PANEL, "scaling", Word::TabPanel, &["panel"])),
    (HOME, (GLANCE_SIZE, "scaling", Word::TabGlanceSize, &["glance"])),
    (HOME, (MOTION, "sparkles", Word::TabMotion, &["motion"])),
    (HOME, (BEHAVIOR, "mouse-pointer-click", Word::TabBehavior, &["opening"])),
    (LOOK, (MATERIAL, "layers", Word::Materials, &[])),
    (LOOK, (COLORS, "palette", Word::Themes, &[])),
    (LOOK, (FADE, "blend", Word::TabFade, &[])),
    (BEHAVIOR, (GESTURES, "hand", Word::TabGestures, &[])),
    (BEHAVIOR, ("yielding", "gamepad-2", Word::TabApps, &["yielding"])),
    (BEHAVIOR, (OPENING, "panel-top-open", Word::TabOpening, &[])),
    (BEHAVIOR, (CLOSING, "chevrons-down-up", Word::TabClosing, &[])),
    (BEHAVIOR, (TUCK, "panel-top-close", Word::TabTuck, &["tuck"])),
    (NOTICES, (SOURCES, "bell-ring", Word::NoticeSources, &[NOTICES])),
    (SHORTCUTS, (PLUGIN_KEYS, "blocks", Word::TabPluginKeys, &[SHORTCUTS])),
    (SHORTCUTS, (WINDOW_KEYS, "app-window", Word::KeysHere, &[])),
];
pub(super) const ABOUT_ID: &str = "about";
pub(super) const ABOUT: Page = (ABOUT_ID, "info", Word::TabAbout, &[UPDATES]);

fn item((id, icon, word, _): Page, lang: Lang, layout: &SettingsLayout) -> NavItem {
    NavItem::new(id, layout.label(id, word, lang)).icon(layout.icon(id, icon))
}

fn listed(id: &str) -> Option<Page> {
    PAGES.iter().find(|page| page.0 == id).copied()
}

fn is_listed((_, _, _, sources): &Page, facts: &Facts) -> bool {
    let mut sources = sources.iter().filter_map(|id| crate::pages::find(id)).peekable();
    sources.peek().is_none() || sources.any(|source| source.is_listed(facts))
}

pub(super) fn visible(ids: &[String], facts: &Facts) -> impl Iterator<Item = Page> {
    ids.iter().filter_map(|id| listed(id)).filter(move |page| is_listed(page, facts))
}

pub(super) fn inside(page: &str) -> impl Iterator<Item = Page> + use<'_> {
    INSIDE.iter().filter(move |(above, inner)| *above == page && (!is_deep(inner.0) || is_linked(inner.0))).map(|(_, inner)| *inner)
}

fn known(id: &str) -> Option<Page> {
    listed(id).or_else(|| (ABOUT.0 == id).then_some(ABOUT)).or_else(|| INSIDE.iter().map(|(_, page)| *page).find(|page| page.0 == id))
}

pub(super) fn is_known(id: &str) -> bool {
    known(id).is_some() || plugin_of(id).is_some()
}

pub(super) fn is_placed_at_home(key: &str) -> bool {
    key.strip_prefix(crate::row::PREFIX).is_some_and(|field| field.starts_with("bar_items.") || field == TABS)
}

pub(super) fn is_on_bar(key: &str) -> bool {
    key.strip_prefix(crate::row::PREFIX).is_some_and(|field| field.starts_with("bar_items."))
}

pub(super) fn is_text(key: &str) -> bool {
    matches!(key, "look/font" | "look/font_scale")
}

pub(super) fn is_look(page: &str) -> bool {
    matches!(page, LOOK | TEXT | MATERIAL | COLORS | FADE)
}

pub(super) fn is_deep(page: &str) -> bool {
    matches!(page, MATERIAL | COLORS | FADE | OPENING | CLOSING | TUCK) || is_linked(page)
}

pub(super) fn is_linked(page: &str) -> bool {
    matches!(page, GESTURES | super::open_apps::PAGE)
}

pub(super) fn has_ways(page: &str) -> bool {
    matches!(page, BEHAVIOR | OPENING | CLOSING | TUCK)
}

pub(super) fn gathers(page: &str) -> bool {
    has_ways(page) || matches!(page, GESTURES | PLACE)
}

pub(super) fn is_card(key: &str) -> bool {
    matches!(key, look::MATERIAL | look::FADE | ways::OPENS | ways::CLOSES | ways::TUCKS | ways::EDGE)
}

pub(super) fn card_of(page: &str) -> Option<&'static str> {
    Some(match page {
        OPENING => ways::OPENS,
        CLOSING => ways::CLOSES,
        TUCK => ways::TUCKS,
        _ => return None,
    })
}

pub(super) fn tab_of(page: &str) -> &str {
    if is_deep(page) { INSIDE.iter().find(|(_, inner)| inner.0 == page).map_or(page, |(above, _)| above) } else { page }
}

pub(super) fn is_size(page: &str) -> bool {
    matches!(page, BAR | OPEN_PANEL | GLANCE_SIZE)
}

pub(super) fn size_of(side: Side) -> &'static str {
    match side {
        Side::Closed => BAR,
        Side::Peek => GLANCE_SIZE,
        Side::Open => OPEN_PANEL,
    }
}

pub(super) fn is_notices(page: &str) -> bool {
    matches!(page, NOTICES | SOURCES)
}

pub(super) fn is_shortcuts(page: &str) -> bool {
    matches!(page, SHORTCUTS | PLUGIN_KEYS)
}

pub(super) fn is_shortcut_area(page: &str) -> bool {
    matches!(page, SHORTCUTS | PLUGIN_KEYS | WINDOW_KEYS)
}

pub(super) fn has_above(page: &str) -> bool {
    !is_tab(page) || is_deep(page)
}

pub(super) fn moved(key: &str) -> Option<&'static str> {
    if is_text(key) {
        return Some(TEXT);
    }
    if key.starts_with(look::PREFIX) {
        return Some(match key {
            look::MATERIAL | look::FADE => LOOK,
            "look/opacity" | "look/island_opacity" | "look/idle_dim" | "look/idle_dim_seconds" | "look/idle_dim_opacity" => MATERIAL,
            _ if key.starts_with(look::FADE) => FADE,
            _ => COLORS,
        });
    }
    if key.starts_with("mac/hover_haptic") {
        return Some(GESTURES);
    }
    let field = key.strip_prefix(crate::row::PREFIX)?;
    Some(match field {
        "corner_radius" | "corner_smoothing" => OPEN_PANEL,
        _ if field.starts_with("panel_corners.") => OPEN_PANEL,
        "shows_more" | "shows_text" | "shows_name" | "text_align" => HOME,
        _ if field.starts_with("closed.") => HOME,
        "trigger" | "collapse" | "scenes.when" => BEHAVIOR,
        "screen" | "form" | "margin_y" | "menu_bar_placement" => PLACE,
        "open_delay_ms" | "opens_for_files" | "start" | "fixed_page" | "peek_auto_expand_ms" => OPENING,
        "close_delay_ms" => CLOSING,
        "scenes.tucks_in" => TUCK,
        _ if field.starts_with("peek.") => OPENING,
        _ if field.starts_with("collapse_by_page.") => CLOSING,
        _ if field.starts_with("tuck.") => TUCK,
        "arrows" | "swipe" | "hover_switch" | "hover_switch_delay_ms" | "wheel_switch" | "wheel_modifier" => GESTURES,
        _ if field.starts_with("gestures.") => GESTURES,
        _ => return None,
    })
}

pub(super) fn is_tab(page: &str) -> bool {
    page == HOME || is_deep(page) || INSIDE.iter().any(|(above, inner)| *above == HOME && inner.0 == page)
}

pub(super) fn top_of(page: &str) -> &str {
    if is_tab(page) { HOME } else { page }
}

pub(super) fn is_same_place(one: &str, other: &str) -> bool {
    one == other || is_tab(one) && is_tab(other) || is_shortcut_area(one) && is_shortcut_area(other)
}

pub(super) fn stays(page: &str, key: &str) -> bool {
    let of_a_plugin = crate::commands::parts(key).is_some_and(|(plugin, _)| plugin != crate::island_keys::OWNER);
    of_a_plugin == (page == PLUGIN_KEYS)
        && (key.starts_with(super::notices::SOURCE) || key.starts_with(super::notices::FORM)) == (page == SOURCES)
}

pub(super) const OPEN_PANEL: &str = "panel";
pub(super) const CLOSING: &str = "closing";
pub(super) const BEHAVIOR: &str = "behavior";
pub(super) const TABS: &str = "layout.pages";

pub(super) fn home_of(old: &str) -> Option<&'static str> {
    if let Some(page) = known(old) {
        return Some(page.0);
    }
    let old = crate::pages::find(old)?.id;
    let inner = INSIDE.iter().map(|(_, page)| page);
    PAGES.iter().chain([&ABOUT]).chain(inner).find(|page| page.3.contains(&old)).map(|page| page.0)
}

pub(super) fn home_of_field(old: &str, key: &str) -> Option<&'static str> {
    if is_placed_at_home(key) { Some(HOME) } else { moved(key).or_else(|| home_of(old)) }
}

pub(super) fn sources(id: &str) -> &'static [&'static str] {
    known(id).map_or(&[], |page| page.3)
}

pub(super) fn menu(lang: Lang, layout: &SettingsLayout, facts: &Facts) -> Vec<NavSection> {
    let rows = |ids| visible(ids, facts).map(move |page| item(page, lang, layout));
    vec![
        NavSection::new(rows(&layout.menu)),
        NavSection::new(rows(&layout.more))
            .folds_when_short()
            .titled(layout.label("more", Word::GroupMore, lang))
            .icon(layout.icon("more", "ellipsis"))
            .empty(layout.label("empty", Word::MoreEmpty, lang)),
    ]
}

pub(super) fn plugin_page(plugin: &str) -> String {
    format!("{PLUGIN}{plugin}")
}

pub(super) fn plugin_of(page: &str) -> Option<&str> {
    page.strip_prefix(PLUGIN)
}

pub(super) fn above(page: &str) -> Option<&'static str> {
    if let Some((above, _)) = INSIDE.iter().find(|(_, inner)| inner.0 == page) {
        return Some(above);
    }
    plugin_of(page).map(|_| PLUGIN_LIST)
}

pub(super) fn trail(page: &str, cards: &[Card], lang: Lang, layout: &SettingsLayout) -> Vec<(SharedString, SharedString)> {
    let page = if has_above(page) { page } else { HOME };
    let mut trail = vec![(HOME.into(), layout.label("settings", Word::Settings, lang))];
    if let Some(above) = above(page) {
        if is_tab(above) {
            trail.push((HOME.into(), title(HOME, cards, lang, layout)));
        }
        trail.push((above.into(), title(above, cards, lang, layout)));
    }
    trail.push((page.to_owned().into(), title(page, cards, lang, layout)));
    trail
}

pub(super) fn about(lang: Lang, layout: &SettingsLayout) -> NavItem {
    item(ABOUT, lang, layout)
}

pub(super) fn title(id: &str, cards: &[Card], lang: Lang, layout: &SettingsLayout) -> SharedString {
    if let Some(plugin) = id.strip_prefix(PLUGIN) {
        let card = cards.iter().find(|card| card.plugin == plugin);
        return card.map_or_else(|| plugin.to_owned().into(), |card| said(&card.title, lang));
    }
    layout.label(id, known(id).map_or(Word::TabHome, |page| page.2), lang)
}

pub(super) fn page_of(found: &str) -> &str {
    found.split_once('|').map_or(found, |(page, _)| page)
}

pub(super) fn field_of(found: &str) -> Option<&str> {
    found.split_once('|').map(|(_, field)| field).filter(|field| !field.is_empty())
}

#[cfg(test)]
pub(super) fn changed(known: &Known, lang: Lang, layout: &SettingsLayout) -> Vec<NavSection> {
    Index::read(known, lang, layout, &Default::default()).1
}

#[cfg(test)]
pub(super) fn search(query: &str, known: &Known, lang: Lang, layout: &SettingsLayout) -> Vec<NavSection> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    Index::read(known, lang, layout, &Default::default()).0.search(query)
}
