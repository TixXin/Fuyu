use super::{ListKept, Shown};
use crate::page::{ListEnd, ListGeneration};

impl ListKept {
    pub(crate) fn end(&self, id: &str) -> ListEnd {
        let entity = match &self.entity {
            Shown::List(list) => list.entity_id(),
            Shown::Grid(grid) => grid.entity_id(),
        };
        let total = self.spec.total;
        ListEnd {
            id: id.to_owned(),
            generation: ListGeneration { entity, revision: self.revision },
            total,
            last_loaded: total.checked_sub(1).is_some_and(|last| self.fresh.contains(&last)),
        }
    }
}
