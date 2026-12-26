use std::sync::Arc;

use app_system_base::{Result, subscription::Subscription};
use fuyu_system_input::clipboard::Program;

use super::payload::is_unc;

pub type Items = Vec<Vec<(String, Vec<u8>)>>;

pub type Changed = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Windows,
    Mac,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
}

pub trait Pasteboard: Send + Sync {
    fn dialect(&self) -> Dialect;
    fn version(&self) -> u64;
    fn with_open(&self, access: Access, work: &mut dyn FnMut(&mut dyn Session)) -> Result<()>;
    fn watch(&self, changed: Changed) -> Result<Subscription>;

    fn is_network(&self, path: &str) -> bool {
        is_unc(path)
    }
}

pub trait Session {
    fn version(&self) -> u64;
    fn kinds(&self) -> Vec<Vec<String>>;
    fn data(&mut self, item: usize, kind: &str) -> Option<Vec<u8>>;
    fn program(&self) -> Option<Program>;
    fn replace(&mut self, items: &Items) -> Result<()>;

    fn converted_png(&mut self, _item: usize) -> Option<Vec<u8>> {
        None
    }
}
