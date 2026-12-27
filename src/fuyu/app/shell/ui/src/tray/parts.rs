use app_kit::{
    Lang, Radius, Size, Theme, Tip, Tone,
    badge::Keys,
    context_menu::{ContextMenu, MenuGroup, MenuItem, MenuSpec},
    icon::IconSource,
    unit,
};
use app_shell_core::tray::{Deed, IslandNow, TrayStyle, feature_deed};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Toggled, div,
    prelude::FluentBuilder, svg,
};

use super::{
    Card, Feature, Switch, TrayCard,
    draw::icon,
    words::{Word, open_page, turned_off, update_to, version_and},
};
use crate::Standing;

const MARK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="3 6 58 40.5"><path fill="black" fill-rule="evenodd" d="M5 30.5C5 16 17 7 32 7S59 16 59 30.5c0 3-2.4 5.5-5.4 5.5H51.88A6.6 6.6 0 0 1 41.35 43.68A6.6 6.6 0 0 1 32 43.63A6.6 6.6 0 0 1 22.65 43.68A6.6 6.6 0 0 1 12.12 36H10.4C7.4 36 5 33.5 5 30.5ZM24 19.6a3.6 5 0 1 0 0 10a3.6 5 0 1 0 0-10ZM40 19.6a3.6 5 0 1 0 0 10a3.6 5 0 1 0 0-10Z"/></svg>"#;
const MARK_WIDE: f32 = 23.0;
const MARK_HIGH: f32 = 16.0;
const TILE: f32 = 76.0;
const SMALL_TILE: f32 = 58.0;
const ROW: f32 = 32.0;
const BUTTON: f32 = 28.0;
pub(super) const TALLEST_CARD: f32 = 232.0;
const TRACK_WIDE: f32 = 26.0;
const TRACK_HIGH: f32 = 14.0;
const KNOB: f32 = 10.0;
const EDGE: f32 = 2.0;

fn toggled(on: bool) -> Toggled {
    if on { Toggled::True } else { Toggled::False }
}

fn faint(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_size(theme.text_size(Size::Xs))
        .line_height(theme.line_height(Size::Xs))
        .text_color(theme.colors.dim)
        .child(text.into())
}

fn label(text: impl Into<SharedString>) -> Div {
    div().min_w_0().truncate().child(text.into())
}

fn track(on: bool, theme: &Theme) -> Div {
    let colors = theme.colors;
    let at = if on { TRACK_WIDE - KNOB - EDGE } else { EDGE };
    div()
        .flex_none()
        .relative()
        .w(unit(TRACK_WIDE))
        .h(unit(TRACK_HIGH))
        .rounded_full()
        .bg(if on { colors.accent } else { colors.track })
        .child(
            div()
                .absolute()
                .top(unit(EDGE))
                .left(unit(at))
                .size(unit(KNOB))
                .rounded_full()
                .bg(if on { colors.on_accent } else { colors.knob }),
        )
}

fn section(id: impl Into<SharedString>, name: SharedString, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id.into())
        .role(Role::Group)
        .aria_label(name)
        .flex()
        .flex_col()
        .min_w_0()
        .p(theme.space(Size::M))
        .gap(theme.space(Size::Xs))
        .rounded(theme.radius(Radius::Medium))
        .bg(theme.colors.card)
}

fn own_switch(id: &'static str, name: Word, picture: &'static str, on: bool, lang: Lang) -> Switch {
    Switch {
        plugin: SharedString::default(),
        id: id.into(),
        name: name.shared(lang),
        icon: picture.into(),
        on,
    }
}

impl TrayCard {
    fn quiet(&self, lang: Lang) -> Option<(Switch, Deed)> {
        let on = self.state.quiet?;
        let switch = own_switch("quiet", Word::Quiet, "gamepad-2", on, lang);
        Some((switch, Deed::Quiet(!on)))
    }

    fn autostart(&self, lang: Lang) -> Option<(Switch, Deed)> {
        let on = self.state.starts_with_system?;
        let name = Word::starts_with_system();
        let switch = own_switch("starts-with-system", name, "zap", on, lang);
        Some((switch, Deed::StartWithSystem(!on)))
    }

    fn plugin_switches(&self) -> Vec<(Switch, Deed)> {
        let turned = |switch: &Switch| Deed::Switch {
            plugin: switch.plugin.to_string(),
            id: switch.id.to_string(),
            on: !switch.on,
        };
        let switches = self.state.switches.iter();
        switches.map(|one| (one.clone(), turned(one))).collect()
    }

    fn picture_button(
        &mut self,
        id: SharedString,
        name: SharedString,
        source: impl Into<IconSource>,
        deed: Deed,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let press = move |card: &mut Self, cx: &mut Context<Self>| card.act(deed.clone(), cx);
        let made = self.tap(id, name.clone(), Role::Button, theme, press, cx);
        made.tip(name, &Theme::of(cx))
            .flex_none()
            .size(unit(BUTTON))
            .justify_center()
            .child(icon(source, Tone::Dim))
    }

