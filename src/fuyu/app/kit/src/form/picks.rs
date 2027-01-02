use std::{path::Path, rc::Rc};

use gpui::{AnyElement, Context, ExternalPaths, Hsla, InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Toggled, Window, div, prelude::FluentBuilder};

use crate::{reach::Reached, button::{Button, ButtonStyle}, calendar_month::{CalendarMonth, Day}, control::{Cut, Lettered, Ring}, icon::Icon, popover::Popover, slider::{SlidePhase, Slider}, theme::{Radius, Size, Theme, Tone, best_on, hex, unit}, words::{Lang, Word}};

use super::{Field, Form, FormBrowse, Value};

type Tell = Rc<dyn Fn(SharedString, &mut gpui::App)>;

const SWATCHES: [u32; 12] = [0xEF_4444, 0xF9_7316, 0xF5_9E0B, 0x84_CC16, 0x22_C55E, 0x14_B8A6, 0x06_B6D4, 0x3B_82F6, 0x63_66F1, 0xA8_55F7, 0xEC_4899, 0x64_748B];

pub(super) fn parse(text: &str) -> Option<Hsla> {
    let digits = text.trim().trim_start_matches('#');
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    u32::from_str_radix(digits, 16).ok().map(hex)
}

pub(super) fn write(made: Hsla) -> SharedString {
    let made = gpui::Rgba::from(made);
    let part = |part: f32| (part.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", part(made.r), part(made.g), part(made.b)).into()
}

pub(super) fn end_of(path: &str) -> SharedString {
    let parts: Vec<_> = path.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
    match parts.as_slice() {
        [] => path.to_owned().into(),
        [one] => (*one).to_owned().into(),
        [.., folder, last] => format!("{folder}{}{last}", std::path::MAIN_SEPARATOR).into(),
    }
}

pub(super) fn takes(path: &Path, folder: bool) -> bool {
    let bundle = cfg!(target_os = "macos") && path.extension().is_some_and(|end| end.eq_ignore_ascii_case("app"));
    (path.is_dir() && !bundle) == folder
}

fn day_words(day: Day, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("{}年{}月{}日", day.year(), day.month(), day.day()).into(),
        Lang::En => format!("{:04}-{:02}-{:02}", day.year(), day.month(), day.day()).into(),
    }
}

#[derive(Clone, Debug)]
struct ColorDraft {
    synced: SharedString,
    committed: Hsla,
    hsl: Hsla,
    dragging: bool,
}

impl Form {
    fn hand(field: &Field, cx: &Context<Self>) -> Tell {
        let (this, key) = (cx.entity().downgrade(), field.key.clone());
        Rc::new(move |text, cx| {
            let _ = this.update(cx, |this, cx| this.change(&key, Value::Text(text), cx));
        })
    }

    pub(super) fn clear(field: &Field, theme: &Theme, cx: &Context<Self>) -> Button {
        let tell = Self::hand(field, cx);
        let asks = matches!(field.control, super::Control::Credential { .. });
        Button::icon_only("clear", "x", format!("{} {}", Word::Clear.text(theme.lang), field.title)).size(Size::S).style(ButtonStyle::Ghost)
            .when(asks, |button| button.confirm(Word::ClearSure.shared(theme.lang)))
            .on_press(move |window, cx| {
                if asks && window.last_input_was_keyboard() { window.focus_next(cx); }
                tell(SharedString::default(), cx);
            })
    }

