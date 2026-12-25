//! `GlobalAlloc` over the `_rjem_`-prefixed jemalloc, as in `tikv-jemallocator`.

use std::alloc::{GlobalAlloc, Layout};
use std::ffi::{c_int, c_void};

unsafe extern "C" {
    #[link_name = "_rjem_malloc"]
    fn je_malloc(size: usize) -> *mut c_void;
    #[link_name = "_rjem_calloc"]
    fn je_calloc(count: usize, size: usize) -> *mut c_void;
    #[link_name = "_rjem_realloc"]
    fn je_realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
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

// C allocation functions for C libraries (`tree_sitter::set_allocator`). Like tree-sitter's defaults, they abort
// rather than return null when out of memory.

fn check(ptr: *mut c_void, count: usize) -> *mut c_void {
    if ptr.is_null() && count > 0 {
        eprintln!("jemalloc failed to allocate");
        std::process::abort();
    }
    ptr
}

/// # Safety
/// As C `malloc`.
pub unsafe extern "C" fn malloc(size: usize) -> *mut c_void {
    check(unsafe { je_malloc(size) }, size)
}

/// # Safety
/// As C `calloc`.
pub unsafe extern "C" fn calloc(count: usize, size: usize) -> *mut c_void {
    check(unsafe { je_calloc(count, size) }, count)
}

/// # Safety
/// As C `realloc`.
pub unsafe extern "C" fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void {
    check(unsafe { je_realloc(ptr, size) }, size)
}

pub struct Jemalloc;

// `#[inline]` also places the `_rjem_*` references in the binary's own objects, which rules_rust links ahead of the
// jemalloc archive.

// SAFETY: jemalloc honours the requested size and alignment, and `dealloc`/`realloc` get the original layout.
unsafe impl GlobalAlloc for Jemalloc {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        match flags(layout.align(), layout.size()) {
            0 => unsafe { je_malloc(layout.size()) }.cast(),
            f => unsafe { mallocx(layout.size(), f) }.cast(),
        }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        match flags(layout.align(), layout.size()) {
            0 => unsafe { je_calloc(1, layout.size()) }.cast(),
            f => unsafe { mallocx(layout.size(), f | MALLOCX_ZERO) }.cast(),
        }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe {
            sdallocx(
                ptr.cast(),
                layout.size(),
                flags(layout.align(), layout.size()),
            )
        }
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        match flags(layout.align(), new_size) {
            0 => unsafe { je_realloc(ptr.cast(), new_size) }.cast(),
            f => unsafe { rallocx(ptr.cast(), new_size, f) }.cast(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Allocates many live blocks of `layout`, checking alignment, zeroing and contents through a realloc to `new_size`.
    fn roundtrip(layout: Layout, new_size: usize) {
        let new_layout = Layout::from_size_align(new_size, layout.align()).unwrap();
        let kept = layout.size().min(new_size);
        let ptrs: Vec<_> = (0..1000)
            .map(|i| unsafe {
                let p = if i % 2 == 0 {
                    Jemalloc.alloc(layout)
                } else {
                    let p = Jemalloc.alloc_zeroed(layout);
                    assert!(
                        std::slice::from_raw_parts(p, layout.size())
                            .iter()
                            .all(|&b| b == 0)
                    );
                    p
                };
                assert_eq!(p as usize % layout.align(), 0, "misaligned {layout:?}");
                p.write_bytes(i as u8, layout.size());
                let p = Jemalloc.realloc(p, layout, new_size);
                assert_eq!(
                    p as usize % layout.align(),
                    0,
                    "misaligned {layout:?} -> {new_size}"
                );
                assert!(
                    std::slice::from_raw_parts(p, kept)
                        .iter()
                        .all(|&b| b == i as u8)
                );
                p
            })
            .collect();
        for p in ptrs {
            unsafe { Jemalloc.dealloc(p, new_layout) };
        }
    }

    #[test]
    fn ordinary_layouts() {
        roundtrip(Layout::from_size_align(24, 8).unwrap(), 100);
        roundtrip(Layout::from_size_align(100, 8).unwrap(), 24);
    }

    #[test]
    fn realloc_keeps_alignment_when_shrinking() {
        roundtrip(Layout::from_size_align(32, 16).unwrap(), 8);
    }

    #[test]
    fn over_aligned_layouts() {
        roundtrip(Layout::from_size_align(8, 64).unwrap(), 200);
        roundtrip(Layout::from_size_align(5000, 4096).unwrap(), 16);
    }

    #[test]
    fn c_functions() {
        unsafe {
            let p = calloc(10, 10).cast::<u8>();
            assert!(std::slice::from_raw_parts(p, 100).iter().all(|&b| b == 0));
            let p = realloc(p.cast(), 1000);
            free(p);
            free(malloc(10));
        }
    }

    // Run by `c_functions_abort_on_oom` in a child process.
    #[test]
    fn oom_child() {
        let Ok(f) = std::env::var("CODEQL_JEMALLOC_OOM") else {
            return;
        };
        let p = unsafe {
            match f.as_str() {
                "malloc" => malloc(usize::MAX),
                "calloc" => calloc(usize::MAX, 2),
                "realloc" => realloc(malloc(8), usize::MAX),
                _ => unreachable!(),
            }
        };
        println!("returned {p:?}");
    }

    #[test]
    fn c_functions_abort_on_oom() {
        for f in ["malloc", "calloc", "realloc"] {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tests::oom_child",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env("CODEQL_JEMALLOC_OOM", f)
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success(), "{f} returned instead of aborting");
            assert!(
                stderr.contains("jemalloc failed to allocate"),
                "{f}: {stderr}"
            );
        }
    }
}