    pub(super) fn head(&mut self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let version: SharedString = format!("v{}", self.state.version).into();
        let shown = faint(version.clone(), theme);
        let version = match self.state.update.clone() {
            Some(update) => {
                let says = update_to(&update, theme.lang);
                let name = version_and(&version, &says, theme.lang);
                let press = move |card: &mut Self, cx: &mut Context<Self>| card.act(Deed::Update(update.to_string()), cx);
                let made = self.tap("update", name, Role::Button, theme, press, cx);
                made.tip(says, &Theme::of(cx))
                    .px(theme.space(Size::S))
                    .gap(theme.space(Size::S))
                    .child(shown)
                    .child(
                        div()
                            .flex_none()
                            .px(theme.space(Size::S))
                            .rounded_full()
                            .bg(theme.colors.accent)
                            .text_color(theme.colors.on_accent)
                            .text_size(theme.text_size(Size::Xs))
                            .line_height(theme.line_height(Size::Xs))
                            .child(Word::CanUpdate.text(theme.lang)),
                    )
                    .into_any_element()
            }
            None => shown.px(theme.space(Size::S)).into_any_element(),
        };
        let lang = theme.lang;
        let plugins = self.picture_button(
            "plugin-settings".into(),
            Word::PluginSettings.shared(lang),
            "sliders-horizontal",
            Deed::PluginSettings,
            theme,
            cx,
        );
        let settings = self.picture_button(
            "settings".into(),
            Word::Settings.shared(lang),
            "settings",
            Deed::Settings,
            theme,
            cx,
        );
        div()
            .flex()
            .items_center()
            .gap(theme.space(Size::Xs))
            .child(
                svg()
                    .data(MARK)
                    .flex_none()
                    .w(unit(MARK_WIDE))
                    .h(unit(MARK_HIGH))
                    .text_color(theme.colors.text),
            )
            .child(
                label(Word::Fuyu.text(lang))
                    .flex_none()
                    .pl(theme.space(Size::Xs))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(version)
            .child(div().flex_1())
            .child(plugins)
            .child(settings)
            .into_any_element()
    }

    fn island(&mut self, style: TrayStyle, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let now = self.state.island;
        let (short, hint) = Word::island(now);
        let front = now == IslandNow::Shown;
        let picture = match now {
            IslandNow::Shown => "eye",
            IslandNow::Behind => "layers",
            IslandNow::Hidden | IslandNow::Off => "eye-off",
        };
        let name = Word::Island.shared(theme.lang);
        let made = self.tap(
            "island",
            name.clone(),
            Role::Switch,
            theme,
            Self::press_island,
            cx,
        );
        let made = made
            .aria_toggled(toggled(front))
            .aria_description(hint.shared(theme.lang));
        let tone = if front { Tone::Accent } else { Tone::Dim };
        let made = made.tip(hint.shared(theme.lang), &Theme::of(cx));
        let state = (style == TrayStyle::Entry).then(|| short.shared(theme.lang));
        tile(made, style, icon(picture, tone), name, state, theme)
            .when(front, |made| made.border_color(theme.colors.line_strong))
    }

    fn feature(
        &mut self,
        style: TrayStyle,
        feature: Feature,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Feature { plugin, id, on, .. } = feature.clone();
        let key: SharedString = format!("feature\n{plugin}\n{id}").into();
        let deed = feature_deed(&plugin, &id, on, None);
        let press = move |card: &mut Self, cx: &mut Context<Self>| card.act(deed.clone(), cx);
        let made = self.tap(
            key.clone(),
            feature.name.clone(),
            Role::Button,
            theme,
            press,
            cx,
        );
        let lang = theme.lang;
        let chooses = on && !feature.choices.is_empty();
        let hint = if !on {
            Some(turned_off(&feature.settings, lang))
        } else {
            chooses.then(|| Word::MoreHint.shared(lang))
        };
        let made = match hint {
            Some(hint) => made.aria_description(hint.clone()).tip(hint, &Theme::of(cx)),
            None => made,
        };
        let shortcut = Keys::system_wide(&feature.shortcut).shown();
        let state = match (on, style) {
            (false, TrayStyle::Entry) => Some(Word::Off.shared(lang)),
            (true, TrayStyle::Entry) if !shortcut.is_empty() => Some(shortcut.clone()),
            _ => None,
        };
        let picture = icon(feature.icon, if on { Tone::Plain } else { Tone::Dim });
        let made = tile(made, style, picture, feature.name.clone(), state, theme)
            .when(!shortcut.is_empty(), |made| {
                made.aria_keyshortcuts(shortcut)
            })
            .when(!on, |made| made.text_color(theme.colors.faint));
        let place = div().flex_1().min_w_0();
        if !chooses {
            return place.child(made).into_any_element();
        }
        let items: Vec<MenuItem> = feature
            .choices
            .iter()
            .map(|choice| MenuItem::new(choice.id.clone(), choice.name.clone()))
            .collect();
        let spec = MenuSpec::new(feature.name, vec![MenuGroup::new(items)]);
        let card = cx.weak_entity();
        let menu = ContextMenu::new(
            SharedString::from(format!("{key}\nmenu")),
            move |_, _| spec.clone(),
            made,
        );
        place
            .child(menu.on_pick(move |choice, _, cx| {
                let deed = feature_deed(&plugin, &id, true, Some(&choice));
                drop(card.update(cx, |card, cx| card.act(deed, cx)));
            }))
            .into_any_element()
    }

    pub(super) fn main(
        &mut self,
        style: TrayStyle,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let features = self.state.shown_features(style).to_vec();
        let island = self.island(style, theme, cx);
        let mut row = div()
            .flex()
            .gap(theme.space(Size::S))
            .child(div().flex_1().min_w_0().child(island));
        for feature in features {
            row = row.child(self.feature(style, feature, theme, cx));
        }
        row.into_any_element()
    }

    pub(super) fn pages(&mut self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let name = Word::Open.shared(theme.lang);
        let mut row = div()
            .id("pages")
            .role(Role::Group)
            .aria_label(name.clone())
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme.space(Size::Xs))
            .child(faint(name, theme).flex_none().pr(theme.space(Size::Xs)));
        for page in self.state.pages.clone() {
            let deed = Deed::Page {
                key: page.key.to_string(),
            };
            let id = format!("page\n{}", page.key).into();
            let says = open_page(&page.name, theme.lang);
            row = row.child(self.picture_button(id, says, page.icon, deed, theme, cx));
        }
        row.into_any_element()
    }

