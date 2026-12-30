load("@rules_rust//rust:defs.bzl", "rust_binary")
load("@semmle_code//buildutils-internal:glibc_symbols_check.bzl", "glibc_symbols_check")
load("@semmle_code//buildutils-internal:lipo.bzl", "universal_binary")

def codeql_rust_binary(
        name,
        target_compatible_with = None,
        visibility = None,
        symbols_test = True,
        jemalloc = False,
        **kwargs):
    """
    `jemalloc` adds a `codeql_jemalloc` dependency and sets `--cfg=codeql_jemalloc`, under which the crate must use
    `codeql_jemalloc::Jemalloc` as `#[global_allocator]`. Cargo builds keep the system allocator.
    """
    rust_label_name = "single_arch/" + name
    universal_binary(
        name = name,
        dep = ":" + rust_label_name,
        target_compatible_with = target_compatible_with,
        visibility = visibility,
    )
    if jemalloc:
        kwargs["rustc_flags"] = kwargs.get("rustc_flags", []) + ["--cfg=codeql_jemalloc"]
        kwargs["deps"] = kwargs.get("deps", []) + [Label("//misc/bazel/jemalloc")]
        kwargs["allocator_libraries"] = Label("//misc/bazel/jemalloc:allocator_libraries")
    rust_binary(
        name = rust_label_name,
        **kwargs,
    )
    if symbols_test:
        glibc_symbols_check(name = name + "symbols-test", binary = name)
