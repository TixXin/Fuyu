use app_shell_core::board::layout::{Item, Layout};

pub(super) struct Step {
    pub layout: Layout,
    pub target: Option<String>,
}

impl Step {
    pub fn new(layout: Layout, id: &str, selected: Option<&str>) -> Self {
        let target = layout
            .item(id)
            .or_else(|| selected.and_then(|previous| layout.item(previous)))
            .or_else(|| layout.items.last())
            .map(|item| item.id.clone());
        Self { layout, target }
    }
}

fn same_instance(a: &Item, b: &Item) -> bool {
    a.id == b.id && a.plugin == b.plugin && a.widget == b.widget
}

fn accepts(current: &Item, next: &Item) -> bool {
    next.revision > current.revision
        || next.revision == current.revision && next.settings == current.settings
}

pub(super) fn settings_only(current: &Layout, next: &Layout) -> bool {
    current.made == next.made
        && current.items.len() == next.items.len()
        && current.items.iter().zip(&next.items).all(|(a, b)| {
            same_instance(a, b)
                && a.size == b.size
                && a.new_page == b.new_page
                && accepts(a, b)
        })
}

pub(super) fn keep_latest(current: &Layout, next: &mut Layout) {
    next.made = next.made.max(current.made);
    for item in &mut next.items {
        if let Some(live) = current.item(&item.id)
            && same_instance(live, item)
            && !accepts(live, item)
        {
            item.settings.clone_from(&live.settings);
            item.revision = live.revision;
        }
    }
}
