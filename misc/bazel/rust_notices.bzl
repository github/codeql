"""Discover the third-party Rust crates linked into shipped binaries, without building them."""

load("@rules_cc//cc/common:cc_info.bzl", "CcInfo")
load("@rules_python//python:defs.bzl", "py_binary", "py_test")
load("@rules_rust//rust:rust_common.bzl", "CrateInfo")

def _display_label(label):
    # Repository-relative for this repository, so extras match both standalone and embedded builds.
    if label.repo_name == Label("//:BUILD.bazel").repo_name:
        return "//%s:%s" % (label.package, label.name)
    return str(label)

_InventoryInfo = provider(fields = ["crates", "files", "native", "has_rust"])

# Attributes leading from packaging rules to the shipped binaries, and from there to linked code.
# Not followed: proc_macro_deps (compile-time only) and data/tools.
_PACKAGING_ATTRS = ["src", "srcs", "exes", "dep", "target", "actual"]
_LINK_ATTRS = ["deps", "link_deps"]
_LICENSE_PREFIXES = ("LICEN", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE")

def _crate_name(target, ctx):
    for tag in ctx.rule.attr.tags:
        if tag.startswith("crate-name="):
            return tag.removeprefix("crate-name=")
    return target[CrateInfo].name

def _third_party_crate(target, ctx):
    """Describe a crate vendored by crate_universe, which tags them `cargo-bazel`."""
    cargo_toml = [file for file in ctx.rule.files.compile_data if file.basename == "Cargo.toml"]
    if not cargo_toml:
        fail("%s: cannot find the Cargo.toml of a vendored crate" % target.label)
    root = sorted([file.dirname for file in cargo_toml], key = len)[0]
    license_files = [
        file
        for file in ctx.rule.files.compile_data
        if file.dirname == root and file.basename.upper().startswith(_LICENSE_PREFIXES)
    ]
    manifest = [file for file in cargo_toml if file.dirname == root][0]
    return json.encode({
        "name": _crate_name(target, ctx),
        "version": ctx.rule.attr.version,
        "cargo_toml": manifest.path,
        "license_files": sorted([file.path for file in license_files]),
    }), [manifest] + license_files

def _inventory_aspect_impl(target, ctx):
    if ctx.rule.kind == "cargo_build_script":
        # Build scripts run at build time; their linker output belongs to the crate itself.
        return [_InventoryInfo(crates = depset(), files = depset(), native = depset(), has_rust = False)]
    crates = []
    files = []
    native = []
    has_rust = CrateInfo in target
    if has_rust and target[CrateInfo].type == "proc-macro":
        return [_InventoryInfo(crates = depset(), files = depset(), native = depset(), has_rust = False)]
    if has_rust and "cargo-bazel" in ctx.rule.attr.tags:
        crate, crate_files = _third_party_crate(target, ctx)
        crates.append(crate)
        files.extend(crate_files)
    attrs = _PACKAGING_ATTRS + (_LINK_ATTRS if has_rust else [])
    transitive = []
    for attr_name in attrs:
        value = getattr(ctx.rule.attr, attr_name, [])
        if type(value) != "list":
            value = [value]
        for dep in value:
            if type(dep) != "Target":
                continue
            if attr_name in _LINK_ATTRS and CrateInfo not in dep and CcInfo in dep:
                # Native code linked into a Rust binary needs its own attribution review.
                native.append(_display_label(dep.label))
            elif _InventoryInfo in dep:
                transitive.append(dep[_InventoryInfo])
    return [_InventoryInfo(
        crates = depset(crates, transitive = [dep.crates for dep in transitive]),
        files = depset(files, transitive = [dep.files for dep in transitive]),
        native = depset(native, transitive = [dep.native for dep in transitive]),
        has_rust = has_rust or any([dep.has_rust for dep in transitive]),
    )]

_inventory_aspect = aspect(
    implementation = _inventory_aspect_impl,
    attr_aspects = _PACKAGING_ATTRS + _LINK_ATTRS,
)

# Platform and legacy `--cpu` value per shipped platform. `universal_binary` re-splits macOS
# builds into host-derived platforms when the cpu starts with "darwin"; avoiding that prefix keeps
# the inventory host-independent, and both macOS architectures are listed here anyway.
_PLATFORMS = {
    "linux_x86_64": "k8",
    "linux_arm64": "aarch64",
    "macos_x86_64": "macos_x86_64",
    "macos_arm64": "macos_arm64",
    "windows_x86_64": "x64_windows",
}

def _platforms_impl(_settings, _attr):
    return {
        name: {
            "//command_line_option:platforms": [str(Label("//misc/notices:" + name))],
            "//command_line_option:cpu": cpu,
        }
        for name, cpu in _PLATFORMS.items()
    }

_platforms = transition(
    implementation = _platforms_impl,
    inputs = [],
    outputs = ["//command_line_option:platforms", "//command_line_option:cpu"],
)

def _rust_inventory_impl(ctx):
    inventories = [
        dep[_InventoryInfo]
        for deps in ctx.split_attr.components.values()
        for dep in deps
    ]
    if not any([inventory.has_rust for inventory in inventories]):
        fail("No shipped Rust code found in %s" % ctx.attr.components)
    toolchain = ctx.toolchains["@rules_rust//rust:toolchain_type"]
    manifest = ctx.actions.declare_file(ctx.label.name + ".manifest.json")
    ctx.actions.write(manifest, json.encode_indent({
        "crates": sorted([
            json.decode(crate)
            for crate in depset(transitive = [inventory.crates for inventory in inventories]).to_list()
        ], key = lambda crate: (crate["name"], crate["version"])),
        "native": sorted(depset(transitive = [inventory.native for inventory in inventories]).to_list()),
        "rust_version": toolchain.version,
    }) + "\n")
    output = ctx.actions.declare_file(ctx.label.name + ".json")
    ctx.actions.run(
        executable = ctx.executable._facts,
        arguments = [manifest.path, output.path],
        inputs = depset([manifest], transitive = [inventory.files for inventory in inventories]),
        outputs = [output],
        mnemonic = "RustNoticeFacts",
        progress_message = "Collecting Rust license facts for %{label}",
    )
    return [DefaultInfo(files = depset([output]))]

rust_notice_inventory = rule(
    implementation = _rust_inventory_impl,
    doc = "JSON license facts for the third-party crates and native code linked into `components`.",
    attrs = {
        "components": attr.label_list(
            mandatory = True,
            cfg = _platforms,
            aspects = [_inventory_aspect],
        ),
        "_allowlist_function_transition": attr.label(
            default = "@bazel_tools//tools/allowlists/function_transition_allowlist",
        ),
        "_facts": attr.label(
            default = "//misc/notices:cargo_facts",
            executable = True,
            cfg = "exec",
        ),
    },
    toolchains = ["@rules_rust//rust:toolchain_type"],
)

def rust_notices(name = "notices", components = [], extras = None):
    """Generates and checks the `NOTICES` of a pack shipping Rust binaries.

    Declares:
    * `<name>-inventory`: license facts for the crates linked into `components`;
    * `<name>-generate`: `bazel run` it to update the checked-in `NOTICES`;
    * `<name>-test`: fails when `NOTICES` is stale or a dependency's license needs review;
    * `checked-notices`: `NOTICES` once checked, to be packaged instead of the source file.

    `extras` is an optional JSON file of reviewed attributions for code not managed by Cargo, such
    as vendored sources. Entries list native libraries reported by the inventory under `covers`.
    """
    inventory = name + "-inventory"
    rust_notice_inventory(name = inventory, components = components)
    data = ["NOTICES", ":" + inventory] + ([extras] if extras else [])
    args = [
        "--inventory=$(location :%s)" % inventory,
        "--checked-in=$(location :NOTICES)",
        "--workspace-path=%s/NOTICES" % native.package_name(),
    ] + (["--extras=$(location %s)" % extras] if extras else [])
    generator = Label("//misc/notices:cargo_notices")
    py_binary(
        name = name + "-generate",
        srcs = [Label("//misc/notices:cargo_notices.py")],
        main = Label("//misc/notices:cargo_notices.py"),
        args = args + ["--write"],
        data = data,
        deps = [generator],
    )
    py_test(
        name = name + "-test",
        size = "small",
        srcs = [Label("//misc/notices:cargo_notices.py")],
        main = Label("//misc/notices:cargo_notices.py"),
        args = args,
        data = data,
        deps = [generator],
    )
    native.genrule(
        name = "checked-notices",
        srcs = data,
        outs = ["checked/NOTICES"],
        cmd = " ".join([
            "$(execpath %s)" % generator,
            "--inventory=$(location :%s)" % inventory,
            "--checked-in=$(location :NOTICES)",
            "--workspace-path=%s/NOTICES" % native.package_name(),
            "--output=$@",
        ] + (["--extras=$(location %s)" % extras] if extras else [])),
        tools = [generator],
        visibility = ["//visibility:public"],
    )
