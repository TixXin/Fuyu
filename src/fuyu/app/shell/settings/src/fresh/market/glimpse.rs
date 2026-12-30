use std::{rc::Rc, sync::Arc};

use app_kit::{
    Lang, Radius, Size, Theme, Tip, Tone,
    icon::{Icon, IconSource},
    image::{Fit, Image, LoadPicture, Trouble},
    text::Text,
    unit,
};
use gpui::{AnyElement, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Task, div};

use crate::{fresh::{FreshSettings, plugins::views::say}, shop::Good, spec::said};

const WIDE: f32 = 380.0;
const RATIO: f32 = 1.6;
const BARE_TALL: f32 = 96.0;

impl FreshSettings {
    fn picture_loader(&self, good: &Good) -> Option<(SharedString, LoadPicture)> {
        let picture = good.picture.clone()?;
        let source = Arc::clone(&self.source);
        let key = SharedString::from(format!("market:{}", picture.sha256));
        let load: LoadPicture = Rc::new(move |_, cx| match source.good_picture(&picture) {
            Some(coming) => cx.background_executor().spawn(coming),
            None => Task::ready(Err(Trouble::Missing)),
        });
        Some((key, load))
    }

    pub(in crate::fresh) fn good_picture(&self, good: &Good, lang: Lang) -> Option<Image> {
        let (key, load) = self.picture_loader(good)?;
        Some(shown(key, &said(&good.title, lang), load, lang))
    }

    pub(super) fn glimpsed(&self, good: &Good, cell: AnyElement, theme: &Rc<Theme>) -> AnyElement {
        let lang = theme.lang;
        let (title, summary) = (said(&good.title, lang), said(&good.summary, lang));
        let icon = good.icon.clone().unwrap_or_else(|| IconSource::Name("puzzle".into()));
        let loader = self.picture_loader(good);
        let worn = Rc::clone(theme);
        let draw = Rc::new(move |_: &mut gpui::Window, _: &mut gpui::App| {
            let top = match &loader {
                Some((key, load)) => shown(key.clone(), &title, Rc::clone(load), lang).width(WIDE).into_any_element(),
                None => div().w_full().h(unit(BARE_TALL)).flex().items_center().justify_center()
                    .rounded(worn.radius(Radius::Medium)).bg(worn.colors.sunken)
                    .child(Icon::new(icon.clone()).size(Size::Xl).paint(Tone::Accent))
                    .into_any_element(),
            };
            let missing = loader.is_none().then(|| {
                Text::plain("no-picture", say(lang, ("这个插件还没有预览图", "This plugin has no preview picture yet"))).size(Size::Xs).paint(Tone::Dim)
            });
            div().w_full().flex().flex_col().gap(worn.space(Size::S))
                .child(top)
                .child(Text::plain("title", title.clone()).bold(true))
                .child(Text::plain("summary", summary.clone()).size(Size::S).paint(Tone::Dim))
                .children(missing)
                .into_any_element()
        });
        div().id(SharedString::from(format!("glimpse-{}", good.id))).w_full().child(cell).tip_card(WIDE, draw, theme).into_any_element()
    }
}

fn shown(key: SharedString, title: &SharedString, load: LoadPicture, lang: Lang) -> Image {
    let name = format!("{title}: {}", say(lang, ("预览图", "Preview picture")));
    Image::loaded("picture", key, name, load).ratio(RATIO).fit(Fit::Contain)
}
