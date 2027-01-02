use std::rc::Rc;

use app_kit::{
    Size, Theme, Tone, button::{Button, ButtonStyle}, context_menu::MenuButton, crumbs::Crumbs, form::Form,
    side_shell::SideShell, stack::{Fill, Stack}, stage, strip::Strip, text::Text, unit,
};
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, MouseButton, NavigationDirection,
    ParentElement, Render, Role, Stateful, StatefulInteractiveElement, Styled, Window, div,
};

use super::{FreshSettings, body, keys, pages, panels::Panels, undo};
use crate::{CloseWindow, MinimizeWindow, Word, ZoomWindow};

#[cfg(target_os = "macos")]
const AT_REST: std::time::Duration = std::time::Duration::from_secs(2);

impl FreshSettings {
    fn page(&mut self, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let cards = &self.known.facts.cards;
        match self.at.as_ref() {
            page if pages::is_tab(page) => return self.home(theme, window, cx),
            pages::PLUGIN_LIST => return self.plugin_list(lang, window, cx),
            crate::pages::MARKET if self.loaded && self.known.facts.shop.is_some() => return self.market_page(theme, window, cx),
            _ => {}
        }
        let Some(plugin) = pages::plugin_of(&self.at) else {
            return self.body(theme, cx);
        };
        let card = cards.iter().find(|card| card.plugin == plugin);
        let settings = if self.bare && self.loaded {
            self.beside.is_bare().then(|| Text::plain("none", Word::NoPluginSettings.shared(lang)).paint(Tone::Dim).into_any_element())
        } else {
            Some(Form::in_scroll(&self.form, &self.scroll).into_any_element())
        };
        let latest = self.topic_feedback(theme, cx);
        let bottom = if latest.is_some() { theme.space(Size::S) } else { unit(SideShell::INSET) };
        let page = div()
            .id("page")
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div().px(unit(SideShell::INSET)).pt(unit(body::TOP)).pb(bottom).child(div()
                    .w_full()
                    .max_w(unit(body::FORM_WIDTH))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap(unit(14.0))
                    .children(card.map(|card| Stack::new("head").fill(Fill::Card).padded(Size::L).child(self.plugin_head(card, lang, cx))))
                    .children(card.and_then(|card| self.plugin_news(card, theme, cx)))
                    .children(card.and_then(|card| Self::plugin_off(card, theme)).filter(|_| !self.bare))
                    .children(card.and_then(|card| self.head_link(&card.plugin, card.part_of.as_deref(), theme, cx)))
                    .children(card.map(|card| self.company_of(&card.plugin, theme, cx)).unwrap_or_default())
                    .children(settings)
                    .children(card.and_then(|card| self.family(&card.plugin, theme, cx)))
                    .children(self.plugin_beside())
                    .children(card.map(|card| self.plugin_about(card, theme, cx)))),
            );
        let page = div().size_full().flex().flex_col().child(page).children(latest.map(body::docked));
        let beside_list = self.parent() == Some(pages::PLUGIN_LIST);
        let shown = match beside_list.then(|| self.plugin_side(window, cx)).flatten() {
            Some(side) => div().size_full().flex().child(side).child(div().flex_1().min_w_0().h_full().child(page)).into_any_element(),
            None => page.into_any_element(),
        };
        if beside_list {
            let measure = div()
                .absolute()
                .inset_0()
                .px(unit(SideShell::INSET))
                .child(div().relative().size_full().max_w(unit(body::FORM_WIDTH)).mx_auto().child(self.list_width.measure(cx)));
            div().relative().size_full().child(measure).child(shown).into_any_element()
        } else {
            shown
        }
    }

    fn sheet(&mut self, problem: Option<Stateful<Div>>, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let is_tab = pages::is_tab(&self.at);
        let theme_feedback = if is_tab && self.loaded { self.theme_feedback(theme, cx) } else { None };
        let mut content = self.page(theme, window, cx);
        if !is_tab {
            content = self.filled.dress(window, cx)(div()).size_full().child(content).into_any_element();
        }
        let page = self.arrive.dress(window, cx)(div()).flex_1().min_h_0().w_full().child(content);
        let review = self.review_entry(theme, cx);
        let locate = self.locate_focus_watch(cx);
        div().size_full().flex().flex_col().children(review).children(problem).children(theme_feedback).child(page).child(self.quit_dialog(theme.lang, cx)).children(locate)
    }
}

#[cfg(target_os = "macos")]
impl FreshSettings {
    fn give_back_canvases_at_rest(&mut self, window: &Window, cx: &Context<Self>) {
        let window = window.window_handle();
        self.resting = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(AT_REST).await;
            drop(window.update(cx, |_, window, _| app_shell_native::give_back_canvases(window)));
        }));
    }
}

