use std::{
    ops::{Deref, DerefMut},
    ptr::NonNull,
};

pub(crate) struct PageBuffer {
    start: NonNull<u8>,
    len: usize,
}

unsafe impl Send for PageBuffer {}
unsafe impl Sync for PageBuffer {}

impl PageBuffer {
    pub(crate) fn zeroed(len: usize) -> Option<Self> {
        if len == 0 {
            return Some(Self::default());
        }
        let mapped = unsafe { libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_ANON | libc::MAP_PRIVATE, -1, 0) };
        if mapped == libc::MAP_FAILED {
            return None;
        }
        NonNull::new(mapped.cast()).map(|start| Self { start, len })
    }
}

impl Default for PageBuffer {
    fn default() -> Self {
        Self { start: NonNull::dangling(), len: 0 }
    }
}

impl Deref for PageBuffer {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.start.as_ptr(), self.len) }
    }
}

impl DerefMut for PageBuffer {
    fn deref_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.start.as_ptr(), self.len) }
    }
}

impl Drop for PageBuffer {
    fn drop(&mut self) {
        if self.len > 0 {
            unsafe { libc::munmap(self.start.as_ptr().cast(), self.len) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PageBuffer;
    use crate::macos::private_memory::private_bytes;

    #[test]
    fn dropping_a_screen_sized_buffer_gives_its_memory_back_at_once() {
        const SIZE: usize = 256 << 20;
        let footprint = || private_bytes(std::process::id()).expect("footprint");
        let mut held = PageBuffer::zeroed(SIZE).expect("mapped");
        assert!(held.iter().step_by(4096).all(|byte| *byte == 0));
        std::hint::black_box(&mut held).fill(7);
        let before = footprint();
        drop(held);
        let after = footprint();
        assert!(after + (SIZE as u64) / 2 < before, "{before} -> {after}");
    }

    #[test]
    fn an_empty_buffer_is_an_empty_slice() {
        assert!(PageBuffer::zeroed(0).is_some_and(|buffer| buffer.is_empty()));
        assert!(PageBuffer::default().is_empty());
    }
}
