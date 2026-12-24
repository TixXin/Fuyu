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
