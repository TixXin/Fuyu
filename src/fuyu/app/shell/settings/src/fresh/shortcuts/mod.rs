mod copy;
mod global;
mod island;
mod reference;

use std::rc::Rc;

use app_kit::{
    Keys, Lang, Radius, Size, Theme, Tone,
    badge::{Badge, BadgeKind},
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    form::{Caught, Value, caught, naming},
    icon::Icon,
    input::{Input, InputSent, InputSpec, SendWhen, draw},
    side_shell::SideShell,
    tab_pill::TabPill,
    text::Text,
    unit,
};
use app_shell_core::pages::shortcut::{NEXT, PREVIOUS, in_effect};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, Keystroke,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, canvas,
    div, prelude::FluentBuilder,
};

use super::{FreshSettings, body::FORM_WIDTH, pages};
use crate::{Word, commands, island_keys, search::hits::Query, spec::said};

const NARROW: f32 = 620.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::fresh) enum Tab {
    #[default]
    All,
    Global,
    Island,
    Reference,
}

impl Tab {
    const ALL: [(Self, &'static str, &'static str, copy::Say); 4] = [
        (Self::All, "all", "layout-grid", copy::TAB_ALL),
        (Self::Global, "global", "globe", copy::TAB_GLOBAL),
        (Self::Island, "island", "keyboard", copy::TAB_ISLAND),
        (Self::Reference, "reference", "book-open", copy::TAB_REFERENCE),
    ];

    const fn id(self) -> &'static str {
        Self::ALL[self as usize].1
    }

    fn find(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.1 == id).map(|one| one.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::fresh) enum Filter {
    #[default]
    All,
    Bound,
    Issue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ListenMode {
    Record(SharedString),
    Probe,
}

pub(super) struct Listening {
    pub(super) mode: ListenMode,
    pub(super) focus: FocusHandle,
    pub(super) trouble: Option<app_kit::Word>,
    _left: Subscription,
}

#[derive(Clone, Debug)]
pub(super) struct ProbeMatch {
    pub(super) key: SharedString,
    pub(super) title: SharedString,
    pub(super) group: SharedString,
}

#[derive(Clone, Debug)]
pub(super) struct ProbeResult {
    pub(super) keys: SharedString,
    pub(super) matches: Vec<ProbeMatch>,
}

pub(in crate::fresh) struct Shortcuts {
    pub(super) search: Entity<Input>,
    pub(super) query: SharedString,
    pub(super) tab: Tab,
    pub(super) filter: Filter,
    pub(super) listening: Option<Listening>,
    pub(super) probe: Option<ProbeResult>,
    pub(super) pointed: Option<SharedString>,
    point_clear: Option<Task<()>>,
    pub(super) width: f32,
    _heard: Subscription,
}

fn search_spec(lang: Lang) -> InputSpec {
    let label = copy::shared(copy::SEARCH, lang);
    InputSpec {
        name: label.clone(),
        placeholder: label,
        send: SendWhen::Every,
        max_chars: 100,
        wipes: true,
        before: Some(draw(|_, _| Icon::new("search").size(Size::S).paint(Tone::Dim).into_any_element())),
        ..InputSpec::default()
    }
}

impl Shortcuts {
    pub(in crate::fresh) fn new(lang: Lang, window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        let search = cx.new(|cx| Input::new(search_spec(lang), window, cx));
        let heard = cx.subscribe(&search, |this, _, sent: &InputSent, cx| {
            let (InputSent::Text(text) | InputSent::Entered(text)) = sent;
            if this.shortcuts.query != *text {
                this.shortcuts.query = text.clone();
                cx.notify();
            }
        });
        Self {
            search,
            query: SharedString::default(),
            tab: Tab::default(),
            filter: Filter::default(),
            listening: None,
            probe: None,
            pointed: None,
            point_clear: None,
            width: 0.0,
            _heard: heard,
        }
    }

    pub(in crate::fresh) fn speak(&self, lang: Lang, window: &mut Window, cx: &mut App) {
        self.search.update(cx, |search, cx| search.respec(search_spec(lang), window, cx));
    }

    pub(super) fn is_narrow(&self) -> bool {
        self.width > 0.0 && self.width < NARROW
    }

    pub(super) fn clear_filters(&mut self, window: &mut Window, cx: &mut App) {
        self.query = SharedString::default();
        self.filter = Filter::All;
        self.search.update(cx, |search, cx| search.set_text("", window, cx));
    }

    fn measure(&self, cx: &Context<FreshSettings>) -> impl IntoElement + use<> {
        let (this, known) = (cx.entity().downgrade(), self.width);
        canvas(move |bounds, window, cx| {
            let scale = Theme::of(cx).font_scale.max(1.0);
            let width = (bounds.size.width / window.rem_size() * 16.0 / scale).round();
            if (width - known).abs() >= 4.0 {
                cx.defer(move |cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.shortcuts.width = width;
                        cx.notify();
                    });
                });
            }
        }, |_, (), _, _| {}).absolute().size_full()
    }
}

