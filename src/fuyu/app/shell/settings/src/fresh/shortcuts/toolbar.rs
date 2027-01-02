use app_kit::{
    Radius, Reached, Ring, Size, Theme, Tone, badge::{Badge, BadgeKind}, button::{Button, ButtonStyle}, form::naming,
    icon::Icon, lively, side_shell::SideShell, tab_pill::TabPill, text::Text, unit,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Toggled, div, prelude::FluentBuilder,
};

use super::{Filter, ListenMode, Tab, copy};
use crate::{Word, fresh::{FreshSettings, body::FORM_WIDTH}};

impl FreshSettings {
    pub(super) fn shortcuts_toolbar(
        &self,
        bound: usize,
        total: usize,
        issue_count: usize,
        first_issue: Option<SharedString>,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let lang = theme.lang;
        let colors = theme.colors;
        let probing = self.shortcuts.listening.as_ref().filter(|one| one.mode == ListenMode::Probe);
        let is_probing = probing.is_some();
        let probe_trouble = probing.and_then(|one| one.trouble).map(|word| naming(word.text(lang)));

        let this = cx.weak_entity();
        let probe_focus = self.shortcuts.probe_focus.clone();
        let listen_focus = probe_focus.clone();
        let mut probe_btn = Button::new(
            "probe-key",
            if is_probing { copy::shared(copy::PROBE_LISTENING, lang) } else { copy::shared(copy::PROBE, lang) },
        )
        .icon("scan-search")
        .track_focus(probe_focus.tab_stop(lively(cx)))
        .on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.listen_shortcut(ListenMode::Probe, listen_focus.clone(), window, cx);
            });
        });
        if is_probing {
            probe_btn = probe_btn.tone(Tone::Accent);
        }
        let probe_wrap = div()
            .id("probe-wrap")
            .flex_none()
            .child(probe_btn);

        let filter_chip = |id: &'static str, kind: Filter, label: SharedString, dot: bool| {
            let active = self.shortcuts.filter == kind;
            let this = cx.weak_entity();
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label.clone())
                .aria_toggled(Toggled::from(active))
                .focusable()
                .tab_stop(lively(cx))
                .h(theme.control_height(Size::S))
                .px(theme.space(Size::M))
                .rounded(theme.radius(Radius::Small))
                .ring(theme)
                .flex()
                .items_center()
                .gap(theme.space(Size::Xs))
                .cursor_pointer()
                .when(active, |made| made.bg(theme.glass()).shadow(theme.glass_edge()))
                .when(!active, |made| made.text_color(colors.dim).hover(move |style| style.text_color(colors.text)))
                .children(dot.then(|| Badge::new(BadgeKind::Dot).paint(Tone::Danger)))
                .child(Text::plain("label", label).size(Size::S))
                .on_activate(move |_, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.shortcuts.filter = kind;
                        cx.notify();
                    });
                })
        };

        let bound_label: SharedString = format!("{} {bound}", copy::text(copy::FILTER_BOUND, lang)).into();
        let issue_label: SharedString = if issue_count > 0 {
            format!("{} {issue_count}", copy::text(copy::FILTER_ISSUE, lang)).into()
        } else {
            copy::shared(copy::FILTER_ISSUE, lang)
        };
        let filters = div()
            .flex_none()
            .p(unit(3.0))
            .rounded(theme.radius(Radius::Medium))
            .bg(theme.glass_bed())
            .flex()
            .items_center()
            .gap(unit(2.0))
            .child(filter_chip("filter-all", Filter::All, Word::ShownAll.shared(lang), false))
            .child(filter_chip("filter-bound", Filter::Bound, bound_label, false))
            .child(filter_chip("filter-issue", Filter::Issue, issue_label, issue_count > 0));

        let row_one = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme.space(Size::S))
            .child(div().flex_1().min_w(unit(180.0)).child(self.shortcuts.search.clone()))
            .child(probe_wrap)
            .child(filters);

        let mut tabs = TabPill::new("shortcuts-tabs", Word::TabShortcuts.shared(lang)).small().picked(self.shortcuts.tab.id());
        for (tab, id, icon, say) in Tab::ALL {
            let label = if tab == Tab::Global && total > 0 {
                format!("{} · {total}", copy::text(say, lang)).into()
            } else {
                copy::shared(say, lang)
            };
            tabs = tabs.tab(id, label, icon);
        }
        let pick_this = cx.weak_entity();
        tabs = tabs.on_pick(move |id, window, cx| {
            if let Some(tab) = Tab::find(&id) {
                let _ = pick_this.update(cx, |this, cx| {
                    this.stop_shortcut_listen(window, cx);
                    this.shortcuts.tab = tab;
                    cx.notify();
                });
            }
        });

        let bound_stat: SharedString = copy::text(copy::STAT_BOUND, lang).replace("{}", &format!("{bound}/{total}")).into();
        let status: AnyElement = if let Some(target) = first_issue.filter(|_| issue_count > 0) {
            let jump_this = cx.weak_entity();
            let text: SharedString = copy::text(copy::STAT_ISSUES, lang).replace("{}", &issue_count.to_string()).into();
            Button::new("jump-issue", text)
                .size(Size::S)
                .style(ButtonStyle::Ghost)
                .tone(Tone::Danger)
                .icon("triangle-alert")
                .on_press(move |window, cx| {
                    let _ = jump_this.update(cx, |this, cx| this.point_shortcut(target.clone(), window, cx));
                })
                .into_any_element()
        } else {
            div()
                .flex()
                .items_center()
                .gap(theme.space(Size::Xs))
                .child(Badge::new(BadgeKind::Dot).paint(Tone::Good))
                .child(Text::plain("clean", copy::shared(copy::STAT_CLEAN, lang)).size(Size::S).paint(Tone::Good))
                .into_any_element()
        };

        let summary = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(theme.space(Size::S))
            .child(Text::plain("bound", bound_stat).size(Size::S).paint(Tone::Dim))
            .child(Text::plain("dot", "·").size(Size::S).paint(Tone::Dim))
            .child(status);

        let row_two = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(theme.space(Size::S))
            .child(tabs)
            .when(!self.shortcuts.is_narrow(), |made| made.child(summary));

        let probe_error = probe_trouble.map(|text| {
            div()
                .w_full()
                .px(theme.space(Size::M))
                .py(theme.space(Size::Xs))
                .rounded(theme.radius(Radius::Medium))
                .bg(theme.wash(Tone::Warn))
                .flex()
                .items_center()
                .gap(theme.space(Size::S))
                .child(Icon::new("triangle-alert").size(Size::S).paint(Tone::Warn))
                .child(Text::plain("probe-trouble", text).size(Size::S).paint(Tone::Warn))
        });

        let probe_bar = self.shortcuts.probe.as_ref().map(|result| self.probe_banner(result, theme, cx));

        div()
            .flex_none()
            .w_full()
            .border_b_1()
            .border_color(colors.line)
            .px(unit(SideShell::INSET))
            .pt(unit(crate::fresh::body::TOP))
            .pb(theme.space(Size::M))
            .child(
                div()
                    .w_full()
                    .max_w(unit(FORM_WIDTH))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap(theme.space(Size::M))
                    .child(row_one)
                    .children(probe_error)
                    .children(probe_bar)
                    .child(row_two),
            )
            .into_any_element()
    }
}
