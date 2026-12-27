use std::collections::HashSet;

use app_kit::{
    Lang,
    badge::{Keys, with_digit},
    form::{Control, Field, FormEvent, Value},
};
use app_shell_core::{
    bar::items::Zone,
    open::{collapse::CollapseMode, scenes::When},
    pages::{
        keys::Held,
        layout::Step,
        shortcut::{NEXT, PREVIOUS, pressed_cycle, pressed_digit},
        start::StartPage,
    },
    place::TuckStyle,
    settings::{IslandSettings, Language, LookSettings},
    desktop::settings::Saved,
    tray::TraySettings,
};
use gpui::TestAppContext;

use super::{
    lock,
    source::{facts, offer},
    window::show_with,
};
use crate::{
    Facts, MacSettings, Target, desktop, island, mac,
    pages::{self, Now},
    proxy::{Draft, Proxy},
    row::key,
};

fn all_with(
    settings: &IslandSettings,
    mac_settings: &MacSettings,
    facts: &Facts,
    lang: Lang,
) -> Vec<Field> {
    let now = Now {
        island: settings,
        look: &LookSettings::default(),
        language: Language::default(),
        desktop: &Saved::default(),
        tray: &TraySettings::default(),
        tray_cards: &[],
        wings: &app_shell_core::wing::WingSettings::default(),
        mac: mac_settings,
        is_mac: cfg!(target_os = "macos"),
        proxy: &Proxy::default(),
        draft: &Draft::default(),
        facts,
        lang,
    };
    pages::all()
        .filter(|page| page.id != pages::CHANGED && page.id != pages::WINGS)
        .flat_map(|page| page.sections(&now))
        .flat_map(|section| section.fields)
        .filter(|field| [crate::row::PREFIX, mac::PREFIX, desktop::PREFIX].iter()
            .any(|prefix| field.key.starts_with(*prefix)))
        .collect()
}

fn all(settings: &IslandSettings, facts: &Facts, lang: Lang) -> Vec<Field> {
    all_with(settings, &MacSettings::default(), facts, lang)
}

fn field(settings: &IslandSettings, path: &str) -> Option<Field> {
    let wanted = key(path);
    all(settings, &facts(), Lang::En)
        .into_iter()
        .find(|field| field.key == wanted)
}

fn put(settings: &mut IslandSettings, path: &str, value: Value) {
    assert!(
        island::store(settings, &facts(), &key(path), &value),
        "{path}"
    );
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned().into())
}

fn variants() -> Vec<IslandSettings> {
    let mut idle = IslandSettings::default();
    idle.scenes.choose(When::Idle);
    idle.start = StartPage::Fixed;
    idle.tuck.lip_width = 160.0;
    let mut other = IslandSettings::default();
    other.motion.preset = app_shell_core::motion::preset::Preset::Pop;
    other.bar_mode = app_shell_core::bar::room::WidthMode::Fixed;
    let strip = IslandSettings {
        bar_mode: app_shell_core::bar::room::WidthMode::Strip,
        ..IslandSettings::default()
    };
    vec![IslandSettings::default(), idle, other, strip]
}

#[test]
fn every_row_has_its_words_in_both_languages_and_a_key_of_its_own() {
    for settings in variants() {
        let mut keys = HashSet::new();
        for field in all(&settings, &facts(), Lang::Zh) {
            assert!(!field.title.is_ascii(), "{}", field.key);
            assert!(
                field.help.is_empty() || !field.help.is_ascii(),
                "{}",
                field.key
            );
            assert!(
                keys.insert(field.key.clone()),
                "{} is there twice",
                field.key
            );
        }
        for field in all(&settings, &facts(), Lang::En) {
            assert!(field.title.is_ascii(), "{}", field.key);
            assert!(field.help.is_ascii(), "{}", field.key);
        }
    }
}

#[test]
fn nothing_counts_as_changed_on_a_new_install() {
    let changed: Vec<_> = all(&IslandSettings::default(), &facts(), Lang::En)
        .into_iter()
        .filter(Field::changed)
        .map(|field| field.key)
        .collect();
    assert!(changed.is_empty(), "{changed:?}");
}