pub(super) fn drawn(keys: &str) -> SharedString {
    Keys::system_wide(keys).shown()
}

pub(super) fn matches_text(query: &mut Option<Query<'_>>, zh: &str, en: &str, extra: &[&str]) -> bool {
    let Some(query) = query.as_mut() else { return true };
    query.rank(zh, en, extra).is_some()
}

pub(super) fn section_head(title: SharedString, badge: Option<SharedString>, theme: &Theme) -> AnyElement {
    div()
        .w_full()
        .px(theme.space(Size::Xs))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(theme.space(Size::S))
        .child(
            div()
                .id(title.clone())
                .role(Role::Heading)
                .aria_label(title.clone())
                .child(Text::plain("heading", title).size(Size::S).bold(true)),
        )
        .children(badge.map(|text| Badge::text(text).paint(Tone::Dim)))
        .into_any_element()
}

impl FreshSettings {
    pub(in crate::fresh) fn enter_shortcuts(&mut self, to: &str, from: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_shortcut_listen(window, cx);
        if to == pages::PLUGIN_KEYS {
            self.shortcuts.tab = Tab::Global;
        } else if to == pages::WINDOW_KEYS {
            self.shortcuts.tab = Tab::Reference;
        } else if to == crate::pages::SHORTCUTS && !pages::is_shortcut_area(from) {
            self.shortcuts.tab = Tab::All;
        }
    }

