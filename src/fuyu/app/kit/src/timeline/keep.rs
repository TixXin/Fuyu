use gpui::{ListOffset, Pixels, SharedString, px};

use super::{Moment, Timeline, lay::Item};

pub(super) struct Keep {
    below: Vec<SharedString>,
    above: Vec<SharedString>,
    lead: Vec<Item>,
    offset: Pixels,
}

fn same_kind(one: &Item, other: &Item) -> bool {
    matches!((one, other), (Item::Day(_), Item::Day(_)) | (Item::Now, Item::Now))
}

impl Keep {
    fn new(items: &[Item], moments: &[Moment], top: ListOffset) -> Option<Self> {
        if top.item_ix == 0 && top.offset_in_item <= px(0.0) {
            return None;
        }
        let (above, below) = items.split_at(top.item_ix.min(items.len()));
        let id = |item: &Item| if let Item::Moment(at) = item { Some(moments[*at].id.clone()) } else { None };
        Some(Self {
            below: below.iter().filter_map(id).collect(),
            above: above.iter().rev().filter_map(id).collect(),
            lead: below.iter().take_while(|item| !matches!(item, Item::Moment(_))).copied().collect(),
            offset: top.offset_in_item,
        })
    }

    fn find(&self, items: &[Item], moments: &[Moment]) -> Option<ListOffset> {
        let place = |id: &SharedString| items.iter().position(|item| matches!(item, Item::Moment(at) if moments[*at].id == *id));
        let at = |item_ix, offset_in_item| Some(ListOffset { item_ix, offset_in_item });
        if let Some(first) = self.below.first().and_then(place) {
            let start = first.saturating_sub(self.lead.len());
            let led = items[start..first].iter().zip(&self.lead).filter(|(new, old)| same_kind(new, old)).count() == self.lead.len();
            return if led { at(start, self.offset) } else { at(first, px(0.0)) };
        }
        self.below.iter().chain(&self.above).find_map(place).and_then(|place| at(place, px(0.0)))
    }
}

impl Timeline {
    pub(super) fn keep_place(&mut self) {
        if !self.items.is_empty() {
            self.keep = Keep::new(&self.items, &self.spec.moments, self.state.logical_scroll_top());
        }
    }

    pub(super) fn go_back(&mut self) {
        if let Some(place) = self.keep.take().and_then(|keep| keep.find(&self.items, &self.spec.moments)) {
            self.state.scroll_to(place);
        }
    }
}
