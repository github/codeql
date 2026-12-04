"""Discover shipped Go packages without building the binaries or their tools."""

load("@rules_go//go:def.bzl", "GoArchive")

_InventoryInfo = provider(fields = ["packages", "sources"])

def _source_path(file):
    path = file.short_path
    return "/".join(path.split("/")[2:]) if path.startswith("../") else path

def _inventory_aspect_impl(target, ctx):
    packages = []
    sources = []
    if GoArchive in target:
        if target[GoArchive].cgo_deps.to_list():
            fail("Review native dependencies of %s before adding them to the Go notices inventory" % target.label)
        packages = [archive.importpath for archive in target[GoArchive].transitive.to_list()]
    transitive = []
    if ctx.rule != None:
        # GoArchive already describes the linked Go dependencies. Do not follow
        # tools or Java compile-only deps (the tokenizer's API stubs).
        for attr_name in ["src", "srcs", "target", "actual"]:
            value = getattr(ctx.rule.attr, attr_name, [])
            if type(value) != "list":
                value = [value]
            transitive.extend([dep[_InventoryInfo] for dep in value if _InventoryInfo in dep])
            if attr_name == "srcs":
                sources.extend([
                    _source_path(file)
                    for dep in value
                    for file in dep.files.to_list()
                    if file.extension == "java"
                ])
    return [_InventoryInfo(
        packages = depset(packages, transitive = [dep.packages for dep in transitive]),
        sources = depset(sources, transitive = [dep.sources for dep in transitive]),
    )]

_inventory_aspect = aspect(
    implementation = _inventory_aspect_impl,
    attr_aspects = ["src", "srcs", "target", "actual"],
)

_PLATFORMS = [
    Label("@rules_go//go/toolchain:linux_amd64"),
    Label("@rules_go//go/toolchain:linux_arm64"),
    Label("@rules_go//go/toolchain:darwin_amd64"),
    Label("@rules_go//go/toolchain:darwin_arm64"),
    Label("@rules_go//go/toolchain:windows_amd64"),
]

def _platforms_impl(_settings, _attr):
    return {
        str(index): {"//command_line_option:platforms": [str(platform)]}
        for index, platform in enumerate(_PLATFORMS)
    }

_platforms = transition(
    implementation = _platforms_impl,
    inputs = [],
    outputs = ["//command_line_option:platforms"],
)

def _go_inventory_impl(ctx):
    inventories = [
        dep[_InventoryInfo]
        for deps in ctx.split_attr.components.values()
        for dep in deps
    ]
    output = ctx.actions.declare_file(ctx.label.name + ".json")
    ctx.actions.write(output, json.encode_indent({
        "packages": sorted(depset(transitive = [dep.packages for dep in inventories]).to_list()),
        "sources": sorted(depset(transitive = [dep.sources for dep in inventories]).to_list()),
        "go_version": ctx.toolchains["@rules_go//go:toolchain"].sdk.version,
    }) + "\n")
    return [DefaultInfo(files = depset([output]))]

go_notice_inventory = rule(
    implementation = _go_inventory_impl,
    attrs = {
        "components": attr.label_list(
            mandatory = True,
            cfg = _platforms,
            aspects = [_inventory_aspect],
        ),
        "_allowlist_function_transition": attr.label(
            default = "@bazel_tools//tools/allowlists/function_transition_allowlist",
        ),
    },
    toolchains = ["@rules_go//go:toolchain"],
)