    pub(in crate::fresh) fn stop_shortcut_listen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(listening) = self.shortcuts.listening.take() {
            app_kit::catch_keys(cx.entity_id(), None, window, cx);
            if matches!(listening.mode, ListenMode::Record(_)) {
                self.end_command_listen(window, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn listen_shortcut(&mut self, mode: ListenMode, window: &mut Window, cx: &mut Context<Self>) {
        let same = self.shortcuts.listening.as_ref().is_some_and(|one| one.mode == mode);
        self.stop_shortcut_listen(window, cx);
        if same {
            return;
        }
        let focus = cx.focus_handle();
        let left = cx.on_blur(&focus, window, |this, window, cx| this.stop_shortcut_listen(window, cx));
        window.focus(&focus, cx);
        if let ListenMode::Record(key) = &mode {
            self.begin_command_listen(key);
        }
        let this = cx.entity().downgrade();
        app_kit::catch_keys(
            cx.entity_id(),
            Some(Rc::new(move |pressed: &Keystroke, window: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| this.hear_shortcut_key(pressed, window, cx)).unwrap_or_default()
            })),
            window,
            cx,
        );
        self.shortcuts.listening = Some(Listening { mode, focus, trouble: None, _left: left });
        cx.notify();
    }

    fn hear_shortcut_key(&mut self, pressed: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(mode) = self.shortcuts.listening.as_ref()
            .filter(|listening| listening.focus.is_focused(window))
            .map(|listening| listening.mode.clone())
        else {
            return false;
        };
        let trouble = match caught(pressed, cx) {
            Caught::Keys(keys) => {
                self.stop_shortcut_listen(window, cx);
                match mode {
                    ListenMode::Record(key) => self.apply_shortcut_value(key, Value::Text(keys.into()), window, cx),
                    ListenMode::Probe => {
                        let lang = Theme::of(cx).lang;
                        let matches = self.find_shortcut_owners(&keys, lang);
                        self.shortcuts.probe = Some(ProbeResult { keys: keys.into(), matches });
                        cx.notify();
                    }
                }
                return true;
            }
            Caught::Clear => {
                self.stop_shortcut_listen(window, cx);
                match mode {
                    ListenMode::Record(key) => self.apply_shortcut_value(key, Value::Text(SharedString::default()), window, cx),
                    ListenMode::Probe => {
                        self.shortcuts.probe = None;
                        cx.notify();
                    }
                }
                return true;
            }
            Caught::Leave => {
                self.stop_shortcut_listen(window, cx);
                return pressed.key != "tab";
            }
            Caught::Wait => return true,
            Caught::NeedsMore => app_kit::Word::NeedsMore,
            Caught::NotThis => app_kit::Word::NotThisKey,
        };
        if let Some(listening) = &mut self.shortcuts.listening {
            listening.trouble = Some(trouble);
        }
        cx.notify();
        true
    }

    fn find_shortcut_owners(&self, keys: &str, lang: Lang) -> Vec<ProbeMatch> {
        let wanted = Keys::system_wide(keys);
        let mut found = Vec::new();
        for cmd in &self.known.facts.commands {
            if !cmd.key.is_empty() && Keys::system_wide(&cmd.key) == wanted {
                let group = if cmd.plugin == island_keys::OWNER {
                    island_keys::title()
                } else {
                    cmd.plugin_title.clone()
                };
                found.push(ProbeMatch {
                    key: commands::key(&cmd.plugin, &cmd.id),
                    title: said(&cmd.title, lang),
                    group: said(&group, lang),
                });
            }
        }
        let next = in_effect(&self.known.island.next, NEXT);
        if Keys::system_wide(&next) == wanted {
            found.push(ProbeMatch {
                key: "island/next".into(),
                title: copy::shared(copy::NEXT_TITLE, lang),
                group: copy::shared(copy::SECTION_PAGING, lang),
            });
        }
        let previous = in_effect(&self.known.island.previous, PREVIOUS);
        if Keys::system_wide(&previous) == wanted {
            found.push(ProbeMatch {
                key: "island/previous".into(),
                title: copy::shared(copy::PREV_TITLE, lang),
                group: copy::shared(copy::SECTION_PAGING, lang),
            });
        }
        found
    }

    pub(in crate::fresh) fn point_shortcut(&mut self, key: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_shortcut_listen(window, cx);
        self.shortcuts.clear_filters(window, cx);
        if commands::parts(&key).is_some() {
            if !matches!(self.shortcuts.tab, Tab::All | Tab::Global) {
                self.shortcuts.tab = Tab::Global;
            }
        } else if key.starts_with(crate::row::PREFIX) && !matches!(self.shortcuts.tab, Tab::All | Tab::Island) {
            self.shortcuts.tab = Tab::Island;
        }
        self.shortcuts.pointed = Some(key.clone());
        let wait = Theme::of(cx).motion.slow * 5;
        self.shortcuts.point_clear = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| {
                if this.shortcuts.pointed.as_ref() == Some(&key) {
                    this.shortcuts.pointed = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn apply_shortcut_value(&mut self, key: SharedString, value: Value, window: &mut Window, cx: &mut Context<Self>) {
        let lang = Theme::of(cx).lang;
        let before = self.shortcut_before(&key, lang);
        let whole = self.before(&key, before.as_ref().map(|(_, value)| value.clone()));
        let is_kept = self.topic_change(&key, &value, window, cx);
        if is_kept && let Some((title, from)) = before && from != value {
            self.remember(key, title, whole, cx);
        }
    }

    fn shortcut_before(&self, key: &str, lang: Lang) -> Option<(SharedString, Value)> {
        if let Some((plugin, id)) = commands::parts(key) {
            let cmd = self.known.facts.commands.iter().find(|one| one.plugin == plugin && one.id == id)?;
            return Some((said(&cmd.title, lang), Value::Text(cmd.key.clone().into())));
        }
        let sections = crate::pages::find(crate::pages::SHORTCUTS)?.sections(&self.known.now(lang));
        let field = sections.into_iter().flat_map(|section| section.fields).find(|field| field.key == key)?;
        Some((field.title, field.control.value()?))
    }

    pub(in crate::fresh) fn shortcuts_page(&self, theme: &Rc<Theme>, cx: &Context<Self>) -> AnyElement {
        if !self.loaded {
            return div()
                .size_full()
                .px(unit(SideShell::INSET))
                .pt(unit(super::body::TOP))
                .child(div().w_full().max_w(unit(FORM_WIDTH)).mx_auto().child(Empty::new("loading", EmptyKind::Loading, "").rows(4).carded()))
                .into_any_element();
        }
        let lang = theme.lang;
        let issues = self.shortcut_issues(lang);
        let bound = self.known.facts.commands.iter().filter(|cmd| !cmd.key.is_empty()).count();
        let total = self.known.facts.commands.len();
        let issue_count = issues.banners.len();

        let mut initials = self.shelf.initials.borrow_mut();
        let mut query = Query::new(&self.shortcuts.query, &mut initials, true);
        let mut sections: Vec<AnyElement> = Vec::new();

        if matches!(self.shortcuts.tab, Tab::All | Tab::Global) && !issues.banners.is_empty() {
            sections.push(self.conflict_banner(&issues.banners, theme, cx));
        }
        if matches!(self.shortcuts.tab, Tab::All | Tab::Global) {
            sections.extend(self.global_sections(&issues, &mut query, theme, cx));
        }
        if matches!(self.shortcuts.tab, Tab::All | Tab::Island) {
            sections.extend(self.island_shortcut_section(&mut query, theme, cx));
        }
        if matches!(self.shortcuts.tab, Tab::All | Tab::Reference) && self.shortcuts.filter != Filter::Issue {
            sections.extend(self.reference_sections(&mut query, theme));
        }
        drop(initials);

        let body = if sections.is_empty() {
            self.shortcuts_no_match(lang, cx)
        } else {
            div().w_full().flex().flex_col().gap(theme.space(Size::Xl)).children(sections).into_any_element()
        };

        let latest = self.topic_feedback(theme, cx);
        let bottom = if latest.is_some() { theme.space(Size::S) } else { unit(SideShell::INSET) };
        let header = self.shortcuts_toolbar(bound, total, issue_count, issues.banners.first().map(|one| one.target.clone()), theme, cx);
        let scroll = div()
            .id("shortcuts-body")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .px(unit(SideShell::INSET))
                    .pt(theme.space(Size::L))
                    .pb(bottom)
                    .child(div().w_full().max_w(unit(FORM_WIDTH)).mx_auto().child(body)),
            );

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(self.shortcuts.measure(cx))
            .child(header)
            .child(scroll)
            .children(latest.map(super::body::docked))
            .into_any_element()
    }

    fn shortcuts_toolbar(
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
        let probe_focus = probing.map(|one| one.focus.clone());
        let probe_trouble = probing.and_then(|one| one.trouble).map(|word| naming(word.text(lang)));

        let this = cx.weak_entity();
        let mut probe_btn = Button::new(
            "probe-key",
            if is_probing { copy::shared(copy::PROBE_LISTENING, lang) } else { copy::shared(copy::PROBE, lang) },
        )
        .icon("scan-search")
        .on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| this.listen_shortcut(ListenMode::Probe, window, cx));
        });
        if is_probing {
            probe_btn = probe_btn.tone(Tone::Accent);
        }
        let probe_wrap = div()
            .id("probe-wrap")
            .flex_none()
            .when_some(probe_focus, |made, focus| made.track_focus(&focus))
            .child(probe_btn);

        let filter_chip = |id: &'static str, kind: Filter, label: SharedString, dot: bool| {
            let active = self.shortcuts.filter == kind;
            let this = cx.weak_entity();
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label.clone())
                .h(theme.control_height(Size::S))
                .px(theme.space(Size::M))
                .rounded(theme.radius(Radius::Small))
                .flex()
                .items_center()
                .gap(theme.space(Size::Xs))
                .cursor_pointer()
                .when(active, |made| made.bg(theme.glass()).shadow(theme.glass_edge()))
                .when(!active, |made| made.text_color(colors.dim).hover(move |style| style.text_color(colors.text)))
                .children(dot.then(|| Badge::new(BadgeKind::Dot).paint(Tone::Danger)))
                .child(Text::plain("label", label).size(Size::S))
                .on_click(move |_, _, cx| {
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
            .pt(unit(super::body::TOP))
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

    fn probe_banner(&self, result: &ProbeResult, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let close_this = cx.weak_entity();
        let close = Button::icon_only("close-probe", "x", Word::Close.shared(lang))
            .size(Size::S)
            .style(ButtonStyle::Ghost)
            .on_press(move |_, cx| {
                let _ = close_this.update(cx, |this, cx| {
                    this.shortcuts.probe = None;
                    cx.notify();
                });
            });
        let (tone, body): (Tone, AnyElement) = if result.matches.is_empty() {
            (
                Tone::Good,
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(theme.space(Size::S))
                    .child(Badge::new(BadgeKind::Key(drawn(&result.keys))).paint(Tone::Good))
                    .child(Text::plain("free", copy::shared(copy::PROBE_FREE, lang)).size(Size::S).paint(Tone::Good))
                    .into_any_element(),
            )
        } else {
            let is_conflict = result.matches.len() > 1;
            let tone = if is_conflict { Tone::Danger } else { Tone::Accent };
            let prefix = if is_conflict { copy::PROBE_CONFLICT } else { copy::PROBE_USED };
            let names: SharedString = result.matches.iter()
                .map(|one| format!("{} · {}", one.group, one.title))
                .collect::<Vec<_>>()
                .join(" / ")
                .into();
            let jumps = result.matches.iter().enumerate().map(|(at, one)| {
                let this = cx.weak_entity();
                let key = one.key.clone();
                Button::new(("locate", at), copy::shared(copy::PROBE_LOCATE, lang))
                    .size(Size::S)
                    .on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.point_shortcut(key.clone(), window, cx));
                    })
            });
            (
                tone,
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(theme.space(Size::S))
                    .child(
                        div()
                            .flex_1()
                            .min_w(unit(160.0))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(theme.space(Size::S))
                            .child(Badge::new(BadgeKind::Key(drawn(&result.keys))).paint(tone))
                            .child(Text::plain("prefix", copy::shared(prefix, lang)).size(Size::S).paint(Tone::Dim))
                            .child(Text::plain("owners", names).size(Size::S).bold(true)),
                    )
                    .child(div().flex_none().flex().items_center().gap(theme.space(Size::Xs)).children(jumps))
                    .into_any_element(),
            )
        };
        div()
            .id("probe-banner")
            .role(Role::Status)
            .w_full()
            .px(theme.space(Size::M))
            .py(theme.space(Size::S))
            .rounded(theme.radius(Radius::Medium))
            .border_1()
            .border_color(theme.tone(tone))
            .bg(theme.wash(tone))
            .flex()
            .items_center()
            .gap(theme.space(Size::S))
            .child(body)
            .child(close)
            .into_any_element()
    }

    fn shortcuts_no_match(&self, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let clear = Button::new("reset-shortcuts-filter", Word::PluginReset.shared(lang)).on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.shortcuts.clear_filters(window, cx);
                this.shortcuts.search.update(cx, |search, cx| search.focus(window, cx));
                cx.notify();
            });
        });
        div()
            .pt(unit(32.0))
            .child(
                Empty::new("shortcuts-empty", EmptyKind::NoMatch, Word::SearchNothing.shared(lang))
                    .hint(copy::shared(copy::NO_MATCH_HINT, lang))
                    .action(clear),
            )
            .into_any_element()
    }
}
