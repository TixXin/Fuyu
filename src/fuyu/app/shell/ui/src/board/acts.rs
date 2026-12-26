use app_kit::{Lang, Theme};
use app_shell_core::board::{
    UNDO_MOST,
    layout::Layout,
    plan::Way,
    size::WidgetSize,
    target::{nudged, to_page},
};
use gpui::{Context, SharedString};

use super::{
    Board, BoardDeed,
    hand::Hand,
    history,
    words::{Word, added, place, removed},
};

impl Board {
    pub(super) fn change(&mut self, layout: Layout, said: SharedString, cx: &mut Context<Self>) {
        if self.is_picture() || layout == self.layout {
            return;
        }
        if let Some(here) = &mut self.arrival {
            here.chosen = true;
        }
        self.hand = Hand::default();
        let before = std::mem::replace(&mut self.layout, layout);
        self.past.push(before);
        if self.past.len() > UNDO_MOST {
            self.past.remove(0);
        }
        self.said = said;
        self.tell(BoardDeed::Changed(self.layout.clone()), cx);
        self.follow();
        self.settle(cx);
        self.reveal_here(cx);
    }

    fn reveal_here(&mut self, cx: &mut Context<Self>) {
        let index = self.at.as_ref().and_then(|id| self.layout.index(id));
        if let Some(index) = index {
            self.reveal(index, cx);
        }
    }

    fn follow(&mut self) {
        let index = self.at.as_ref().and_then(|id| self.layout.index(id));
        if let Some(page) = index.map(|index| self.plan().page_of(index))
            && page != self.page
        {
            self.show_page(page);
        }
    }

    fn describe(&self, layout: &Layout, id: &str, cx: &gpui::App) -> SharedString {
        self.describe_in(layout, id, Theme::of(cx).lang)
    }

    pub(super) fn describe_in(&self, layout: &Layout, id: &str, lang: Lang) -> SharedString {
        let Some(index) = layout.index(id) else {
            return SharedString::default();
        };
        let size = layout.items[index].size;
        let cells = (size.columns(), size.rows());
        place(
            &self.name_of(id),
            index + 1,
            layout.items.len(),
            cells,
            lang,
        )
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        if self.is_picture() {
            return;
        }
        let Some(mut before) = self.past.pop() else {
            return;
        };
        self.hand = Hand::default();
        history::keep_latest(&self.layout, &mut before);
        self.layout = before;
        self.said = Word::Undone.shared(Theme::of(cx).lang);
        self.tell(BoardDeed::Changed(self.layout.clone()), cx);
        self.settle(cx);
    }

    pub fn add(
        &mut self,
        plugin: &str,
        widget: &str,
        size: Option<WidgetSize>,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        if self.is_picture() {
            return None;
        }
        let offered = self
            .kind(plugin, widget)
            .map(|kind| kind.offered().to_vec());
        let size = size.or_else(|| WidgetSize::usual(&offered.unwrap_or_default()))?;
        let mut layout = self.layout.clone();
        let id = layout.add(plugin, widget, size)?;
        let name = self.kind(plugin, widget).map(|kind| kind.title.clone());
        let said = added(&name.unwrap_or_default(), Theme::of(cx).lang);
        self.at = Some(id.clone());
        self.change(layout, said, cx);
        Some(id)
    }

    pub fn remove(&mut self, id: &str, cx: &mut Context<Self>) {
        let name = self.name_of(id);
        let mut layout = self.layout.clone();
        let Some(index) = layout.index(id) else {
            return;
        };
        layout.remove(id);
        if self.at.as_deref() == Some(id) {
            let next = layout.items.get(index).or_else(|| layout.items.last());
            self.at = next.map(|item| item.id.clone());
        }
        self.change(layout, removed(&name, Theme::of(cx).lang), cx);
    }

    pub fn resize(&mut self, id: &str, size: WidgetSize, cx: &mut Context<Self>) {
        let mut layout = self.layout.clone();
        if layout.resize(id, size) {
            self.at = Some(id.to_owned());
            let said = self.describe(&layout, id, cx);
            self.change(layout, said, cx);
        }
    }

    pub(super) fn next_size(&mut self, id: &str, cx: &mut Context<Self>) {
        let size = self.layout.item(id).map(|item| item.size);
        if let Some(size) = size.and_then(|size| size.next(&self.sizes_of(id))) {
            self.resize(id, size, cx);
        }
    }

    pub(super) fn moved(&mut self, id: &str, to: Option<Layout>, cx: &mut Context<Self>) {
        if let Some(layout) = to {
            self.at = Some(id.to_owned());
            let said = self.describe(&layout, id, cx);
            self.change(layout, said, cx);
        }
    }

    pub(super) fn nudge(&mut self, id: &str, forward: bool, cx: &mut Context<Self>) {
        let to = nudged(&self.layout, id, forward, self.grid());
        self.moved(id, to, cx);
    }

    pub(super) fn send(&mut self, id: &str, forward: bool, cx: &mut Context<Self>) {
        let to = to_page(&self.layout, id, forward, self.grid());
        self.moved(id, to, cx);
    }

    pub(super) fn walk(&mut self, way: Way, cx: &mut Context<Self>) {
        let index = self.at.as_ref().and_then(|id| self.layout.index(id));
        let next = match index {
            Some(index) => self.plan().beside(index, way),
            None => self.plan().on_page(self.page).next(),
        };
        self.stand(next, cx);
    }

    pub(super) fn stand(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        if let Some(item) = index.and_then(|index| self.layout.items.get(index)) {
            self.at = Some(item.id.clone());
            self.follow();
            self.settle(cx);
            self.reveal_here(cx);
        }
    }
}
