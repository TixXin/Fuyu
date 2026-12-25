use std::{
    fmt,
    ops::{Deref, DerefMut},
    sync::Arc,
};

trait Memory: Send + Sync {
    fn read(&self) -> &[u8];
    fn write(&mut self) -> &mut [u8];
    fn blank(&self, width: u32, height: u32) -> Fresh;
}

struct Kept<T> {
    bytes: T,
    blank: fn(u32, u32) -> T,
}

impl<T: DerefMut<Target = [u8]> + Send + Sync + 'static> Memory for Kept<T> {
    fn read(&self) -> &[u8] {
        &self.bytes
    }

    fn write(&mut self) -> &mut [u8] {
        &mut self.bytes
    }

    fn blank(&self, width: u32, height: u32) -> Fresh {
        Fresh::new((self.blank)(width, height), self.blank)
    }
}

pub struct Fresh(Box<dyn Memory>);

impl Fresh {
    pub fn new<T: DerefMut<Target = [u8]> + Send + Sync + 'static>(bytes: T, blank: fn(u32, u32) -> T) -> Self {
        Self(Box::new(Kept { bytes, blank }))
    }

    pub fn held(self) -> Held {
        Held(Arc::from(self.0))
    }
}

impl Deref for Fresh {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.0.read()
    }
}

impl DerefMut for Fresh {
    fn deref_mut(&mut self) -> &mut [u8] {
        self.0.write()
    }
}

#[derive(Clone)]
pub struct Held(Arc<dyn Memory>);

impl Held {
    pub fn blank(&self, width: u32, height: u32) -> Fresh {
        self.0.blank(width, height)
    }
}

impl Deref for Held {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.0.read()
    }
}

impl PartialEq for Held {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl fmt::Debug for Held {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, out)
    }
}