    fn switch(
        &mut self,
        (switch, deed): (Switch, Deed),
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = format!("switch\n{}\n{}", switch.plugin, switch.id);
        let press = move |card: &mut Self, cx: &mut Context<Self>| card.act(deed.clone(), cx);
        self.tap(id, switch.name.clone(), Role::Switch, theme, press, cx)
            .aria_toggled(toggled(switch.on))
            .h(unit(ROW))
            .px(theme.space(Size::M))
            .gap(theme.space(Size::M))
            .child(icon(switch.icon, Tone::Dim))
            .child(label(switch.name).flex_1())
            .child(track(switch.on, theme))
    }

    pub(super) fn switches(&mut self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let mut switches: Vec<_> = self.quiet(theme.lang).into_iter().collect();
        switches.extend(self.plugin_switches());
        switches.extend(self.autostart(theme.lang));
        let mut made = div().flex().flex_col().gap(theme.space(Size::Xs));
        for switch in switches {
            made = made.child(self.switch(switch, theme, cx).bg(theme.colors.card));
        }
        made.into_any_element()
    }

    pub(super) fn cards(
        &mut self,
        cards: Vec<(Card, Option<AnyElement>)>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut made = div()
            .id("cards")
            .role(Role::Group)
            .aria_label(Word::Cards.shared(theme.lang))
            .flex()
            .flex_col()
            .gap(theme.space(Size::S));
        for (card, body) in cards {
            made = made.child(self.card(card, body, theme, cx));
        }
        made.into_any_element()
    }

    fn card(
        &mut self,
        card: Card,
        body: Option<AnyElement>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lang = theme.lang;
        let from = (card.from != card.title).then(|| faint(card.from.clone(), theme));
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(theme.space(Size::M))
            .child(label(card.title.clone()).font_weight(FontWeight::MEDIUM))
            .children(from);
        let inside = match (card.standing, body) {
            (Standing::Ready, Some(body)) => div()
                .id(SharedString::from(format!("body\n{}", card.plugin)))
                .max_h(unit(TALLEST_CARD))
                .overflow_y_scroll()
                .child(body)
                .into_any_element(),
            (Standing::Stuck, _) => {
                let deed = Deed::Retry {
                    plugin: card.plugin.to_string(),
                };
                let press = move |tray: &mut Self, cx: &mut Context<Self>| {
                    tray.act(deed.clone(), cx);
                };
                let says = crate::Word::Retry.shared(lang);
                let id = format!("retry\n{}", card.plugin);
                let retry = self
                    .tap(id, says.clone(), Role::Button, theme, press, cx)
                    .flex_none()
                    .px(theme.space(Size::M))
                    .bg(theme.colors.press)
                    .child(label(says));
                div()
                    .flex()
                    .items_center()
                    .gap(theme.space(Size::M))
                    .child(faint(crate::Word::Stuck.text(lang), theme).flex_1())
                    .child(retry)
                    .into_any_element()
            }
            _ => faint(crate::Word::Starting.text(lang), theme).into_any_element(),
        };
        section(format!("card\n{}", card.plugin), card.title, theme)
            .child(head)
            .child(inside)
            .into_any_element()
    }

