use app_kit::{
    Size, Theme, Tone,
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    icon::Icon,
    unit,
};
use gpui::{
    AnimationExt, AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Role, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
    px, size,
};

use crate::{
    banner::Card,
    host::{Deed, Host, PageEntry, Standing},
    island::Island,
    letters::lettered,
    words::Word,
};

pub const PADDING: f32 = 16.0;
const HEADER: f32 = 34.0;
const HEADER_GAP: f32 = 8.0;

pub struct Panel<'a> {
    pub width: f32,
    pub height: f32,
    pub pages: Vec<&'a PageEntry>,
    pub active: Option<&'a PageEntry>,
    pub card: Option<Card<'a>>,
    pub shows_fold: bool,
    pub shows_arrows: bool,
}

fn tab(
    page: &PageEntry,
    active: bool,
    theme: &Theme,
    cx: &mut Context<Island>,
) -> impl IntoElement {
    let key = page.key.clone();
    let hover = theme.colors.hover;
    div()
        .id(page.key.clone())
        .role(Role::Tab)
        .aria_label(page.title.clone())
        .aria_selected(active)
        .h(unit(26.0))
        .min_w(unit(34.0))
        .px(unit(8.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(unit(6.0))
        .rounded_full()
        .cursor_pointer()
        .child(Icon::new(page.icon.clone()).size(Size::M).paint(if active {
            Tone::Accent
        } else {
            Tone::Dim
        }))
        .when(active, |made| {
            made.bg(theme.colors.card).child(
                div()
                    .max_w(unit(160.0))
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(page.title.clone()),
            )
        })
        .when(!active, |made| made.hover(move |style| style.bg(hover)))
        .on_click(cx.listener(move |island, _, window, cx| {
            cx.stop_propagation();
            island.go(&key, window, cx);
        }))
}

impl Panel<'_> {
    pub fn draw(
        self,
        host: &dyn Host,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> AnyElement {
        let header = self.header(theme, cx);
        let card = self
            .card
            .as_ref()
            .map(|card| card.draw(host, theme, window, cx));
        let body = self.body(host, theme, window, cx);
        lettered(theme)
            .w(px(self.width))
            .h(px(self.height))
            .px(px(PADDING))
            .pt(px(HEADER_GAP))
            .pb(px(PADDING))
            .flex()
            .flex_col()
            .gap(px(HEADER_GAP))
            .child(header)
            .children(card)
            .child(body)
            .into_any_element()
    }

    fn header(&self, theme: &Theme, cx: &mut Context<Island>) -> AnyElement {
        let current = self.active.map(|page| page.key.clone());
        let tabs: Vec<_> = self
            .pages
            .iter()
            .map(|page| {
                tab(page, Some(&page.key) == current.as_ref(), theme, cx).into_any_element()
            })
            .collect();
        let island = cx.entity().downgrade();
        let turn = |id: &'static str, icon: &'static str, word: Word, forward: bool| {
            let island = island.clone();
            Button::icon_only(id, icon, word.text(theme.lang))
                .size(Size::S)
                .on_press(move |window, cx| {
                    drop(island.update(cx, |island, cx| island.step(forward, window, cx)));
                })
        };
        let arrows = (self.shows_arrows && self.pages.len() > 1).then(|| {
            div()
                .flex()
                .flex_none()
                .child(turn("previous", "chevron-left", Word::PreviousPage, false))
                .child(turn("next", "chevron-right", Word::NextPage, true))
        });
        let fold = self.shows_fold.then(|| {
            let island = island.clone();
            Button::icon_only("fold", "chevron-up", Word::Fold.text(theme.lang))
                .size(Size::S)
                .on_press(move |window, cx| {
                    drop(island.update(cx, |island, cx| island.fold(window, cx)));
                })
        });
        div()
            .w_full()
            .h(unit(HEADER))
            .flex()
            .flex_none()
            .items_center()
            .gap(unit(2.0))
            .child(
                div()
                    .id("tabs")
                    .role(Role::TabList)
                    .aria_label(Word::Pages.shared(theme.lang))
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .gap(unit(2.0))
                    .children(tabs),
            )
            .child(
                div()
                    .id("blank")
                    .h_full()
                    .flex_1()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|island, _, _, cx| island.header_down(cx)),
                    )
                    .on_click(
                        cx.listener(|island, _, window, cx| island.header_clicked(window, cx)),
                    ),
            )
            .children(arrows)
            .children(fold)
            .into_any_element()
    }

    fn body(
        &self,
        host: &dyn Host,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> AnyElement {
        let Some(page) = self.active else {
            let empty = Empty::new(
                "no-pages",
                EmptyKind::Nothing,
                Word::NoPages.text(theme.lang),
            )
            .hint(Word::NoPagesHint.text(theme.lang));
            return centered(empty).into_any_element();
        };
        let inside = match page.standing {
            Standing::Ready => {
                let room = size(
                    px(self.width - 2.0 * PADDING),
                    px(self.height - 2.0 * HEADER_GAP - HEADER - PADDING),
                );
                host.page(page, room, window, cx)
            }
            Standing::Starting => centered(Empty::new(
                "starting",
                EmptyKind::Loading,
                Word::Starting.text(theme.lang),
            ))
            .into_any_element(),
            Standing::Stuck => {
                let (island, plugin) = (cx.entity().downgrade(), page.plugin.clone());
                let retry = Button::new("retry", Word::Retry.text(theme.lang))
                    .style(ButtonStyle::Primary)
                    .on_press(move |_, cx| {
                        let deed = Deed::Retry {
                            plugin: plugin.clone(),
                        };
                        drop(island.update(cx, |island, cx| island.tell(deed, cx)));
                    });
                centered(
                    Empty::new("stuck", EmptyKind::Failed, Word::Stuck.text(theme.lang))
                        .hint(Word::StuckHint.text(theme.lang))
                        .action(retry),
                )
                .into_any_element()
            }
        };
        div()
            .id(gpui::SharedString::from(format!("page-{}", page.key)))
            .role(Role::TabPanel)
            .aria_label(page.title.clone())
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(inside)
            .with_animation(
                gpui::SharedString::from(format!("turn-{}", page.key)),
                theme.motion.enter(),
                |page, share| page.opacity(share),
            )
            .into_any_element()
    }
}

fn centered(inside: impl IntoElement) -> gpui::Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(inside)
}
