use std::sync::{Arc, Weak};

use fuyu_api::Manifest;

#[derive(Clone, Debug, Default)]
pub(crate) struct ReadOwner(Weak<Manifest>);

impl PartialEq for ReadOwner {
    fn eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

impl ReadOwner {
    pub(crate) fn upgrade(&self) -> Option<Arc<Manifest>> {
        self.0.upgrade()
    }
}

pub struct ManifestSource<'a> {
    pub(super) manifest: &'a Manifest,
    pub(super) owner: ReadOwner,
}

impl<'a> From<&'a Manifest> for ManifestSource<'a> {
    fn from(manifest: &'a Manifest) -> Self {
        Self { manifest, owner: ReadOwner::default() }
    }
}

impl<'a> From<&'a Arc<Manifest>> for ManifestSource<'a> {
    fn from(manifest: &'a Arc<Manifest>) -> Self {
        Self { manifest, owner: ReadOwner(Arc::downgrade(manifest)) }
    }
}
