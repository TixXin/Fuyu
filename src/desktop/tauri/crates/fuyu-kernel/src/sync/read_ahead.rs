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

    pub fn is_sealed(&self, path: &str) -> Result<bool, BackendError> {
        let bytes = match self.backend.read(path) {
            Ok(bytes) => bytes,
            Err(BackendError::Failed(_)) => return Ok(false),
            Err(error) => return Err(error),
        };
        let sealed = bytes.as_deref().is_some_and(codec::is_sealed);
        self.kept.borrow_mut().insert(path.to_owned(), bytes);
        Ok(sealed)
    }

    pub fn read(&self, path: &str) -> Result<Option<Vec<u8>>, BackendError> {
        let kept = self.kept.borrow_mut().remove(path);
        kept.map_or_else(|| self.backend.read(path), Ok)
    }
}
