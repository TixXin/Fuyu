use app_kit::Lang;

use super::{Index, Match, Matches, Query, Rank, old};
use crate::fresh::general::restoration_title;

impl Index {
    pub(in crate::fresh) const RESTORATION: &str = "general|previous-plugins";

    pub(super) fn match_restoration(&self, query: &Query, found: &mut Matches) {
        let Some(at) = self.pages.iter().position(|page| page.id == old::GENERAL) else { return };
        let [zh, en] = [Lang::Zh, Lang::En].map(restoration_title);
        let text = query.text(&zh, &en, &["补装", "找回插件", "换机", "restore plugins", "install previous plugins"]);
        let Some(score) = query.weigh(&text) else { return };
        found.push(Self::RESTORATION.into(), Match {
            at,
            rank: Rank::from_match(score, Rank::SystemField),
            label: restoration_title(self.lang),
            group: Default::default(),
            hint: Default::default(),
            redirect: None,
        });
    }
}