impl Render for FreshSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(target_os = "macos")]
        self.give_back_canvases_at_rest(window, cx);
        let theme = Theme::of(cx);
        self.prepare_restoration(theme.lang, window, cx);
        if self.panels.speak(window, cx) {
            window.set_window_title(Word::Settings.text(theme.lang));
            self.shelf.speak(theme.lang, window, cx);
            if let Some(places) = &self.places {
                places.speak(theme.lang, window, cx);
            }
            self.shortcuts.speak(theme.lang, window, cx);
            self.market.speak(theme.lang, window, cx);
            self.translate_home(window, cx);
            self.fill(window, cx);
            self.fill_trail(cx);
        }
        let capsules = [false, true].map(|on_right| self.panels.capsule(on_right, cx));
        self.panels.undo_keys = self.undo_keys(undo::UndoOf::Restore, cx);
        let sidebar = self.panels.sidebar(&self.known.facts, window, cx);
        let rail = self.panels.rail(&self.known.facts, &self.sides, cx);
        let this = cx.entity().downgrade();
        let mut trail = pages::trail(&self.at, &self.known.facts.cards, theme.lang, &self.panels.layout);
        if let Some(origin) = self.origin.filter(|origin| !pages::is_tab(origin)) && let Some(parent) = trail.get_mut(1) && parent.0 != origin {
            *parent = (origin.into(), pages::title(origin, &self.known.facts.cards, theme.lang, &self.panels.layout));
        }
        let trail = trail.into_iter().fold(Crumbs::new("trail", Word::Whereabouts.shared(theme.lang)), |made, (id, label)| made.crumb(id, label));
        let trail = trail.on_pick(move |id, window, cx| {
            let id = if id == pages::HOME { pages::ENTRY.into() } else { id };
            let _ = this.update(cx, |this, cx| this.enter(id, window, cx));
        });
        let (close, lang) = (cx.entity().downgrade(), theme.lang);
        let problem = self.problem.as_ref().map(|problem| {
            let words = Stack::new("words").gap(Size::Xs)
                .child(Text::plain("problem", problem.what.clone()).paint(if problem.is_note { Tone::Plain } else { Tone::Danger }).bold(true))
                .child(Text::plain("why", problem.why.clone()).size(Size::S).paint(Tone::Dim).lines(3).selectable(true));
            let said = format!("{}. {}", problem.what, problem.why);
            let dismiss = Button::icon_only("dismiss", "x", Word::BarClose.shared(lang)).size(Size::S).style(ButtonStyle::Ghost).on_press(move |_, cx| {
                let _ = close.update(cx, |this, cx| {
                    this.problem = None;
                    cx.notify();
                });
            });
            div().id("problem").role(if problem.is_note { Role::Status } else { Role::Alert }).aria_label(said).flex_none().w_full().px(unit(SideShell::INSET)).pt(theme.space(Size::L))
                .flex().items_center().gap(theme.space(Size::S)).child(div().flex_1().min_w_0().child(words)).child(dismiss)
        }).or_else(|| self.plugin_feedback(lang, cx).map(|message| {
            let words = message.size(Size::S).paint(Tone::Danger).lines(3);
            div().id("plugin-feedback").flex_none().px(unit(SideShell::INSET)).pt(theme.space(Size::L)).child(words)
        }));
        let (read, picked, lang) = (cx.entity().downgrade(), cx.entity().downgrade(), theme.lang);
        let next = picked.clone();
        let menu = move |window: &mut Window, cx: &mut App| {
            let made = read.update(cx, |this, cx| this.size_menu(lang, window, cx));
            made.unwrap_or_default()
        };
        let sizes = MenuButton::new("size", menu)
            .in_the_strip()
            .icon("two-corners")
            .name(Word::SizeName.shared(lang))
            .tip(self.size_tip(lang, window))
            .on_press(move |window, cx| {
                let _ = next.update(cx, |this, cx| this.next_size(window, cx));
            })
            .on_pick(move |id, window, cx| {
                let _ = picked.update(cx, |this, cx| this.size_picked(&id, window, cx));
            });
        let ground = self.ground_button(lang, cx);
        let inside = cx.entity().downgrade();
        let shell = SideShell::new(&self.sides, self.ground)
            .appearance(self.panels.layout.style)
            .keys(keys::drawn(keys::SIDE))
            .strip(Strip::new().window_buttons().right(sizes).right(ground))
            .tabs(Panels::wide(), capsules)
            .trail(div().flex().items_center().min_w_0().children(self.steps(theme.lang, cx)).child(trail))
            .when_shut([false, true].map(|on_right| self.search_button(on_right, lang, cx)))
            .sidebar(Word::Pages.shared(theme.lang), sidebar)
            .rail(rail)
            .sheet(move |sheet, window, cx| inside.update(cx, |this, cx| this.sheet(problem, sheet, window, cx)).unwrap_or_else(|_| div()));
        div()
            .id("fresh-settings")
            .key_context(keys::CONTEXT)
            .size_full()
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), cx.listener(|this, _, window, cx| this.step(true, window, cx)))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), cx.listener(|this, _, window, cx| this.step(false, window, cx)))
            .on_key_down(cx.listener(Self::back_key))
            .capture_action(cx.listener(Self::undo_action))
            .on_action(cx.listener(Self::undo_action))
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .on_action(|_: &MinimizeWindow, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
            .child(stage(theme, shell))
    }
}
