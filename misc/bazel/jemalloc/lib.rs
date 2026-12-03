//! `GlobalAlloc` over the `_rjem_`-prefixed jemalloc, as in `tikv-jemallocator`.

use std::alloc::{GlobalAlloc, Layout};
use std::ffi::{c_int, c_void};

unsafe extern "C" {
    #[link_name = "_rjem_malloc"]
    pub fn malloc(size: usize) -> *mut c_void;
    #[link_name = "_rjem_calloc"]
    pub fn calloc(count: usize, size: usize) -> *mut c_void;
    #[link_name = "_rjem_realloc"]
    pub fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    #[link_name = "_rjem_free"]
    pub fn free(ptr: *mut c_void);
    #[link_name = "_rjem_mallocx"]
    fn mallocx(size: usize, flags: c_int) -> *mut c_void;
    #[link_name = "_rjem_rallocx"]
    fn rallocx(ptr: *mut c_void, size: usize, flags: c_int) -> *mut c_void;
    #[link_name = "_rjem_sdallocx"]
    fn sdallocx(ptr: *mut c_void, size: usize, flags: c_int);
}

// Alignment guaranteed by plain `malloc` on the supported 64-bit targets.
const MIN_ALIGN: usize = 16;
const MALLOCX_ZERO: c_int = 0x40;

/// `MALLOCX_LG_ALIGN` flags, or 0 if plain `malloc` already satisfies the alignment.
#[inline]
fn flags(align: usize, size: usize) -> c_int {
    if align <= MIN_ALIGN && align <= size {
        0
    } else {
        align.trailing_zeros() as c_int
    }
}

pub struct Jemalloc;

// `#[inline]` also places the `_rjem_*` references in the binary's own objects, which rules_rust links ahead of the
// jemalloc archive.

// SAFETY: jemalloc honours the requested size and alignment, and `dealloc`/`realloc` get the original layout.
unsafe impl GlobalAlloc for Jemalloc {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        match flags(layout.align(), layout.size()) {
            0 => unsafe { malloc(layout.size()) }.cast(),
            f => unsafe { mallocx(layout.size(), f) }.cast(),
        }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        match flags(layout.align(), layout.size()) {
            0 => unsafe { calloc(1, layout.size()) }.cast(),
            f => unsafe { mallocx(layout.size(), f | MALLOCX_ZERO) }.cast(),
        }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { sdallocx(ptr.cast(), layout.size(), flags(layout.align(), layout.size())) }
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        match flags(layout.align(), new_size) {
            0 => unsafe { realloc(ptr.cast(), new_size) }.cast(),
            f => unsafe { rallocx(ptr.cast(), new_size, f) }.cast(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn realloc_keeps_alignment_when_shrinking() {
        let layout = Layout::from_size_align(32, 16).unwrap();
        let ptrs: Vec<_> = (0..=255u8).cycle().take(1000)
            .map(|i| unsafe {
                let p = Jemalloc.alloc(layout);
                p.write_bytes(i, layout.size());
                let p = Jemalloc.realloc(p, layout, 8);
                assert_eq!(p as usize % layout.align(), 0, "misaligned after shrink");
                assert!(std::slice::from_raw_parts(p, 8).iter().all(|&b| b == i));
                p
            })
            .collect();
        let shrunk = Layout::from_size_align(8, 16).unwrap();
        for p in ptrs {
            unsafe { Jemalloc.dealloc(p, shrunk) };
        }
    }
}
