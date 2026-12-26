use app_kit::{
    Ground, Lang, Look,
    context_menu::{MenuButton, MenuGroup, MenuItem, MenuSpec},
};
use gpui::{App, Context, Window};

use super::FreshSettings;
use crate::Word;

const fn name(ground: Ground) -> Word {
    match ground {
        Ground::Dark => Word::GroundDark,
        Ground::SoftDark => Word::GroundSoftDark,
        Ground::SoftLight => Word::GroundSoftLight,
        Ground::Light => Word::GroundLight,
    }
}

impl FreshSettings {
    pub(super) fn ground_button(&self, lang: Lang, cx: &Context<Self>) -> MenuButton {
        let now = self.ground();
        let is_light = now.look() == Look::Light;
        let word = if is_light { Word::LookToDark } else { Word::LookToLight };
        let (this, picked) = (cx.entity().downgrade(), cx.entity().downgrade());
        let menu = move |_: &mut Window, _: &mut App| {
            let items = Ground::ALL.map(|ground| MenuItem::new(ground.id(), name(ground).shared(lang)).checked(ground == now));
            MenuSpec::new(Word::LookName.shared(lang), vec![MenuGroup::new(items.into())])
        };
        MenuButton::new("ground", menu)
            .in_the_strip()
            .icon("moon")
            .swaps("sun", is_light)
            .name(word.shared(lang))
            .tip(format!("{}\n{}", word.text(lang), Word::LookMore.text(lang)))
            .on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| this.wear(this.ground().flipped(), cx));
            })
            .on_pick(move |id, _, cx| {
                let _ = picked.update(cx, |this, cx| {
                    if let Some(ground) = Ground::find(&id) {
                        this.wear(ground, cx);
                    }
                });
            })
    }
}