#[test]
fn every_choice_can_be_stored_and_reads_back() {
    for before in variants() {
        for field in all(&before, &facts(), Lang::En) {
            let choices = match &field.control {
                Control::Choice { options, .. } | Control::Select { options, .. } => options
                    .iter()
                    .map(|one| Value::Text(one.id.clone()))
                    .collect(),
                Control::Multi { options, .. } => {
                    vec![Value::Many(
                        options.iter().map(|one| one.id.clone()).collect(),
                    )]
                }
                Control::Slider { limits, .. } => {
                    vec![Value::Number(limits.min), Value::Number(limits.max)]
                }
                Control::Toggle(on) => vec![Value::Flag(!on)],
                Control::Shortcut { .. } => vec![text("Ctrl+J")],
                _ => continue,
            };
            for choice in choices {
                if field.key.starts_with(desktop::PREFIX) {
                    let mut saved = Saved::default();
                    assert!(desktop::store(&mut saved, &field.key, &choice), "{}", field.key);
                    let sections = desktop::sections(&saved, &[], 0, Lang::En);
                    let mut after = sections.iter().flat_map(|section| &section.fields);
                    let after = after.find(|one| one.key == field.key).expect("still there");
                    assert_eq!(after.control.value(), Some(choice), "{}", field.key);
                    continue;
                }
                if field.key.starts_with(mac::PREFIX) {
                    let mut mac_settings = MacSettings::default();
                    assert!(
                        mac::store(&mut mac_settings, &field.key, &choice),
                        "{} would not take {choice:?}",
                        field.key
                    );
                    let after = all_with(&before, &mac_settings, &facts(), Lang::En);
                    if let Some(after) = after.iter().find(|one| one.key == field.key) {
                        assert_eq!(after.control.value(), Some(choice), "{}", field.key);
                    }
                    continue;
                }
                let mut settings = before.clone();
                assert!(
                    island::store(&mut settings, &facts(), &field.key, &choice),
                    "{} would not take {choice:?}",
                    field.key
                );
                assert_eq!(settings.clone().cleaned(), settings, "{}", field.key);
                let after = all(&settings, &facts(), Lang::En);
                if let Some(after) = after.iter().find(|one| one.key == field.key) {
                    assert_eq!(after.control.value(), Some(choice), "{}", field.key);
                }
            }
        }
    }
}

#[test]
fn a_row_that_has_no_effect_now_is_not_there() {
    let mut settings = IslandSettings::default();
    assert!(field(&settings, "open_delay_ms").is_some());
    put(&mut settings, "trigger", text("click"));
    assert!(field(&settings, "open_delay_ms").is_none());
    assert!(field(&settings, "tuck.lip_width").is_none());
    put(&mut settings, "tuck.narrow", Value::Flag(true));
    assert!(field(&settings, "tuck.lip_width").is_some());
    assert!(field(&settings, "text_align").is_some());
    put(&mut settings, "shows_text", Value::Flag(false));
    assert!(field(&settings, "text_align").is_none() && field(&settings, "shows_name").is_none());
}

#[test]
fn the_busy_wait_switch_appears_only_for_idle_tucking() {
    let mut settings = IslandSettings::default();
    assert!(field(&settings, "tuck.waits").is_none());
    put(&mut settings, "scenes.when", text("idle"));
    let waits = field(&settings, "tuck.waits").expect("shown when idle");
    assert_eq!(waits.control.value(), Some(Value::Flag(true)));
    put(&mut settings, "tuck.waits", Value::Flag(false));
    assert!(!settings.tuck.waits);
}

#[test]
fn a_key_nobody_knows_and_a_value_of_another_kind_change_nothing() {
    let mut settings = IslandSettings::default();
    let known = facts();
    assert!(!island::store(
        &mut settings,
        &known,
        &key("nope"),
        &Value::Flag(true)
    ));
    assert!(!island::store(
        &mut settings,
        &known,
        "trigger",
        &text("click")
    ));
    assert!(!island::store(
        &mut settings,
        &known,
        &key("trigger"),
        &text("later")
    ));
    assert!(!island::store(
        &mut settings,
        &known,
        &key("arrows"),
        &text("yes")
    ));
    assert_eq!(settings, IslandSettings::default());
}

#[test]
fn the_strip_goes_back_to_the_height_of_its_style() {
    let mut settings = IslandSettings::default();
    put(&mut settings, "tuck.lip_height", Value::Number(6.0));
    assert_eq!(settings.tuck.lip_height, 6.0);
    assert!(field(&settings, "tuck.lip_height").is_some_and(|field| field.changed()));
    put(&mut settings, "tuck.lip_height", Value::Number(10.0));
    assert_eq!(settings.tuck.lip_height, 0.0);
    settings.tuck.style = TuckStyle::Hidden;
    assert!(field(&settings, "tuck.lip_height").is_none());
}

