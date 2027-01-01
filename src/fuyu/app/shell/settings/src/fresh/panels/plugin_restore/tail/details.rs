use std::rc::Rc;

use app_kit::{
    Lang, Radius, Size, Theme, Tone, button::{Button, ButtonStyle}, plain_key, roll::Roll, text::Text, unit,
};
use gpui::{
    AnyElement, App, Context, EntityId, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, WeakEntity,
    Window, accesskit::Action, div, prelude::FluentBuilder, transparent_black,
};

use super::{Word, label::Detail, pages};
use super::super::{FreshSettings, Panel};
use super::super::super::restore_scope;

pub(in super::super) struct Details {
    owner: WeakEntity<FreshSettings>,
    focus: FocusHandle,
    roll: Roll,
    rows: Rc<Vec<Detail>>,
    revision: usize,
    source: Option<(u64, bool, Lang)>,
    at: usize,
    first: bool,
}

impl Details {
    pub(super) fn new(owner: WeakEntity<FreshSettings>, cx: &Context<Self>) -> Self {
        Self {
            owner, focus: cx.focus_handle().tab_stop(true), roll: Roll::default(),
            rows: Rc::default(), revision: 0, source: None, at: 0, first: true,
        }
    }

    fn refresh(&mut self, view: &FreshSettings, cx: &App) {
        let revision = view.panels.restore.revision;
        let source = (view.reading.get(), view.loaded, view.panels.lang);
        if self.revision == revision && self.source == Some(source) { return; }
        let rows = Detail::rows(view);
        self.at = self.rows.get(self.at).and_then(|old| {
            rows.iter().position(|row| row.status == old.status && row.matches(old))
                .or_else(|| rows.iter().position(|row| row.matches(old)))
        }).unwrap_or_else(|| self.at.min(rows.len().saturating_sub(1)));
        self.revision = revision;
        self.source = Some(source);
        self.roll.lay(rows.len(), cx);
        self.rows = Rc::new(rows);
        self.roll.reveal(self.at);
    }

