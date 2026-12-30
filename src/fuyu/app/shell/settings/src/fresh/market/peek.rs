use std::{rc::Rc, sync::Arc};

use app_kit::{
    Lang,
    peek::{LoadShot, Peek, Shot},
};
use gpui::{AnyElement, IntoElement, SharedString};

use crate::{fresh::{FreshSettings, plugins::views::say}, shop::Good, spec::said};

impl FreshSettings {
    pub(super) fn peeked(&self, at: usize, good: &Good, lang: Lang, row: AnyElement) -> AnyElement {
        if good.pictures.is_empty() {
            return row;
        }
        let title = said(&good.title, lang);
        let word = say(lang, ("预览图", "preview picture"));
        let all = good.pictures.len();
        let shots = good.pictures.iter().enumerate().map(|(number, picture)| Shot {
            key: picture.sha256.clone().into(),
            name: format!("{title} · {word} {}/{all}", number + 1).into(),
            width: picture.width,
            height: picture.height,
        }).collect();
        let (source, id) = (Arc::clone(&self.source), good.id.clone());
        let sums: Vec<_> = good.pictures.iter().map(|picture| picture.sha256.clone()).collect();
        let load: LoadShot = Rc::new(move |number, longest, cx| {
            let coming = sums.get(number).map(|sum| source.picture(&id, sum, longest));
            cx.background_executor().spawn(async move { coming?.await })
        });
        let name = format!("{title} · {word}");
        Peek::new(SharedString::from(format!("peek-{at}-{}", good.id)), name, shots, load, row).into_any_element()
    }
}
