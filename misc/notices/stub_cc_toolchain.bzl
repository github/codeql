"""A C++ toolchain configuration for analysis-only notice inventories; it cannot build anything."""

load("@rules_cc//cc/common:cc_common.bzl", "cc_common")
load("@rules_cc//cc/toolchains:cc_toolchain_config_info.bzl", "CcToolchainConfigInfo")

def _impl(ctx):
    return cc_common.create_cc_toolchain_config_info(
        ctx = ctx,
        toolchain_identifier = "notice-inventory-stub",
        compiler = "stub-clang",
        target_system_name = "local",
        target_cpu = "stub",
        target_libc = "stub",
        abi_version = "stub",
        abi_libc_version = "stub",
        tool_paths = [
            struct(name = tool, path = "/notice-inventory-stub/" + tool)
            for tool in ["ar", "cpp", "gcc", "ld", "nm", "objcopy", "objdump", "strip"]
        ],
    )

stub_cc_toolchain_config = rule(
    implementation = _impl,
    provides = [CcToolchainConfigInfo],
)