    pub(super) fn color(&self, field: &Field, value: &SharedString, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let off = !field.blocked.is_empty();
        let tell = Self::hand(field, cx);
        let now = parse(value);
        let (name, line) = (field.title.clone(), theme.colors.line_strong);
        let seen = now.or(field.inherited);
        let external = seen.unwrap_or(theme.colors.accent);
        let external_hex = write(external);
        let draft_key = SharedString::from(format!("color-hsl:{:?}:{}:{}", cx.entity_id(), self.spec.name, field.key));
        let draft = window.use_keyed_state(draft_key, cx, |_, _| ColorDraft {
            synced: external_hex.clone(),
            committed: external,
            hsl: external,
            dragging: false,
        });
        draft.update(cx, |draft, _| {
            if !draft.dragging && draft.synced != external_hex {
                draft.synced = external_hex.clone();
                draft.committed = external;
                draft.hsl = external;
            }
        });
        let active = draft.read(cx).clone();
        let preview = if active.dragging { Some(active.hsl) } else { seen };
        let words = if active.dragging {
            write(active.hsl)
        } else if now.is_some() {
            value.clone()
        } else {
            seen.map_or_else(|| Word::NotSet.shared(theme.lang), write)
        };
        let swatch = div().flex_none().size(theme.control_height(Size::M)).rounded(theme.radius(Radius::Medium)).border_1().border_color(line).when_some(preview, |made, preview| made.bg(preview));
        let open = Button::new("open", words.clone()).name(format!("{name} {words}")).disabled(off);
        let form = cx.weak_entity();
        let picker = Popover::button("color", open, move |_, cx| {
            let theme = Theme::of(cx);
            let current = draft.read(cx).hsl;
            let rows = SWATCHES.map(|made| {
                let (made, tell, draft) = (hex(made), Rc::clone(&tell), draft.clone());
                let picked = now.is_some_and(|now| write(now) == write(made));
                div()
                    .id(write(made))
                    .role(Role::Button)
                    .aria_label(write(made))
                    .aria_toggled(Toggled::from(picked))
                    .tab_index(0)
                    .size(unit(28.0))
                    .rounded_full()
                    .ring(&theme)
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(made)
                    .text_color(best_on(made))
                    .when(picked, |one| one.child(Icon::new("check").size(Size::S)))
                    .on_activate(move |_, _, cx| {
                        let written = write(made);
                        draft.update(cx, |draft, cx| {
                            draft.committed = made;
                            draft.hsl = made;
                            draft.synced = written.clone();
                            draft.dragging = false;
                            cx.notify();
                        });
                        tell(written, cx);
                    })
            });
            let slide = |id: &'static str, word: Word, most: f64, value: f32, set: fn(Hsla, f32) -> Hsla| {
                let (tell, move_draft, change_draft, slide_draft) = (Rc::clone(&tell), draft.clone(), draft.clone(), draft.clone());
                let (move_form, change_form, slide_form) = (form.clone(), form.clone(), form.clone());
                let share = most as f32;
                let slider = Slider::new(id, word.shared(theme.lang), 0.0, most, f64::from((value * share).round()))
                    .reading(true)
                    .wheel(false)
                    .on_move(move |value, _, cx| {
                        move_draft.update(cx, |draft, cx| {
                            draft.hsl = set(draft.hsl, value as f32 / share);
                            draft.dragging = true;
                            cx.notify();
                        });
                        let _ = move_form.update(cx, |_, cx| cx.notify());
                    })
                    .on_slide(move |event, _, cx| {
                        if matches!(event.phase, SlidePhase::Cancel | SlidePhase::Unchanged) {
                            let reset = slide_draft.update(cx, |draft, cx| {
                                let changed = draft.dragging || draft.hsl != draft.committed;
                                draft.dragging = false;
                                draft.hsl = draft.committed;
                                if changed {
                                    cx.notify();
                                }
                                changed
                            });
                            if reset {
                                let _ = slide_form.update(cx, |_, cx| cx.notify());
                            }
                        }
                    })
                    .on_change(move |value, _, cx| {
                        let written = change_draft.update(cx, |draft, cx| {
                            let next = set(draft.hsl, value as f32 / share);
                            draft.committed = next;
                            draft.hsl = next;
                            draft.synced = write(next);
                            draft.dragging = false;
                            cx.notify();
                            draft.synced.clone()
                        });
                        let _ = change_form.update(cx, |_, cx| cx.notify());
                        tell(written, cx);
                    });
                div().w_full().flex().flex_col().child(div().sized(&theme, Size::S).text_color(theme.colors.dim).child(word.shared(theme.lang))).child(slider)
            };
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(theme.space(Size::M))
                .child(div().flex().flex_wrap().gap(theme.space(Size::S)).children(rows))
                .child(slide("hue", Word::Hue, 360.0, current.h, |made, h| Hsla { h, ..made }))
                .child(slide("strength", Word::Strength, 100.0, current.s, |made, s| Hsla { s, ..made }))
                .child(slide("light", Word::Light, 100.0, current.l, |made, l| Hsla { l, ..made }))
                .into_any_element()
        })
        .name(field.title.clone())
        .width(260.0);
        let clear = (!off && !value.is_empty() && (matches!(field.control, super::Control::AutoColor { .. }) || field.default == Some(Value::Text(SharedString::default())))).then(|| Self::clear(field, theme, cx));
        div().flex().items_center().gap(theme.space(Size::S)).children(clear).child(swatch).child(picker).into_any_element()
    }

    pub(super) fn date(field: &Field, value: &SharedString, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let off = !field.blocked.is_empty();
        let tell = Self::hand(field, cx);
        let day = Day::parse(value);
        let words = day.map_or_else(|| Word::NotSet.shared(theme.lang), |day| day_words(day, theme.lang));
        let name = field.title.clone();
        let open = Button::new("open", words.clone()).icon("calendar-days").name(format!("{name} {words}")).disabled(off);
        let picker = Popover::button("date", open, move |_, _| {
            let tell = Rc::clone(&tell);
            let month = CalendarMonth::new("month", name.clone()).compact(true).selected(day).on_pick(move |day, _, cx| tell(format!("{:04}-{:02}-{:02}", day.year(), day.month(), day.day()).into(), cx));
            month.into_any_element()
        })
        .name(field.title.clone())
        .width(280.0);
        let clear = (!off && !value.is_empty()).then(|| Self::clear(field, theme, cx));
        div().flex().items_center().gap(theme.space(Size::Xs)).children(clear).child(picker).into_any_element()
    }

    pub(super) fn path(field: &Field, value: &SharedString, folder: bool, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let off = !field.blocked.is_empty();
        let (this, key) = (cx.entity().downgrade(), field.key.clone());
        let browse = Button::new("browse", Word::Browse.shared(theme.lang)).name(format!("{} {}", Word::Browse.text(theme.lang), field.title)).disabled(off).on_press(move |_, cx| {
            let _ = this.update(cx, |_, cx| cx.emit(FormBrowse { key: key.clone(), folder }));
        });
        let clear = (!off && !value.is_empty()).then(|| Self::clear(field, theme, cx));
        let (tell, over) = (Self::hand(field, cx), theme.colors.accent);
        let words = if value.is_empty() { Word::NotSet.shared(theme.lang) } else { end_of(value) };
        div()
            .id("path")
            .w_full()
            .flex()
            .items_center()
            .gap(theme.space(Size::Xs))
            .p(unit(1.0))
            .rounded(theme.radius(Radius::Medium))
            .border_1()
            .border_color(gpui::transparent_black())
            .when(!off, |made| {
                made.can_drop(move |dragged, _, _| dragged.downcast_ref::<ExternalPaths>().is_some_and(|paths| paths.paths().first().is_some_and(|path| takes(path, folder))))
                    .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(over))
                    .on_drop(move |paths: &ExternalPaths, _, cx| {
                        if let Some(path) = paths.paths().first() {
                            tell(path.to_string_lossy().into_owned().into(), cx);
                        }
                    })
            })
            .child(Icon::new(if folder { "folder" } else { "file" }).size(Size::S).paint(Tone::Dim))
            .child(div().id("where").role(Role::Label).aria_label(if value.is_empty() { words.clone() } else { value.clone() }).flex_1().min_w_0().cut().sized(theme, Size::S).text_color(theme.colors.dim).child(words))
            .children(clear)
            .child(browse)
            .into_any_element()
    }
}