    fn pick(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if at >= self.rows.len() { return; }
        self.at = at;
        self.roll.reveal(at);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn navigate(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = plain_key(event) else { return };
        let last = self.rows.len().saturating_sub(1);
        let next = match key {
            "home" => 0,
            "end" => last,
            "up" => self.at.saturating_sub(1),
            "down" => (self.at + 1).min(last),
            "pageup" => self.at.saturating_sub(5),
            "pagedown" => (self.at + 5).min(last),
            "enter" if self.focus.is_focused(window) => {
                cx.stop_propagation();
                if !event.is_held && let Some(row) = self.rows.get(self.at).filter(|row| row.available) {
                    self.visit(row.id.clone(), window, cx);
                }
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        self.pick(next, window, cx);
    }

    fn visit(&self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let active = cx.entity_id();
        let _ = self.owner.update(cx, |view, cx| {
            let restore = &view.panels.restore;
            if !view.showing_details(active) || self.revision != restore.revision
                || !view.sides.read(cx).is_open() || view.panels.list.busy()
                || view.asking_quit || view.options
            {
                return;
            }
            if !self.rows.get(self.at).is_some_and(|row| row.id == id && row.can_visit(view)) {
                cx.notify();
                return;
            }
            if !view.may_visit(window, cx) { return; }
            view.panels.bound_tail = None;
            view.panels.restore.details = None;
            view.land(window, cx);
            view.go(pages::page_of(&id).to_owned().into(), window, cx);
            view.point_field(Panel::Changed, &id, window, cx);
            cx.notify();
        });
    }

    fn list(&self, lang: Lang, window: &Window, cx: &Context<Self>) -> AnyElement {
        let rows = self.rows.clone();
        let this = cx.weak_entity();
        let current = self.at;
        let focused = self.focus.is_focused(window);
        let revision = self.revision;
        self.roll.rows(move |at, _, cx| {
            let row = &rows[at];
            let theme = Theme::of(cx);
            let on = current == at;
            let edge = if focused { theme.colors.focus } else { theme.colors.edge_on };
            let tone = if row.status == Word::RestoreAvailable { Tone::Accent } else { Tone::Warn };
            let name = format!("{} / {} · {}", at + 1, rows.len(), row.name(lang));
            let choose = {
                let this = this.clone();
                move |window: &mut Window, cx: &mut App| {
                    let _ = this.update(cx, |this, cx| {
                        if this.revision == revision { this.pick(at, window, cx); }
                    });
                }
            };
            let mouse = choose.clone();
            div().id((gpui::ElementId::from(("restore-detail", revision)), at.to_string())).role(Role::ListBoxOption)
                .aria_label(name).aria_selected(on)
                .when(on && focused, |item| item.aria_active_descendant())
                .w_full().flex().flex_col().px(theme.space(Size::M)).py(theme.space(Size::S))
                .rounded(theme.radius(Radius::Medium)).border_1().border_color(transparent_black())
                .when(on, |item| item.bg(theme.colors.hover).border_color(edge))
                .when(!on, |item| item.hover(move |style| style.bg(theme.colors.hover).border_color(theme.colors.edge_over)))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| mouse(window, cx))
                .on_a11y_action(Action::Click, move |_, window, cx| choose(window, cx))
                .child(Text::plain("outcome", format!("{} · {}", row.status.text(lang), row.origin))
                    .size(Size::S).bold(true).paint(tone))
                .child(Text::plain("field", row.title.clone()).size(Size::M))
                .children((!row.reason.is_empty()).then(|| Text::plain("why", row.reason.clone()).size(Size::S).paint(Tone::Dim)))
                .into_any_element()
        }).into_any_element()
    }
}

impl FreshSettings {
    fn showing_details(&self, active: EntityId) -> bool {
        self.panels.panel == Panel::Changed
            && self.panels.restore.details.as_ref().is_some_and(|shown| shown.entity_id() == active)
    }
}

impl Render for Details {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let lang = theme.lang;
        let _ = self.owner.clone().read_with(cx, |view, cx| self.refresh(view, cx));
        if self.first {
            self.first = false;
            window.focus(&self.focus, cx);
        }
        let active = cx.entity_id();
        let close = self.owner.clone();
        let title = Word::RestoreResults.shared(lang);
        let count = format!("{} / {}", self.at + 1, self.rows.len());
        let size = |n| unit(n).to_pixels(window.rem_size());
        let small = theme.line_height(Size::S).to_pixels(window.rem_size());
        let row = small + theme.line_height(Size::M).to_pixels(window.rem_size())
            + theme.space(Size::S).to_pixels(window.rem_size()) * 2.0 + size(3.0);
        let notes = self.rows.iter().filter(|entry| !entry.reason.is_empty()).count();
        let content = row * self.rows.len() as f32 + small * notes as f32;
        let height = (window.viewport_size().height * 0.86 - size(130.0))
            .min(size(444.0)).min(content).max(size(96.0));
        let current = self.rows.get(self.at);
        let head = div().w_full().flex().items_center().gap(theme.space(Size::M))
            .child(div().flex_1().min_w_0().child(Text::plain("title", title.clone()).bold(true)))
            .child(Text::plain("position", count).size(Size::S).paint(Tone::Dim))
            .child(Button::icon_only("close-results", "x", Word::Close.shared(lang))
                .size(Size::S).style(ButtonStyle::Ghost).on_press(move |_, cx| {
                    let _ = close.update(cx, |view, cx| {
                        if view.showing_details(active) {
                            view.panels.bound_tail = None;
                            view.panels.restore.details = None;
                            cx.notify();
                        }
                    });
                }));
        let visit = current.filter(|row| row.available).map(|row| {
            let this = cx.weak_entity();
            let id = row.id.clone();
            let revision = self.revision;
            let at = self.at;
            let label = Word::RestoreLocate.shared(lang);
            Button::new((gpui::ElementId::from(("locate-result", revision)), at.to_string()), label.clone())
                .size(Size::S).name(format!("{label} · {}", row.name(lang)))
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        if this.revision == revision && this.at == at {
                            this.visit(id.clone(), window, cx);
                        }
                    });
                })
        });
        div().w_full().flex().flex_col().gap(theme.space(Size::M))
            .on_key_down(restore_scope::stop_undo)
            .on_key_down(cx.listener(Self::navigate))
            .child(head)
            .child(div().id("restore-results-list").role(Role::ListBox).aria_label(title)
                .track_focus(&self.focus).w_full().h(height).child(self.list(lang, window, cx)))
            .child(div().flex().items_center().justify_between().gap(theme.space(Size::M))
                .child(Text::plain("keys", "↑ ↓   Home / End   Esc").size(Size::S).paint(Tone::Dim))
                .children(visit))
    }
}