    pub(super) fn calm(theme: &Theme) -> AnyElement {
        let (title, hint) = (Word::Calm.shared(theme.lang), Word::CalmHint);
        section("calm", title.clone(), theme)
            .flex_row()
            .items_center()
            .gap(theme.space(Size::L))
            .child(icon("coffee", Tone::Dim))
            .child(
                div()
                    .min_w_0()
                    .child(label(title))
                    .child(faint(hint.text(theme.lang), theme).whitespace_normal()),
            )
            .into_any_element()
    }

    fn row(
        &mut self,
        id: impl Into<SharedString>,
        name: SharedString,
        source: impl Into<IconSource>,
        deed: Deed,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let tone = if deed == Deed::Quit {
            Tone::Danger
        } else {
            Tone::Dim
        };
        let danger = deed == Deed::Quit;
        let press = move |card: &mut Self, cx: &mut Context<Self>| card.act(deed.clone(), cx);
        self.tap(id, name.clone(), Role::Button, theme, press, cx)
            .h(unit(ROW))
            .px(theme.space(Size::M))
            .gap(theme.space(Size::M))
            .when(danger, |made| made.text_color(theme.colors.danger))
            .child(icon(source, tone))
            .child(label(name))
    }

    pub(super) fn commands(
        &mut self,
        style: TrayStyle,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = Word::Commands.shared(theme.lang);
        let mut made = div()
            .id("commands")
            .role(Role::Group)
            .aria_label(name.clone())
            .flex()
            .flex_col();
        if style != TrayStyle::Compact {
            made = made.child(faint(name, theme).px(theme.space(Size::M)));
        }
        for command in self.state.commands.clone() {
            let id = format!("command\n{}\n{}", command.plugin, command.id);
            let deed = Deed::Command {
                plugin: command.plugin,
                id: command.id,
            };
            made = made.child(self.row(id, command.name.into(), "play", deed, theme, cx));
        }
        made.into_any_element()
    }

    pub(super) fn rows(&mut self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let mut made = div().flex().flex_col();
        for switch in self.plugin_switches() {
            made = made.child(self.switch(switch, theme, cx));
        }
        for (id, name, picture, deed) in [
            (
                "row-settings",
                Word::Settings.leads(lang),
                "settings",
                Deed::Settings,
            ),
            (
                "row-plugin-settings",
                Word::PluginSettings.leads(lang),
                "sliders-horizontal",
                Deed::PluginSettings,
            ),
            ("quit", Word::Quit.shared(lang), "power", Deed::Quit),
        ] {
            made = made.child(self.row(id, name, picture, deed, theme, cx));
        }
        made.into_any_element()
    }

    pub(super) fn foot(
        &mut self,
        style: TrayStyle,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lang = theme.lang;
        let quiet = self.quiet(lang).filter(|_| style == TrayStyle::Status);
        let lead = quiet.map(|quiet| self.switch(quiet, theme, cx));
        let restart = Word::Restart.shared(lang);
        let restart = self.row("restart", restart, "rotate-ccw", Deed::Restart, theme, cx);
        let quit = self.row(
            "quit",
            Word::Quit.shared(lang),
            "power",
            Deed::Quit,
            theme,
            cx,
        );
        div()
            .flex()
            .items_center()
            .border_t_1()
            .border_color(theme.colors.line)
            .pt(theme.space(Size::M))
            .children(lead)
            .child(div().flex_1())
            .child(restart)
            .child(quit)
            .into_any_element()
    }
}

fn tile(
    made: Stateful<Div>,
    style: TrayStyle,
    picture: impl IntoElement,
    name: SharedString,
    state: Option<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let made = made
        .w_full()
        .justify_center()
        .px(unit(EDGE))
        .bg(theme.colors.card)
        .child(picture);
    let high = match style {
        TrayStyle::Entry => TILE,
        TrayStyle::Status => ROW,
        TrayStyle::Compact => SMALL_TILE,
    };
    let made = made.h(unit(high * theme.font_scale.max(1.0)));
    if style == TrayStyle::Status {
        return made.gap(theme.space(Size::S)).child(label(name));
    }
    let name = label(name)
        .max_w_full()
        .text_size(theme.text_size(Size::S))
        .line_height(theme.line_height(Size::S));
    made.flex_col()
        .gap(theme.space(Size::Xs))
        .child(name)
        .children(state.map(|state| faint(state, theme).max_w_full()))
}