#[test]
fn pages_are_sorted_hidden_and_put_back() {
    let mut settings = IslandSettings::default();
    let many = |ids: &[&str]| Value::Many(ids.iter().map(|id| (*id).to_owned().into()).collect());
    put(
        &mut settings,
        "layout.pages",
        many(&["second#c", "first#a"]),
    );
    assert_eq!(settings.layout.order, ["second#c", "first#b", "first#a"]);
    assert_eq!(settings.layout.hidden, ["first#b"]);
    let shown = field(&settings, "layout.pages").expect("the row");
    assert_eq!(shown.control.value(), Some(many(&["second#c", "first#a"])));
    put(
        &mut settings,
        "layout.pages",
        many(&["first#a", "first#b", "second#c"]),
    );
    assert_eq!(settings, IslandSettings::default());
}

#[test]
fn a_page_that_is_not_there_now_keeps_what_was_chosen_for_it() {
    let mut settings = IslandSettings::default();
    settings.layout.order = vec!["gone#x".into(), "second#c".into()];
    settings.layout.hidden = vec!["gone#x".into()];
    let ids = ["first#b", "first#a", "second#c"];
    let many = Value::Many(ids.map(Into::into).into());
    put(&mut settings, "layout.pages", many);
    assert!(settings.layout.is_hidden("gone#x"));
    assert!(settings.layout.order.contains(&"gone#x".to_owned()));
}

#[test]
fn an_item_is_placed_on_the_bar_and_given_back() {
    let mut settings = IslandSettings::default();
    put(&mut settings, "bar_items.first#bar", text("left"));
    assert_eq!(settings.bar_items[0].zone, Zone::Left);
    put(&mut settings, "bar_items.first#bar", text("hidden"));
    let placed = &settings.bar_items[0];
    assert!(placed.hidden && placed.zone == Zone::Left);
    put(&mut settings, "bar_items.first#bar", text(""));
    assert!(settings.bar_items.is_empty());
}

#[test]
fn an_app_is_added_once_changed_and_removed() {
    let mut settings = IslandSettings::default();
    let many = |ids: &[&str]| Value::Many(ids.iter().map(|id| (*id).to_owned().into()).collect());
    put(&mut settings, "scenes.apps", many(&["C:\\Games\\cs2.exe"]));
    put(&mut settings, "scenes.apps.action.cs2.exe", text("quiet"));
    assert!(field(&settings, "scenes.apps.filled.cs2.exe").is_none());
    put(
        &mut settings,
        "scenes.apps",
        many(&["cs2.exe", "CS2", "code.exe"]),
    );
    let kept: Vec<_> = settings
        .scenes
        .apps
        .iter()
        .map(|app| (app.process.as_str(), app.action.tucks()))
        .collect();
    assert_eq!(kept, [("cs2.exe", false), ("code.exe", true)]);
    put(&mut settings, "scenes.apps", many(&[]));
    assert!(settings.scenes.apps.is_empty());
}

#[test]
fn an_app_is_asked_for_in_the_words_of_the_system() {
    let settings = IslandSettings::default();
    let field = field(&settings, "scenes.apps").expect("the list of apps");
    let Control::Items { placeholder, .. } = &field.control else {
        panic!("a list to add to")
    };
    let said = format!("{} {placeholder}", field.help);
    let (mac, windows) = (
        ["Activity Monitor", "steam_osx"],
        ["Task Manager", "cs2.exe"],
    );
    let (own, other) = if cfg!(target_os = "macos") {
        (mac, windows)
    } else {
        (windows, mac)
    };
    assert!(own.iter().all(|word| said.contains(word)), "{said}");
    assert!(!other.iter().any(|word| said.contains(word)), "{said}");
}

#[test]
fn a_page_closes_its_own_way() {
    let mut settings = IslandSettings::default();
    put(&mut settings, "collapse_by_page.first#a", text("manual"));
    assert_eq!(
        settings.collapse_by_page.get("first#a"),
        Some(&CollapseMode::Manual)
    );
    put(&mut settings, "collapse_by_page.first#a", text(""));
    assert!(settings.collapse_by_page.is_empty());
    assert_eq!(offer("first#a").name(Lang::En), "first#a");
}

