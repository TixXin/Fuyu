use std::sync::Arc;

use app_kit::{Radius, Size, Theme, Tone, button::{Button, ButtonStyle}, icon::Icon, stack::{Fill, Stack}, text::Text, unit};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, div};

use super::{RELEASES_URL, section_block};
use crate::{Stage, Target, fresh::{FreshSettings, update_words::UpdateWord}, pages::TROUBLE};

const COMMUNITY_URL: &str = "https://fuyu.tix.xin/community/";
const CONTRIBUTORS_URL: &str = "https://github.com/TixXin/fuyu/graphs/contributors";
const LICENSE_URL: &str = "https://github.com/TixXin/fuyu/blob/main/LICENSE";
const THIRD_PARTY_URL: &str = "https://github.com/TixXin/fuyu/blob/main/docs/THIRD_PARTY_NOTICES.md";
const PRIVACY_URL: &str = "https://github.com/TixXin/fuyu/blob/main/docs/privacy.md";

type AboutLink = (&'static str, &'static str, UpdateWord, UpdateWord, &'static str);

const LINK_ROWS: [[AboutLink; 2]; 2] = [
    [
        ("history", "history", UpdateWord::LinkHistory, UpdateWord::LinkHistorySub, RELEASES_URL),
        ("site", "globe", UpdateWord::LinkSite, UpdateWord::LinkSiteSub, "https://fuyu.tix.xin"),
    ],
    [
        ("report", "bug", UpdateWord::LinkReport, UpdateWord::LinkReportSub, "https://github.com/TixXin/fuyu/issues/new"),
        ("source", "code-xml", UpdateWord::LinkSource, UpdateWord::LinkSourceSub, "https://github.com/TixXin/fuyu"),
    ],
];

const PEERS: [&str; 4] = ["TX", "SL", "FX", "AK"];

impl FreshSettings {
    fn about_community(&self, theme: &Theme) -> AnyElement {
        let lang = theme.lang;
        let qr_btn = Button::new("comm-qr", UpdateWord::CommunityQr.shared(lang))
            .size(Size::Xs)
            .on_press(|_, cx| cx.open_url(COMMUNITY_URL));
        let icon_chip = |icon: &'static str| {
            div()
                .flex_none()
                .size(unit(28.0))
                .rounded(theme.radius(Radius::Small))
                .bg(theme.wash(Tone::Accent))
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(icon).size(Size::Xs).paint(Tone::Accent))
        };
        let group_box = div()
            .flex_1()
            .min_w_0()
            .p(unit(16.0))
            .rounded(theme.radius(Radius::Large))
            .bg(theme.colors.card)
            .flex()
            .flex_col()
            .gap(unit(10.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(theme.space(Size::S))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(unit(9.0))
                            .child(icon_chip("qr-code"))
                            .child(Text::plain("comm-g-t", UpdateWord::CommunityGroup.shared(lang)).size(Size::S).bold(true)),
                    )
                    .child(qr_btn),
            )
            .child(Text::plain("comm-g-s", UpdateWord::CommunityGroupSub.shared(lang)).size(Size::Xs).paint(Tone::Dim));
        let all_btn = Button::new("comm-all", UpdateWord::CommunityAll.shared(lang))
            .size(Size::Xs)
            .on_press(|_, cx| cx.open_url(CONTRIBUTORS_URL));
        let avatars = PEERS.into_iter().enumerate().map(|(idx, initials)| {
            div()
                .flex_none()
                .size(unit(28.0))
                .rounded_full()
                .bg(theme.wash(Tone::Accent))
                .flex()
                .items_center()
                .justify_center()
                .child(Text::plain(("peer", idx), initials).size(Size::Xs).bold(true).paint(Tone::Accent))
        });
        let contrib_box = div()
            .flex_1()
            .min_w_0()
            .p(unit(16.0))
            .rounded(theme.radius(Radius::Large))
            .bg(theme.colors.card)
            .flex()
            .flex_col()
            .gap(unit(10.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(theme.space(Size::S))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(unit(9.0))
                            .child(icon_chip("users"))
                            .child(Text::plain("comm-c-t", UpdateWord::CommunityContrib.shared(lang)).size(Size::S).bold(true)),
                    )
                    .child(all_btn),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(unit(6.0))
                    .children(avatars)
                    .child(Text::plain("comm-c-s", UpdateWord::CommunityPeers.shared(lang)).size(Size::Xs).paint(Tone::Dim)),
            );
        div()
            .w_full()
            .flex()
            .gap(unit(10.0))
            .child(group_box)
            .child(contrib_box)
            .into_any_element()
    }

    pub(in crate::fresh) fn about_links(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let has_dialog = self.known.facts.updates.as_ref().is_some_and(|news| {
            matches!(news.stage, Stage::Ready(_) | Stage::Portable(_) | Stage::Downloading(_))
                || news.undone.is_some()
        });
        let make_card = |(id, icon, word, help, link): AboutLink| {
            let source = Arc::clone(&self.source);
            let open_dialog = id == "history" && has_dialog;
            Stack::new(SharedString::from(format!("about-link-{id}")))
                .name(word.shared(lang))
                .fill(Fill::Card)
                .grow(true)
                .on_press(move |_, cx| {
                    if open_dialog {
                        source.open_update_dialog();
                    } else {
                        cx.open_url(link);
                    }
                })
                .child(
                    div()
                        .w_full()
                        .px(unit(16.0))
                        .py(unit(14.0))
                        .flex()
                        .items_center()
                        .gap(unit(12.0))
                        .child(
                            div()
                                .flex_none()
                                .size(unit(36.0))
                                .rounded(theme.radius(Radius::Medium))
                                .bg(theme.wash(Tone::Accent))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(Icon::new(icon).size(Size::S).paint(Tone::Accent)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(unit(2.0))
                                .child(Text::plain(SharedString::from(format!("lt-{id}")), word.shared(lang)).size(Size::S).bold(true))
                                .child(Text::plain(SharedString::from(format!("lh-{id}")), help.shared(lang)).size(Size::Xs).paint(Tone::Dim).lines(1)),
                        )
                        .child(Icon::new("arrow-up-right").size(Size::S).paint(Tone::Dim)),
                )
        };
        let rows = LINK_ROWS.map(|pair| {
            div()
                .w_full()
                .flex()
                .gap(unit(10.0))
                .child(make_card(pair[0]))
                .child(make_card(pair[1]))
        });
        let grid = div().w_full().flex().flex_col().gap(unit(10.0)).children(rows).into_any_element();
        let to_trouble = cx.weak_entity();
        let footer_link = |id: &'static str, word: UpdateWord, url: &'static str| {
            Button::new(id, word.shared(lang))
                .size(Size::Xs)
                .style(ButtonStyle::Ghost)
                .on_press(move |_, cx| cx.open_url(url))
        };
        let dot = |id: &'static str| Text::plain(id, "·").size(Size::Xs).paint(Tone::Dim);
        let colophon = div()
            .w_full()
            .pt(unit(8.0))
            .pb(unit(4.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(unit(6.0))
            .child(Text::plain("colophon", UpdateWord::Colophon.shared(lang)).size(Size::Xs).paint(Tone::Dim))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap(unit(4.0))
                    .child(footer_link("about-license", UpdateWord::LinkLicense, LICENSE_URL))
                    .child(dot("dot-1"))
                    .child(footer_link("about-third", UpdateWord::LinkThirdParty, THIRD_PARTY_URL))
                    .child(dot("dot-2"))
                    .child(footer_link("about-privacy", UpdateWord::LinkPrivacy, PRIVACY_URL))
                    .child(dot("dot-3"))
                    .child(
                        Button::new("about-trouble", UpdateWord::OpenTrouble.shared(lang))
                            .size(Size::Xs)
                            .style(ButtonStyle::Ghost)
                            .on_press(move |window, cx| {
                                let _ = to_trouble.update(cx, |this, cx| this.visit(Target::Page(TROUBLE), window, cx));
                            }),
                    ),
            );
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(unit(18.0))
            .child(section_block("sec-links", UpdateWord::SecLinks, grid, theme))
            .child(section_block("sec-community", UpdateWord::SecCommunity, self.about_community(theme), theme))
            .child(colophon)
            .into_any_element()
    }
}
