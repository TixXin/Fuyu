use gpui::{ExternalPaths, SharedString};

use super::{Held, ListDone, Ways};

pub(crate) struct FileTarget {
    id: SharedString,
    at: usize,
    revision: u64,
}

impl Ways {
    pub(crate) fn file_target(&self, held: &Held, at: usize, id: &SharedString) -> Option<FileTarget> {
        let revision = self.file_target_revision?;
        if !self.takes || held.fresh_place(id) != Some(at) {
            return None;
        }
        Some(FileTarget { id: id.clone(), at, revision })
    }
}

impl FileTarget {
    pub(crate) fn dropped(&self, ways: &Ways, held: &Held, visible: bool, paths: &ExternalPaths) -> ListDone {
        let paths = paths.paths().to_vec();
        if visible && ways.file_target_revision == Some(self.revision)
            && held.fresh_place(&self.id) == Some(self.at)
            && held.current(self.at).is_some_and(|row| row.id == self.id)
        {
            ListDone::FilesOn { id: self.id.clone(), revision: self.revision, paths }
        } else {
            ListDone::Files(paths)
        }
    }
}
