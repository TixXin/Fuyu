use std::cell::RefCell;

use gpui::{Context, IntoElement, ParentElement, Render, TestAppContext, Window, div};

use super::*;

fn all() -> Vec<Theme> {
    [Look::Dark, Look::Light].into_iter().flat_map(|look| [Skin::Default, Skin::Onyx].map(|skin| Theme::new(&Spec { look, skin, ..Spec::default() }))).collect()
}

fn grounds(colors: &Palette) -> [Hsla; 5] {
    let card = over(colors.card, colors.base);
    [colors.base, colors.surface, card, colors.popup, over(colors.hover, colors.base)]
}

#[test]
fn every_colour_can_be_read_on_every_ground() {
    for theme in all() {
        let colors = &theme.colors;
        for ground in grounds(colors) {
            for tone in Tone::ALL {
                let found = contrast(theme.tone(tone), ground);
                assert!(found >= 4.5, "{:?} {:?} {tone:?} {found}", theme.look, theme.skin);
            }
            assert!(contrast(colors.faint, ground) >= 4.5, "{:?} {:?} faint {}", theme.look, theme.skin, contrast(colors.faint, ground));
            assert!(contrast(colors.focus, ground) >= 3.0, "{:?} {:?} focus", theme.look, theme.skin);
        }
        assert!(contrast(colors.on_accent, colors.accent) >= 4.5);
        assert!(contrast(colors.on_danger, colors.danger) >= 4.5);
    }
}

#[test]
fn toned_words_can_be_read_on_their_own_wash() {
    for theme in all() {
        for tone in Tone::ALL {
            for ground in [theme.colors.base, theme.colors.surface] {
                let found = contrast(theme.tone(tone), over(theme.wash(tone), ground));
                assert!(found >= 4.5, "{:?} {:?} {tone:?} {found}", theme.look, theme.skin);
            }
        }
    }
}

#[test]
fn a_colour_someone_picked_is_moved_until_it_can_be_read() {
    for theme in all() {
        for picked in [0x00_0000, 0xff_ffff, 0xff_ff00, 0x00_00ff, 0x80_8080, 0xff_0000] {
            assert!(contrast(theme.paint(Paint::Custom(picked)), theme.colors.surface) >= 4.5, "{picked:06x}");
        }
    }
}

#[test]
fn an_accent_someone_picked_still_leaves_readable_buttons() {
    for accent in [0x00_0000, 0xff_ffff, 0xff_ff00, 0x30_3080] {
        let theme = Theme::new(&Spec { accent: Some(accent), ..Spec::default() });
        assert!(contrast(theme.colors.on_accent, theme.colors.accent) >= 4.5, "{accent:06x}");
    }
}

#[test]
fn a_strange_font_scale_is_put_back_in_range() {
    let scale = |font_scale| Theme::new(&Spec { font_scale, ..Spec::default() }).font_scale;
    assert_eq!(scale(f32::NAN), 1.0);
    assert_eq!(scale(9.0), 1.25);
    assert_eq!(scale(0.1), 0.85);
}

#[test]
fn sizes_only_grow() {
    let theme = Theme::new(&Spec::default());
    for pair in Size::ALL[1..].windows(2) {
        assert!(theme.text_size(pair[0]).0 < theme.text_size(pair[1]).0);
        assert!(theme.space(pair[0]).0 < theme.space(pair[1]).0);
        assert!(theme.icon_size(pair[0]).0 < theme.icon_size(pair[1]).0);
        assert!(theme.control_height(pair[0]).0 < theme.control_height(pair[1]).0);
    }
}

#[derive(IntoElement)]
struct Saw(Rc<RefCell<Vec<Look>>>);

impl gpui::RenderOnce for Saw {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        self.0.borrow_mut().push(Theme::of(cx).look);
        div()
    }
}

struct Two(Rc<RefCell<Vec<Look>>>);

impl Render for Two {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let light = Rc::new(Theme::new(&Spec { look: Look::Light, ..Spec::default() }));
        div().child(Saw(Rc::clone(&self.0))).child(scope(light, div().child(Saw(Rc::clone(&self.0))))).child(Saw(Rc::clone(&self.0)))
    }
}

