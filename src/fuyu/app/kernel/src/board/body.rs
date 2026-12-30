use super::{Arc, Board, MutexGuard, Package, Placed, Point, Stored, Surface, Table, Weak, lock};

pub(crate) struct BodyCard {
    key: (Arc<str>, Surface),
    revision: u64,
    owner: Weak<Package>,
}

pub(crate) struct Bodies<'a>(MutexGuard<'a, Table>);

impl Stored {
    fn accepts_body(&self, revision: u64) -> bool {
        self.has_body && self.available(revision) && self.pending.strong_count() == 0
    }
}

impl Board {
    pub(crate) fn body_card(&self, placed: &Placed) -> Option<BodyCard> {
        if placed.surface.point != Point::Banner || placed.surface.instance.is_some() {
            return None;
        }
        let key = (placed.plugin.clone(), placed.surface.clone());
        let table = lock(&self.0);
        let item = table.all.get(&key)?;
        if !item.accepts_body(placed.revision) || !Arc::ptr_eq(&item.content, &placed.content) {
            return None;
        }
        Some(BodyCard { key, revision: item.revision, owner: item.answer_owner.clone() })
    }

    pub(crate) fn bodies(&self) -> Bodies<'_> {
        Bodies(lock(&self.0))
    }

    pub(crate) fn try_bodies(&self) -> Option<Bodies<'_>> {
        self.0.try_lock().ok().map(Bodies)
    }
}

impl Bodies<'_> {
    pub(crate) fn contains(&self, card: &BodyCard) -> bool {
        self.0.all.get(&card.key).is_some_and(|item| {
            item.accepts_body(card.revision) && item.answer_owner.ptr_eq(&card.owner)
        })
    }
}

impl BodyCard {
    pub(crate) fn plugin(&self) -> &str {
        &self.key.0
    }

    pub(crate) fn surface(&self) -> &Surface {
        &self.key.1
    }

    pub(crate) fn belongs_to(&self, package: &Arc<Package>) -> bool {
        self.key.0 == package.id && self.owner.ptr_eq(&Arc::downgrade(package))
    }
}
