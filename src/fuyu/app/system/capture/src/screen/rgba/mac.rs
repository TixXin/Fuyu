use std::{
    ops::{Deref, DerefMut},
    ptr::{self, NonNull},
    slice,
};

const WORTH_ITS_OWN_PAGES: usize = 1 << 20;

pub(super) struct Pages {
    start: NonNull<u8>,
    length: usize,
}

unsafe impl Send for Pages {}
unsafe impl Sync for Pages {}

impl Pages {
    pub fn blank(length: usize) -> Option<Self> {
        if length == 0 || isize::try_from(length).is_err() {
            return None;
        }
        let mapped = unsafe {
            libc::mmap(
                ptr::null_mut(),
                length,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_ANON | libc::MAP_PRIVATE,
                -1,
                0,
            )
        };
        if mapped == libc::MAP_FAILED {
            return None;
        }
        NonNull::new(mapped.cast()).map(|start| Self { start, length })
    }
}

impl Drop for Pages {
    fn drop(&mut self) {
        unsafe { libc::munmap(self.start.as_ptr().cast(), self.length) };
    }
}

pub(super) enum Memory {
    Heap(Vec<u8>),
    Pages(Pages),
}

pub(super) fn blank(length: usize) -> Memory {
    let pages = (length >= WORTH_ITS_OWN_PAGES).then(|| Pages::blank(length));
    match pages.flatten() {
        Some(pages) => Memory::Pages(pages),
        None => Memory::Heap(vec![0; length]),
    }
}

pub(super) fn held(bytes: Vec<u8>) -> Memory {
    Memory::Heap(bytes)
}

impl Deref for Memory {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Heap(bytes) => bytes,
            Self::Pages(pages) => unsafe {
                slice::from_raw_parts(pages.start.as_ptr(), pages.length)
            },
        }
    }
}

impl DerefMut for Memory {
    fn deref_mut(&mut self) -> &mut [u8] {
        match self {
            Self::Heap(bytes) => bytes,
            Self::Pages(pages) => unsafe {
                slice::from_raw_parts_mut(pages.start.as_ptr(), pages.length)
            },
        }
    }
}

#[cfg(test)]
#[path = "mac/tests.rs"]
mod tests;
