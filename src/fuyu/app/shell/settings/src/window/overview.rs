use app_kernel::Status;
use app_kit::{Size, Tone, icon::Icon, stack::Fill, stack::Stack, text::Text};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString};

use super::SettingsWindow;
use crate::{
    Word,
    pages::{self, CHANGED, PLUGINS},
};

impl SettingsWindow {
    fn tile(
        &self,
        icon: &'static str,
        word: Word,
        count: Option<(usize, Tone)>,
        page: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = word.shared(self.lang);
        let name = match count {
            Some((count, _)) => format!("{title} {count}").into(),
            None => title.clone(),
        };
        let this = cx.entity().downgrade();
        let mut line = Stack::new("line")
            .across()
            .gap(Size::M)
            .child(Icon::new(icon).paint(Tone::Dim))
            .child(Text::plain("title", title).grow(true));
        if let Some((count, tone)) = count {
            line = line.child(
                Text::plain("count", SharedString::from(count.to_string()))
                    .bold(true)
                    .paint(tone),
            );
        }
        Stack::new(page)
            .fill(Fill::Card)
            .padded(Size::L)
            .name(name)
            .on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.turn(page, None, window, cx));
            })
            .child(line.child(Icon::new("chevron-right").size(Size::S).paint(Tone::Dim)))
            .into_any_element()
    }

    pub(super) fn overview(&self, cx: &mut Context<Self>) -> AnyElement {
        let cards = &self.facts.cards;
        let on = cards
            .iter()
            .filter(|card| app_kernel::supports_runtime(card.runtime) && !matches!(card.status, Status::Off { .. }))
            .count();
        let troubled = cards.iter().filter(|card| in_trouble(&card.status)).count();
        let changed = pages::find(CHANGED).map_or(0, |page| {
            let sections = page.sections(&self.now());
            sections.iter().map(|section| section.fields.len()).sum()
        });
        let mut tiles = Vec::new();
        if troubled > 0 {
            let count = Some((troubled, Tone::Danger));
            tiles.push(
                Stack::new("troubled")
                    .child(self.tile("triangle-alert", Word::OverviewTroubled, count, PLUGINS, cx))
                    .into_any_element(),
            );
        }
        let plain = |count| Some((count, Tone::Plain));
        tiles.push(self.tile("puzzle", Word::OverviewPlugins, plain(on), PLUGINS, cx));
        tiles.push(self.tile(
            "history",
            Word::OverviewChanged,
            plain(changed),
            CHANGED,
            cx,
        ));
        tiles.push(self.tile("app-window", Word::OverviewIsland, None, "opening", cx));
        Stack::new("tiles").children(tiles).into_any_element()
    }
}

pub fn in_trouble(status: &Status) -> bool {
    use app_kernel::Why;
    matches!(
        status,
        Status::Broken { .. }
            | Status::Off {
                why: Some(Why::Faults { .. } | Why::Revoked { .. })
            }
    )
}
