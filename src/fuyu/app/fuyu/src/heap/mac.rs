use std::{
    alloc::{GlobalAlloc, Layout, System},
    ptr::null_mut,
};

const LARGE: usize = 1024 * 1024;
const PAGE: usize = 4096;
const TAG: i32 = 240 << 24;

pub struct Heap;

fn is_large(size: usize, align: usize) -> bool {
    size >= LARGE && align <= PAGE
}

fn pages(size: usize) -> *mut u8 {
    let access = libc::PROT_READ | libc::PROT_WRITE;
    let made = unsafe { libc::mmap(null_mut(), size, access, libc::MAP_PRIVATE | libc::MAP_ANON, TAG, 0) };
    if made == libc::MAP_FAILED { null_mut() } else { made.cast() }
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if is_large(layout.size(), layout.align()) { pages(layout.size()) } else { unsafe { System.alloc(layout) } }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if is_large(layout.size(), layout.align()) { pages(layout.size()) } else { unsafe { System.alloc_zeroed(layout) } }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        if is_large(layout.size(), layout.align()) {
            unsafe { libc::munmap(at.cast(), layout.size()) };
        } else {
            unsafe { System.dealloc(at, layout) };
        }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if !is_large(layout.size(), layout.align()) && !is_large(size, layout.align()) {
            return unsafe { System.realloc(at, layout, size) };
        }
        let made = unsafe { self.alloc(Layout::from_size_align_unchecked(size, layout.align())) };
        if !made.is_null() {
            unsafe {
                made.copy_from_nonoverlapping(at, layout.size().min(size));
                self.dealloc(at, layout);
            }
        }
        made
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resident(at: *mut u8) -> bool {
        let mut seen = 0;
        unsafe { libc::mincore(at.cast(), 1, &raw mut seen) == 0 && i32::from(seen) & libc::MINCORE_INCORE != 0 }
    }

    #[test]
    fn a_vec_keeps_its_contents_while_it_grows_and_shrinks_across_the_line() {
        let kept = |vec: &Vec<u8>, len: usize| vec.len() == len && vec.iter().enumerate().all(|(at, byte)| *byte == (at % 251) as u8);
        let mut vec: Vec<u8> = Vec::new();
        for at in 0..3 * LARGE + 7 {
            vec.push((at % 251) as u8);
        }
        assert!(kept(&vec, 3 * LARGE + 7));
        vec.truncate(LARGE + 1);
        vec.shrink_to_fit();
        assert!(kept(&vec, LARGE + 1));
        vec.truncate(1_000);
        vec.shrink_to_fit();
        assert!(kept(&vec, 1_000));
        assert!(vec![0_u8; 2 * LARGE].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn a_large_block_goes_back_to_the_system_at_once() {
        let layout = Layout::from_size_align(8 * LARGE, 8).unwrap();
        unsafe {
            let at = Heap.alloc(layout);
            at.write_bytes(1, layout.size());
            assert!(resident(at));
            Heap.dealloc(at, layout);
            assert!(!resident(at));
        }
    }
}