impl Form {
    pub(super) fn files(field: &Field, paths: &[SharedString], multiple: bool, folder: bool, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        use super::FormAction;
        let off = !field.blocked.is_empty();
        let (this, key) = (cx.entity().downgrade(), field.key.clone());
        let browse = Button::new("browse", Word::Browse.shared(theme.lang)).disabled(off).on_press(move |_, cx| {
            let _ = this.update(cx, |_, cx| cx.emit(FormAction::Browse { key: key.clone() }));
        });
        let (this, key) = (cx.entity().downgrade(), field.key.clone());
        let clear = (!off && !paths.is_empty()).then(|| {
            Button::icon_only("clear", "x", Word::Clear.shared(theme.lang)).on_press(move |_, cx| {
                let _ = this.update(cx, |_, cx| cx.emit(FormAction::Paths { key: key.clone(), paths: Vec::new() }));
            })
        });
        let (this, key) = (cx.entity().downgrade(), field.key.clone());
        let over = theme.colors.accent;
        let shown = paths.iter().map(|path| div().w_full().child(path.clone()));
        div().id("files").w_full().flex().flex_wrap().items_center().gap(theme.space(Size::S))
            .p(unit(1.0))
            .rounded(theme.radius(Radius::Medium))
            .border_1()
            .border_color(gpui::transparent_black())
            .when(!off, |made| made
                .can_drop(move |dragged, _, _| dragged.downcast_ref::<ExternalPaths>().is_some_and(|paths| {
                    if multiple {
                        paths.paths().iter().any(|path| takes(path, folder))
                    } else {
                        paths.paths().first().is_some_and(|path| takes(path, folder))
                    }
                }))
                .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(over))
                .on_drop(move |paths: &ExternalPaths, _, cx| {
                    let paths: Vec<_> = if multiple {
                        paths.paths().iter().filter(|path| takes(path, folder))
                            .map(|path| path.to_string_lossy().into_owned().into()).collect()
                    } else {
                        paths.paths().first().filter(|path| takes(path, folder))
                            .map(|path| path.to_string_lossy().into_owned().into()).into_iter().collect()
                    };
                    if !paths.is_empty() {
                        let _ = this.update(cx, |_, cx| cx.emit(FormAction::Paths { key: key.clone(), paths }));
                    }
                }))
            .child(Icon::new(if folder { "folder" } else { "file" }).size(Size::S).paint(Tone::Dim))
            .child(div().flex_1().min_w_0().flex().flex_col().children(shown))
            .children(clear).child(browse).into_any_element()
    }
}