#[gpui::test]
fn one_part_of_a_window_can_have_its_own_look(cx: &mut TestAppContext) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    cx.update(|cx| Theme::new(&Spec::default()).install(cx));
    let given = Rc::clone(&seen);
    let _ = cx.add_window_view(|_, _| Two(given));
    assert_eq!(seen.borrow()[..3], [Look::Dark, Look::Light, Look::Dark]);
}

fn strong() -> Vec<(String, Theme)> {
    let looks = [Look::Dark, Look::Light].into_iter().flat_map(|look| [Skin::Default, Skin::Onyx].map(|skin| Spec { look, skin, contrast: true, ..Spec::default() }));
    let picked = [0x00_0000, 0x1e_1e2e, 0x20_4060, 0x80_8080, 0x7a_1f1f, 0xff_ff00, 0x00_00ff, 0xf7_efe0, 0xff_ffff];
    let accents = [None, Some(0x00_0000), Some(0xff_ffff), Some(0xff_ff00), Some(0x30_3080), Some(0x80_8080)];
    let own = looks.clone().flat_map(|spec| picked.map(|base| Spec { base: Some(base), ..spec.clone() }));
    let all: Vec<_> = looks.chain(own).collect();
    all.into_iter()
        .flat_map(|spec| accents.map(|accent| Spec { accent, ..spec.clone() }))
        .flat_map(|spec| [None, Some(0x80_8080)].map(|ink| Spec { ink, ..spec.clone() }))
        .map(|spec| (format!("{:?} {:?} base {:06x?} accent {:06x?} ink {:06x?}", spec.look, spec.skin, spec.base, spec.accent, spec.ink), Theme::new(&spec)))
        .collect()
}

fn strong_grounds(theme: &Theme) -> Vec<Hsla> {
    let colors = &theme.colors;
    [colors.base, colors.surface, colors.card, colors.sunken, colors.popup, colors.hover, colors.press, colors.track].into_iter().chain(Tone::ALL.map(|tone| theme.wash(tone))).collect()
}

#[test]
fn high_contrast_holds_on_every_ground() {
    for (name, theme) in strong() {
        let colors = &theme.colors;
        for ground in strong_grounds(&theme) {
            assert_eq!(ground.a, 1.0, "{name}: a ground lets things through");
            let enough = |what: &str, color: Hsla, wanted: f32| {
                let found = contrast(color, ground);
                assert!(found >= wanted, "{name}: {what} {found}");
            };
            enough("text", colors.text, 7.0);
            enough("dim", colors.dim, 7.0);
            enough("faint", colors.faint, 7.0);
            for (what, line) in [("line", colors.line), ("line_strong", colors.line_strong), ("edge", colors.edge), ("edge_over", colors.edge_over), ("edge_on", colors.edge_on), ("focus", colors.focus), ("knob", colors.knob)] {
                enough(what, line, 3.0);
            }
            for tone in Tone::ALL {
                enough(&format!("{tone:?} on {ground:?}"), theme.tone(tone), 4.5);
            }
            for picked in [0x00_0000, 0xff_ffff, 0x00_00ff, 0x80_8080] {
                enough("picked", theme.paint(Paint::Custom(picked)), 4.5);
            }
            let found = contrast(colors.text, over(colors.selection, ground)).min(contrast(colors.text, over(colors.mark, ground)));
            assert!(found >= 4.5, "{name}: words under a highlight {found}");
        }
        assert!(contrast(colors.on_accent, colors.accent) >= 4.5, "{name}");
        assert!(contrast(colors.on_danger, colors.danger) >= 4.5, "{name}");
    }
}

#[test]
fn a_ground_someone_picked_keeps_its_side_and_its_hue() {
    let base = |base| Theme::new(&Spec { base: Some(base), contrast: true, ..Spec::default() }).colors.base;
    assert_eq!(base(0x00_0000), hex(0x00_0000));
    assert_eq!(base(0xff_ffff), hex(0xff_ffff));
    let blue = base(0x20_4060);
    assert!((blue.h - hex(0x20_4060).h).abs() < 0.01 && blue.l < 0.3 && blue.s > 0.4);
}

#[test]
fn without_high_contrast_there_are_no_edges() {
    for theme in all() {
        assert!(!theme.contrast);
        for edge in [theme.colors.edge, theme.colors.edge_over, theme.colors.edge_on] {
            assert_eq!(edge.a, 0.0);
        }
    }
}

