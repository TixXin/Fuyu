use std::{cell::RefCell, collections::BTreeMap};

use super::{
    backend::{Backend, BackendError},
    codec,
};

pub struct ReadAhead<'a> {
    backend: &'a dyn Backend,
    kept: RefCell<BTreeMap<String, Option<Vec<u8>>>>,
}

impl<'a> ReadAhead<'a> {
    pub fn new(backend: &'a dyn Backend) -> Self {
        Self { backend, kept: RefCell::default() }
    }

    pub fn sealed(&self, path: &str) -> Result<Option<bool>, BackendError> {
        let bytes = match self.backend.read(path) {
            Ok(bytes) => bytes,
            Err(BackendError::Failed(_)) => return Ok(None),
            Err(error) => return Err(error),
        };
        let sealed = bytes.as_deref().and_then(|bytes| match codec::is_sealed(bytes) {
            true => Some(true),
            false => codec::decode_plain(path, bytes).is_ok().then_some(false),
        });
        self.kept.borrow_mut().insert(path.to_owned(), bytes);
        Ok(sealed)
    }

    pub fn read(&self, path: &str) -> Result<Option<Vec<u8>>, BackendError> {
        let kept = self.kept.borrow_mut().remove(path);
        kept.map_or_else(|| self.backend.read(path), Ok)
    }
}
