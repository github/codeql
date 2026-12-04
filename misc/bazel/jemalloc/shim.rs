// The only allocator shim symbol not provided by `std` or by `#[global_allocator]` itself.
#![no_std]
#![allow(internal_features)]
#![feature(rustc_attrs)]

#[rustc_std_internal_symbol]
fn __rust_no_alloc_shim_is_unstable_v2() {}