fn worn(contrast: bool) -> Vec<(String, Theme)> {
    let skins = [Skin::Default, Skin::Onyx].map(|skin| Theme::new(&Spec { skin, contrast, ..Spec::default() }));
    skins.iter()
        .flat_map(|theme| Ground::ALL.map(|ground| [(format!("{:?} {ground:?}", theme.skin), theme.on(ground)), (format!("{:?} {ground:?} sheet", theme.skin), theme.on_sheet(ground))]))
        .flatten()
        .collect()
}

fn layers(colors: &Palette) -> Vec<Hsla> {
    let [card, sunken] = [colors.card, colors.sunken].map(|layer| over(layer, colors.base));
    let still = [colors.base, colors.surface, card, sunken, colors.popup];
    let hovered = still.map(|ground| over(colors.hover, ground));
    let pressed = [colors.base, colors.surface, card].map(|ground| over(colors.press, ground));
    still.into_iter().chain(hovered).chain(pressed).collect()
}

#[test]
fn every_settings_ground_keeps_words_readable_on_its_layers() {
    for (name, theme) in worn(false) {
        for ground in layers(&theme.colors) {
            for (what, color) in [("dim", theme.colors.dim), ("faint", theme.colors.faint)] {
                let found = contrast(color, ground);
                assert!(found >= 4.5, "{name} {what} {found}");
            }
            for tone in Tone::ALL {
                let found = contrast(theme.tone(tone), ground);
                assert!(found >= 4.5, "{name} {tone:?} {found}");
            }
        }
    }
}

#[test]
fn a_resting_icon_in_the_top_bar_can_be_seen_on_every_settings_ground() {
    for (contrasted, wanted) in [(false, 3.0), (true, 7.0)] {
        for (name, theme) in worn(contrasted) {
            for ground in [theme.colors.base, over(theme.colors.hover, theme.colors.base)] {
                let found = contrast(theme.tone(crate::strip::RESTING), ground);
                assert!(found >= wanted, "{name} {contrasted} {found}");
            }
        }
    }
}

#[test]
fn the_dock_can_be_read_over_a_white_wallpaper() {
    let shade = over(gpui::black().opacity(crate::desk_card::dock::SHADE), gpui::white());
    assert!(contrast(gpui::white(), shade) >= 4.5);
}

#[test]
fn words_on_light_glass_can_be_read_over_a_wallpaper_of_any_brightness() {
    let light = Theme::new(&Spec { look: Look::Light, ..Spec::default() });
    let worn = light.on_glass().expect("a light theme has its own words on glass");
    for wallpaper in [gpui::black(), Hsla { l: 0.5, ..gpui::black() }, gpui::white()] {
        let pane = over(worn.colors.base.opacity(crate::glass::thickened(0.35, 1.0)), wallpaper);
        assert!(contrast(worn.colors.text, pane) >= 4.5, "text {}", contrast(worn.colors.text, pane));
        for quiet in [worn.colors.dim, worn.colors.faint] {
            assert!(contrast(quiet, pane) >= 3.0, "quiet {}", contrast(quiet, pane));
        }
    }
    assert!(Theme::new(&Spec::default()).on_glass().is_none());
    assert_eq!((crate::glass::thickened(0.35, 0.0), crate::glass::thickened(1.0, 1.0)), (0.35, 1.0));
}

#[test]
fn a_settings_ground_keeps_the_skin_and_the_picked_colours() {
    let picked = Spec { skin: Skin::Onyx, accent: Some(0xff_8800), ink: Some(0x80_8080), font_scale: 1.25, ..Spec::default() };
    let theme = Theme::new(&picked);
    let usual = Theme::new(&Spec { skin: Skin::Onyx, ..Spec::default() });
    for ground in Ground::ALL {
        for (made, plain) in [(theme.on(ground), usual.on(ground)), (theme.on_sheet(ground), usual.on_sheet(ground)), (theme.on(ground).tinted(Some(0x20_4060), None, None), usual.on(ground))] {
            assert_eq!((made.skin, made.source.accent, made.source.ink, made.font_scale), (Skin::Onyx, Some(0xff_8800), Some(0x80_8080), 1.25));
            assert_ne!(made.colors.accent, plain.colors.accent);
        }
        assert_eq!(theme.on(ground).tinted(None, Some(0x12_3456), None).source.accent, Some(0x12_3456));
    }
}
