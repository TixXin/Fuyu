use super::*;

impl ScreenPick {
    pub(super) fn bar(&self, theme: &Rc<Theme>, area: Cut, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let told: Choose<Act> = Rc::new(move |act, window, cx| {
            let _ = this.update(cx, |this, cx| this.act(act, window, cx));
        });
        let lang = theme.lang;
        let shown: Vec<Extra> = self.spec.buttons.iter().take(SHOWN).map(|button| button.extra.clone()).collect();
        let rest: Vec<Extra> = self.spec.buttons.iter().skip(SHOWN).map(|button| button.extra.clone()).collect();
        let more = (!rest.is_empty()).then(|| {
            let picked = Rc::clone(&told);
            MenuButton::new("pick-more", move |_, _| {
                let items = rest.iter().map(|extra| MenuItem::new(extra.id.clone(), extra.name.clone()).icon(IconSource::Name(extra.icon.clone()))).collect();
                MenuSpec::new(Word::Others.shared(lang), vec![MenuGroup::new(items)])
            })
            .name(Word::Others.shared(lang))
            .size(Size::S)
            .on_pick(move |id, window, cx| picked(Act::Extra(id), window, cx))
            .into_any_element()
        });
        let view = (f32::from(self.bounds.size.width), f32::from(self.bounds.size.height));
        let size = (f32::from(self.bar.width), f32::from(self.bar.height));
        let (left, top) = geometry::bar_place(self.frame(area), size, view, GAP);
        let measure = cx.weak_entity();
        let held = div()
            .relative()
            .flex_none()
            .ml(px(left))
            .max_w(px((view.0 - GAP * 2.0).max(0.0)))
            .when(self.bar == Extent::default(), |made| made.invisible())
            .occlude()
            .flex()
            .flex_col()
            .items_end()
            .gap(theme.space(Size::Xs))
            .children(self.notice.clone().map(|notice| chrome::label(theme).whitespace_normal().child(notice)))
            .child(toolbar(theme, &self.editor, &shown, more, &told))
            .child(watch_bounds(move |bounds, cx| {
                let _ = measure.update(cx, |this, cx| {
                    if this.bar != bounds.size {
                        this.bar = bounds.size;
                        let pick = cx.entity();
                        cx.defer(move |cx| pick.update(cx, |_, cx| cx.notify()));
                    }
                });
            }));
        div().absolute().left_0().right_0().top(px(top)).flex().items_start().child(held).into_any_element()
    }

    pub(super) fn size_label(&self, theme: &Rc<Theme>, cut: Cut, editable: bool, cx: &mut Context<Self>) -> AnyElement {
        let (x, y, ..) = self.frame(cut);
        let inside = y < geometry::LABEL * theme.font_scale.max(1.0);
        let place = div().absolute().left(px(if inside { x + 6.0 } else { x }));
        let place = if inside { place.top(px(y + 6.0)) } else { place.bottom(px(f32::from(self.bounds.size.height) - y + 6.0)) };
        let text = SharedString::from(format!("{} × {}", cut.width, cut.height));
        if let Some(sizing) = self.sizing.as_ref().filter(|_| editable) {
            return place
                .w(unit(120.0))
                .occlude()
                .bg(theme.colors.popup)
                .rounded(theme.radius(Radius::Small))
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" && this.sizing.as_ref().is_some_and(|sizing| sizing.input.read(cx).settled(cx).is_some()) {
                        cx.stop_propagation();
                        this.sizing = None;
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }
                }))
                .child(sizing.input.clone())
                .into_any_element();
        }
        let label = chrome::label(theme).id("pick-size").child(text.clone());
        if !editable {
            return place.child(label).into_any_element();
        }
        let name = SharedString::from(format!("{} {text}", Word::PickSize.text(theme.lang)));
        let focus = theme.colors.focus;
        let accessible = cx.weak_entity();
        place
            .occlude()
            .child(label.role(Role::Button).aria_label(name).tab_index(1).focus_visible(move |style| style.border_color(focus)).cursor_pointer()
                .on_a11y_action(gpui::accesskit::Action::Click, move |_, window, cx| {
                    drop(accessible.update(cx, |this, cx| this.resize_by_typing(window, cx)));
                })
                .on_click(cx.listener(|this, _, window, cx| this.resize_by_typing(window, cx))))
            .into_any_element()
    }

    pub(super) fn magnifier(&self, theme: &Rc<Theme>) -> Option<AnyElement> {
        let at = self.pointer?;
        let busy = matches!(self.drag, Some(Drag::Move(..) | Drag::Mark)) || self.editor.tool().is_some();
        if busy {
            return None;
        }
        let pixel = self.pixel(at);
        let cells = chrome::around(&self.picture, pixel);
        let mut lines = Vec::new();
        if let Some(shown) = self.selection.or_else(|| self.target()) {
            lines.push(format!("{} × {}", shown.width, shown.height));
        }
        lines.push(Word::PickCopyKey.text(theme.lang).to_owned());
        lines.push(Word::PickMeasureKey.text(theme.lang).to_owned());
        let (x, y) = self.view(at);
        let view = (f32::from(self.bounds.size.width), f32::from(self.bounds.size.height));
        let (left, top) = geometry::beside((x, y), chrome::LENS, view, 20.0);
        Some(div().absolute().left(px(left)).top(px(top)).child(chrome::magnifier(theme, &cells, pixel, lines)).into_any_element())
    }

    pub(super) fn banners(theme: &Theme, lines: Vec<SharedString>) -> impl IntoElement {
        div()
            .absolute()
            .top(theme.space(Size::Xl))
            .left_0()
            .right_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(theme.space(Size::S))
            .px(theme.space(Size::M))
            .children(lines.into_iter().map(|line| chrome::label(theme).max_w_full().whitespace_normal().child(line)))
    }
}
