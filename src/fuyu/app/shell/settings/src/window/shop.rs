use app_kit::{
    Amount, Size, Theme, Tone,
    badge::Badge,
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    icon::{Icon, IconSource},
    progress::Progress,
    stack::{Fill, Stack},
    text::Text,
    time_text::{Clock, TimeText},
    toggle::Toggle,
};
use gpui::{
    AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder,
};

use super::SettingsWindow;
use crate::{
    Act, Word,
    shop::{Going, Good, Hitch, Moved, Shop, Stock},
    spec::said,
};

const MEGABYTE: f64 = 1_048_576.0;

fn why(hitch: &Hitch) -> (Word, Option<&str>) {
    match hitch {
        Hitch::Offline => (Word::HitchOffline, None),
        Hitch::NotTrusted => (Word::HitchNotTrusted, None),
        Hitch::Behind => (Word::HitchBehind, None),
        Hitch::TooOld => (Word::HitchTooOld, None),
        Hitch::Damaged => (Word::HitchDamaged, None),
        Hitch::Moved(moved) => (moved_to(*moved), None),
        Hitch::Withdrawn(why) => (Word::StateRevoked, Some(why)),
        Hitch::Other(why) => (Word::NotDone, Some(why)),
    }
}

const fn moved_to(moved: Moved) -> Word {
    match moved {
        Moved::Repository => Word::MovedRepository,
        Moved::Signer => Word::MovedSigner,
    }
}

fn order(good: &Good) -> (bool, bool) {
    (!good.can_update, good.installed.is_some())
}

impl SettingsWindow {
    fn say_hitch(&self, hitch: &Hitch) -> AnyElement {
        self.say(why(hitch))
    }

    fn say(&self, (word, detail): (Word, Option<&str>)) -> AnyElement {
        let text = match detail {
            Some(detail) => format!("{}: {detail}", word.text(self.lang)).into(),
            None => word.shared(self.lang),
        };
        Text::plain("hitch", text)
            .size(Size::S)
            .paint(Tone::Warn)
            .lines(3)
            .into_any_element()
    }

    pub(super) fn market(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(shop) = &self.facts.shop else {
            if self.loaded {
                return Empty::new("unavailable", EmptyKind::Nothing, Word::ShopNotRead.shared(self.lang))
                    .hint(Word::ShopUnavailable.shared(self.lang))
                    .into_any_element();
            }
            return Empty::new("loading", EmptyKind::Loading, "")
                .rows(3)
                .into_any_element();
        };
        let mut goods: Vec<&Good> = shop.goods.iter().collect();
        goods.sort_by_key(|good| (Some(good.id.as_str()) != self.first.as_deref(), order(good)));
        let nothing = goods.is_empty().then(|| match (shop.stock, shop.is_checking) {
            (Stock::Never, true) => Empty::new("loading", EmptyKind::Loading, "").rows(3),
            (Stock::Ready, _) => Empty::new("none", EmptyKind::Nothing, Word::ShopNothing.shared(self.lang)),
            _ => Empty::new("none", EmptyKind::Nothing, Word::ShopNotRead.shared(self.lang))
                .hint(Word::ShopNotReadHint.shared(self.lang)),
        });
        Stack::new("market")
            .child(self.counter(shop, cx))
            .children(nothing)
            .children(goods.into_iter().map(|good| self.good(good, theme, cx)).collect::<Vec<_>>())
            .into_any_element()
    }

