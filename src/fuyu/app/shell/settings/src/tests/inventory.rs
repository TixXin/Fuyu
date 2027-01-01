use app_kit::{Lang, form::Section};
use app_shell_core::{
    bar::room::WidthMode,
    desktop::settings::Saved,
    motion::preset::Preset,
    open::{apps::{AppAction, AppRule}, collapse::Trigger, scenes::When},
    pages::start::StartPage,
    settings::{IslandSettings, Language, LookSettings},
    tray::TraySettings,
    wing::WingSettings,
};
use fuyu_system_desktop::permission::{ACCESSIBILITY, State};

use super::{sample, source::{facts, offer}, words};
use crate::{
    AtLogin, MacSettings, News, Phone, Proxy, ProxyMode,
    pages::{self, CHANGED, Now}, proxy::Draft,
};

fn keys(sections: impl IntoIterator<Item = Section>) -> Vec<String> {
    sections.into_iter().flat_map(|section| section.fields)
        .map(|field| field.key.to_string()).collect()
}

fn before(mode: WidthMode, is_mac: bool) -> Vec<String> {
    let mut fields = [
        "language", "at-login", "update-version", "update-channel", "update-check",
        "deputy", "deputy-off", "hooks:editor", "phone-allows:phone",
        "first sound", "second count", "command/first open", "command/fuyu open-island",
        "desktop/on", "desktop/locked", "desktop/card/first#widget",
        "tray/visible", "tray/style", "tray/card/first",
    ].map(str::to_owned).to_vec();
    let mut add = |prefix: &str, names: &str| {
        fields.extend(names.split_whitespace().map(|name| format!("{prefix}/{name}")));
    };
    add("look", "shade accent_from_system accent base ink font font_scale
        material fade fade_start fade_end fade_floor fade_curve fade_toward fade_color opacity island_opacity idle_dim idle_dim_seconds idle_dim_opacity");
    add("island", "panel.width panel.height same_size_everywhere corner_radius corner_smoothing panel_corners.split bar_corners.split peek_corners.split layout.pages
        trigger open_delay_ms opens_for_files start collapse close_delay_ms
        collapse_by_page.first#a collapse_by_page.first#b collapse_by_page.second#c
        motion.reduced motion.preset motion.speed motion.close_speed motion.open_pace motion.close_pace motion.open_bend motion.close_bend scenes.when scenes.tucks_in
        tuck.style tuck.lip_height tuck.narrow tuck.touched tuck.touch_delay_ms
        tuck.shows_messages tuck.retracts tuck.retract_delay_ms
        scenes.quiet_in_fullscreen scenes.never_fullscreen scenes.apps
        closed.content bar_items.first#bar shows_more shows_text shows_name text_align bar_mode bar_height bar_corner_radius
        gestures.double_click gestures.middle_click gestures.wheel_up gestures.wheel_down screen form margin_y
        arrows arrow_keys hover_takes_keyboard swipe digits next previous
        hover_switch wheel_switch wheel_modifier collapsed_scale expanded_scale bar_resize side_height power_mode
        wing_page/first#a wing_page/first#b wing_page/second#c");
    add("wings", "right.on left.on hides_in_fullscreen opens hover_delay_ms leave_delay_ms strip
        reveals takes_files drawer_width drawer_height radius header strip_look density gap
        handle_width handle_height handle_opacity handle_dot");
    add("proxy", "mode scheme host port username password bypass save");
    add("island", match mode {
        WidthMode::Auto => "bar_width_extra",
        WidthMode::Fixed => "bar_fixed_width",
        WidthMode::Strip => "bar_strip_percent",
    });
    if mode != WidthMode::Auto {
        add("island", "fixed_page peek.layout peek.rotates peek.follows_item peek.empty peek.rows peek.arrange peek.wider peek.taller
            peek_auto_expand_ms motion.bounce tuck.idle_seconds tuck.waits tuck.lip_width
            scenes.apps.action.editor scenes.apps.filled.editor
            hover_switch_delay_ms");
    }
    if is_mac {
        add("permission", "accessibility");
        add("mac", "space_sweep space_number hover_haptic");
        add("island", "menu_bar_placement");
        if mode != WidthMode::Auto {
            add("mac", "hover_haptic_strength");
        }
    }
    if is_mac {
        fields.push(crate::permissions::CHECK.to_owned());
    }
    fields.sort();
    fields
}

#[test]
fn the_new_menu_keeps_every_old_form_key_once() {
    for is_mac in [false, true] {
        for lang in [Lang::Zh, Lang::En] {
            for mode in [WidthMode::Auto, WidthMode::Fixed, WidthMode::Strip] {
                let mut facts = facts();
                facts.entries = sample();
                let mut global = super::source::command("open-island", "");
                global.plugin = "fuyu".into();
                facts.commands.push(global);
                facts.deputy.able.push(("first".into(), words("第一", "First")));
                facts.deputy.chosen = Some("first".into());
                facts.hooks.push(crate::Hook {
                    agent: "editor".into(),
                    taker: None,
                    able: vec![
                        ("first".into(), words("第一", "First")),
                        ("second".into(), words("第二", "Second")),
                    ],
                });
                facts.phones.push(Phone { public: "phone".into(), ..Phone::default() });
                facts.widgets.push(offer("first#widget"));
                facts.at_login = Some(AtLogin::Off);
                facts.updates = Some(News::default());
                if is_mac {
                    facts.permissions = vec![(ACCESSIBILITY, Some(State::Missing))];
                }
                let mut island = IslandSettings { trigger: Trigger::Hover, bar_mode: WidthMode::Auto, ..IslandSettings::default() };
                if mode != WidthMode::Auto {
                    island.bar_mode = mode;
                    island.trigger = Trigger::Preview;
                    island.start = StartPage::Fixed;
                    island.scenes.choose(When::Idle);
                    island.scenes.apps.push(AppRule {
                        process: "editor".into(),
                        name: "Editor".into(),
                        action: AppAction::Both,
                        only_when_filled: false,
                    });
                    island.tuck.lip_width = 160.0;
                    island.hover_switch = true;
                    island.motion.preset = Preset::Pop;
                }
                let mut wings = WingSettings::default();
                wings.right.on = true;
                let proxy = Proxy { mode: ProxyMode::Manual, ..Proxy::default() };
                let now = Now {
                    island: &island,
                    look: &LookSettings { material: None, opacity: 1.0, fade: false, when_closed: Default::default(), ..LookSettings::default() },
                    language: Language::default(),
                    desktop: &Saved::default(),
                    tray: &TraySettings::default(),
                    tray_cards: &[offer("first")],
                    wings: &wings,
                    mac: &MacSettings { hover_haptic: mode != WidthMode::Auto, ..MacSettings::for_system(is_mac) },
                    is_mac,
                    proxy: &proxy,
                    draft: &Draft::of(&proxy),
                    facts: &facts,
                    lang,
                };
                let mut after = keys(pages::all()
                    .filter(|page| page.id != CHANGED && page.is_listed(&facts))
                    .flat_map(|page| page.sections(&now)));
                after.sort();
                assert_eq!(before(mode, is_mac), after, "{mode:?} {lang:?} mac={is_mac}");
                assert!(after.windows(2).all(|pair| pair[0] != pair[1]));
                for (key, destination) in [
                    ("island/corner_radius", "look"),
                    ("island/arrows", "shortcuts"),
                    ("command/first open", "shortcuts"),
                    ("first sound", "plugins"),
                    ("second count", "plugins"),
                    ("deputy", "providers"),
                    ("hooks:editor", "providers"),
                    ("phone-allows:phone", "providers"),
                    ("tray/visible", "tray"),
                ] {
                    let page = pages::find(destination).unwrap();
                    assert!(keys(page.sections(&now)).iter().any(|id| id == key), "{key}");
                }
            }
        }
    }
}
