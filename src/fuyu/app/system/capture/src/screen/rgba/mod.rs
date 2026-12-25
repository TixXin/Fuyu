#[cfg(target_os = "macos")]
mod mac;

use std::{
    fmt,
    ops::{Deref, DerefMut},
};

#[cfg(target_os = "macos")]
use mac::{Memory, blank, held};

#[cfg(not(target_os = "macos"))]
type Memory = Vec<u8>;

#[cfg(not(target_os = "macos"))]
fn blank(length: usize) -> Memory {
    vec![0; length]
}

#[cfg(not(target_os = "macos"))]
fn held(bytes: Vec<u8>) -> Memory {
    bytes
}

pub struct Rgba(Memory);

impl Rgba {
    pub fn blank(length: usize) -> Self {
        Self(blank(length))
    }
}

impl From<Vec<u8>> for Rgba {
    fn from(bytes: Vec<u8>) -> Self {
        Self(held(bytes))
    }
}

impl Deref for Rgba {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl DerefMut for Rgba {
    fn deref_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
}

impl AsRef<[u8]> for Rgba {
    fn as_ref(&self) -> &[u8] {
        self
    }
}

impl Clone for Rgba {
    fn clone(&self) -> Self {
        let mut copy = Self::blank(self.len());
        copy.copy_from_slice(self);
        copy
    }
}

impl fmt::Debug for Rgba {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, out)
    }
}

impl<T: AsRef<[u8]> + ?Sized> PartialEq<T> for Rgba {
    fn eq(&self, other: &T) -> bool {
        **self == *other.as_ref()
    }
}

impl Eq for Rgba {}

#[cfg(test)]
mod tests;