#[gpui::test]
fn the_keys_for_turning_pages_are_drawn_as_the_ones_that_turn_them(cx: &mut TestAppContext) {
    let mac = cfg!(target_os = "macos");
    let pressed = |keys: &str| {
        let mut stroke = Keys::system_wide(keys).keystroke().expect("keys");
        if stroke.modifiers.shift && stroke.key == "3" {
            stroke.modifiers.shift = false;
            stroke.key = "#".to_owned();
        }
        let stroke = cx.update(|cx| with_digit(&stroke, cx));
        let on = stroke.modifiers;
        let held = Held {
            ctrl: on.control,
            alt: on.alt,
            shift: on.shift,
            win: on.platform,
        };
        (stroke.key, held)
    };
    let usual = field(&IslandSettings::default(), "digits").expect("a field");
    let Control::Select { options, .. } = usual.control else {
        panic!("not a choice")
    };
    let labels: Vec<_> = options.iter().map(|one| one.label.to_string()).collect();
    assert_eq!(
        labels,
        if mac {
            ["⌥ Option", "⌃ Control", "⌃⌥ Control + Option", "⌥⇧ Option + Shift", "⌃⇧ Control + Shift"]
        } else {
            ["Alt", "Ctrl", "Ctrl + Alt", "Alt + Shift", "Ctrl + Shift"]
        }
    );
    for one in &options {
        let (key, held) = pressed(&format!("{}+3", one.id));
        assert_eq!(pressed_digit(&key, held, false, &one.id), Some(3));
    }
    let named = [
        "Esc",
        "Tab",
        "Enter",
        "Space",
        "Backspace",
        "Delete",
        "Insert",
        "Home",
        "End",
        "PageUp",
        "PageDown",
        "Up",
        "Down",
        "Left",
        "Right",
        "F6",
        "K",
        "3",
    ];
    let named = named.map(|key| [format!("Ctrl+{key}"), format!("Control+Shift+{key}")]);
    let others = [
        NEXT,
        PREVIOUS,
        "Control+Tab",
        "Cmd+K",
        "Alt+Shift+Right",
        "F6",
    ];
    let cleared = ["", "Alt+Tab", "K"];
    let all = named.as_flattened().iter().map(String::as_str);
    for saved in all.chain(others).chain(cleared) {
        let settings = IslandSettings {
            next: saved.into(),
            previous: "Ctrl+Alt+F9".into(),
            ..IslandSettings::default()
        };
        let next = field(&settings, "next").expect("a field");
        let Some(Value::Text(shown)) = next.control.value() else {
            panic!("no keys")
        };
        let (key, held) = pressed(&shown);
        let step = pressed_cycle(&key, held, false, &settings.next, &settings.previous);
        assert_eq!(step, Some(Step::Forward), "{saved}");
    }
}

#[gpui::test]
fn a_cleared_page_key_shows_what_turns_the_page_now(cx: &mut TestAppContext) {
    let (told, shown, cx) = show_with(cx, facts(), Target::Page("keys"), 980.0);
    let form = shown.read_with(cx, |shown, _| shown.form.clone());
    for (keys, meant) in [
        ("Ctrl+PageDown", "Ctrl+PageDown"),
        ("", NEXT),
        ("Alt+Tab", NEXT),
    ] {
        let event = FormEvent::Change {
            key: key("next"),
            value: text(keys),
        };
        form.update(cx, |_, cx| cx.emit(event));
        cx.run_until_parked();
        assert_eq!(lock(&told.island).next, keys);
        let drawn = form.read_with(cx, |form, _| form.value("island/next"));
        assert_eq!(drawn, Some(text(meant)));
    }
}

#[test]
fn a_saved_choice_that_is_not_offered_is_still_shown() {
    let settings = IslandSettings {
        digits: "Ctrl+Alt+Shift".into(),
        ..IslandSettings::default()
    };
    let Control::Select { options, value, .. } =
        field(&settings, "digits").expect("a field").control
    else {
        panic!("not a choice")
    };
    let last = options.last().expect("options");
    assert_eq!((options.len(), &last.id), (6, &value));
    let drawn = if cfg!(target_os = "macos") {
        "⌃⌥⇧"
    } else {
        "Ctrl+Alt+Shift"
    };
    assert_eq!(last.label, drawn);
}
