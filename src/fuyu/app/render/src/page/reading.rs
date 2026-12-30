use gpui::EntityId;

use super::Page;

mod order;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ListGeneration {
    pub entity: EntityId,
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListEnd {
    pub id: String,
    pub generation: ListGeneration,
    pub total: usize,
    pub last_loaded: bool,
}

impl Page {
    pub fn list_ends(&self) -> Option<Vec<ListEnd>> {
        if self.shared.still || self.tree.is_none() {
            return None;
        }
        let mut ends: Vec<_> = self.kept.lists.iter().map(|(id, list)| list.end(id)).collect();
        ends.sort_unstable_by(|a, b| a.id.cmp(&b.id));
        Some(ends)
    }
}