    fn counter(&self, shop: &Shop, cx: &mut Context<Self>) -> AnyElement {
        let lang = self.lang;
        let this = cx.entity().downgrade();
        let by_itself = Toggle::new("by-itself", Word::ShopByItself.shared(lang), shop.by_itself)
            .hint(Word::ShopByItselfHelp.shared(lang))
            .on_change(move |on, window, cx| {
                let _ = this.update(cx, |this, cx| this.update_by_itself(on, window, cx));
            });
        let this = cx.entity().downgrade();
        let look = Button::new("check", Word::ShopCheck.shared(lang))
            .icon("refresh-cw")
            .style(ButtonStyle::Ghost)
            .busy(shop.is_checking)
            .on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.check_market(window, cx));
            });
        let checked = shop.checked.map(|at| {
            Stack::new("checked")
                .across()
                .gap(Size::Xs)
                .child(
                    Text::plain("checked", Word::ShopChecked.shared(lang))
                        .size(Size::S)
                        .paint(Tone::Dim),
                )
                .child(
                    TimeText::new("at", Clock::Ago(at))
                        .size(Size::S)
                        .paint(Tone::Dim),
                )
        });
        Stack::new("counter")
            .fill(Fill::Card)
            .padded(Size::L)
            .gap(Size::M)
            .child(by_itself)
            .child(
                Stack::new("look")
                    .across()
                    .wrap(true)
                    .gap(Size::M)
                    .child(look)
                    .children(checked),
            )
            .children(shop.hitch.as_ref().map(|hitch| match hitch {
                Hitch::Offline => self.say((Word::HitchNoMarket, None)),
                hitch => self.say_hitch(hitch),
            }))
            .into_any_element()
    }

    pub(super) fn update_button(&self, good: &Good, cx: &mut Context<Self>) -> Option<AnyElement> {
        let lang = self.lang;
        let title = said(&good.title, lang);
        let word = match (&good.installed, good.can_update) {
            (None, _) => Word::ShopInstall,
            (Some(_), true) => Word::ShopUpdate,
            (Some(_), false) => return None,
        };
        let (this, plugin) = (cx.entity().downgrade(), good.id.clone());
        let also_moved = good.moved.is_some();
        let button = Button::new("put", word.shared(lang))
            .name(format!("{title}: {}", word.text(lang)))
            .busy(good.going.is_some() || self.busy.contains(&good.id))
            .when(also_moved, |button| button.confirm(Word::ShopUpdateMoved.shared(lang)))
            .on_press(move |window, cx| {
                let act = Act::Put { also_moved };
                let _ = this.update(cx, |this, cx| this.act(plugin.clone(), act, window, cx));
            });
        Some(button.into_any_element())
    }

    pub(super) fn on_its_way(&self, good: &Good) -> Option<AnyElement> {
        let (word, part) = match good.going? {
            Going::Waiting => (Word::GoingWaiting, None),
            Going::Downloading(part) => (Word::GoingDownloading, Some(part)),
            Going::Installing => (Word::GoingInstalling, None),
        };
        let word = word.shared(self.lang);
        Some(match part {
            Some(part) => Progress::new("going", word, Amount::Value(part))
                .size(Size::S)
                .into_any_element(),
            None => Text::plain("going", word)
                .size(Size::S)
                .paint(Tone::Info)
                .into_any_element(),
        })
    }

    fn good(&self, good: &Good, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let lang = self.lang;
        let title = said(&good.title, lang);
        let key = format!("{} ", good.id);
        let is_open = self.opened.as_deref() == Some(key.as_str());
        let dim = |id: &'static str, text: SharedString| Text::plain(id, text).size(Size::Xs).paint(Tone::Dim);
        let versions = match &good.installed {
            Some(installed) if good.can_update => format!("{installed} → {}", good.version),
            Some(installed) => installed.clone(),
            None => good.version.clone(),
        };
        let badge = if good.official { Word::ShopOfficial.shared(lang) } else { good.publisher.clone().into() };
        let has = (good.installed.is_some() && !good.can_update).then(|| Badge::text(Word::ShopInstalled.shared(lang)).paint(Tone::Good));
        let heading = Stack::new("heading")
            .across()
            .wrap(true)
            .gap(Size::S)
            .child(Text::plain("title", title.clone()).bold(true))
            .child(self.runtime_badge(good.runtime))
            .child(dim("version", versions.into()))
            .child(Badge::text(badge))
            .children(has);
        let about = Stack::new("about")
            .gap(Size::Xs)
            .child(heading)
            .child(
                Text::plain("summary", said(&good.summary, lang))
                    .size(Size::S)
                    .paint(Tone::Dim)
                    .lines(2),
            )
            .when(!app_kernel::supports_runtime(good.runtime), |about| {
                about.child(Text::plain("runtime-state", Word::NodeUnavailable.shared(lang)).size(Size::S).paint(Tone::Warn).lines(3))
            })
            .children(self.on_its_way(good))
            .children(good.moved.map(|moved| self.say_hitch(&Hitch::Moved(moved))))
            .children(good.hitch.as_ref().filter(|_| good.moved.is_none()).map(|hitch| self.say_hitch(hitch)));
        let this = cx.entity().downgrade();
        let details = Button::icon_only(
            "details",
            if is_open { "chevron-up" } else { "chevron-down" },
            format!("{title}: {}", Word::PluginDetails.text(lang)),
        )
        .expanded(is_open)
        .on_press(move |_, cx| {
            let _ = this.update(cx, |this, cx| {
                this.opened = (!is_open).then(|| key.clone());
                cx.notify();
            });
        });
        let icon = good.icon.clone().unwrap_or_else(|| IconSource::Name("puzzle".into()));
        let line = div()
            .w_full()
            .flex()
            .items_center()
            .gap(theme.space(Size::L))
            .child(Icon::new(icon).size(Size::Xl))
            .child(div().flex_1().min_w_0().child(about))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(theme.space(Size::S))
                    .children(self.update_button(good, cx))
                    .child(details),
            );
        Stack::new(SharedString::from(good.id.clone()))
            .name(title)
            .fill(Fill::Card)
            .padded(Size::L)
            .gap(Size::L)
            .child(line)
            .when(is_open, |made| made.child(self.more_of(good, cx)))
            .into_any_element()
    }

    fn more_of(&self, good: &Good, cx: &mut Context<Self>) -> AnyElement {
        let lang = self.lang;
        let size = format!("{:.1} MB · {} · {}", (good.size as f64 / MEGABYTE).max(0.1), good.publisher, good.id);
        let notes = said(&good.notes, lang);
        let (this, plugin) = (cx.entity().downgrade(), good.id.clone());
        let betas = good.installed.is_some() && (good.beta || good.has_beta);
        let betas = betas.then(|| {
            Toggle::new("beta", Word::ShopBeta.shared(lang), good.beta)
                .hint(Word::ShopBetaHelp.shared(lang))
                .on_change(move |on, window, cx| {
                    let _ = this.update(cx, |this, cx| this.take_betas(plugin.clone(), on, window, cx));
                })
        });
        Stack::new("more")
            .gap(Size::M)
            .child(Text::plain("size", size).size(Size::S).paint(Tone::Dim))
            .children((!notes.is_empty()).then(|| {
                Stack::new("notes")
                    .title(Word::ShopNotes.shared(lang))
                    .fill(Fill::Sunken)
                    .padded(Size::L)
                    .child(Text::plain("notes", notes).size(Size::S))
            }))
            .children(betas)
            .into_any_element()
    }
}
