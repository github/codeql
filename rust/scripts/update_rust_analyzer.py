#!/usr/bin/env python3

import base64
import hashlib
import itertools
import json
import re
import shlex
import subprocess
import sys
import tomllib
import urllib.request
from datetime import date
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parents[2]
MODULE_BAZEL = REPO_ROOT / "MODULE.bazel"
RUST_EXTRACTOR_MANIFEST = REPO_ROOT / "rust/extractor/Cargo.toml"

# The files that mention the fixed Rust toolchain version
TOOLCHAIN_RS = REPO_ROOT / "rust/extractor/src/toolchain.rs"
INTEGRATION_TEST_CONFTEST = REPO_ROOT / "rust/ql/integration-tests/conftest.py"
QL_TEST_SETUP = REPO_ROOT / "rust/ql/test/setup.sh"


def print_step(number: int, description: str) -> None:
    print(f"\nStep {number}: {description}", flush=True)


def run(*command: str) -> None:
    print(f"+ {shlex.join(command)}", flush=True)
    subprocess.run(command, cwd=REPO_ROOT, check=True)


def run_codegen() -> None:
    try:
        run("bazel", "run", "//rust/codegen")
    except subprocess.CalledProcessError as error:
        print(
            "\nCodegen failed. Carry out the instructions from step 6 in rust/updating-rust-analyzer.md manually.",
            file=sys.stderr,
            flush=True,
        )
        raise SystemExit(error.returncode) from None


def get_min_rust_analyzer_version(manifest: str) -> str:
    """Get the minimum version of all ra_ap dependencies from `Cargo.toml`."""
    dependencies = tomllib.loads(manifest)["dependencies"]
    return min(
        (
            version
            for name, version in dependencies.items()
            if name.startswith("ra_ap_")
        ),
        key=lambda value: tuple(map(int, value.split("."))),
    )


def fetch(url: str) -> bytes:
    request = urllib.request.Request(
        url,
        headers={"User-Agent": "github/codeql rust-analyzer updater"},
    )
    with urllib.request.urlopen(request) as response:
        return response.read()


def get_rust_analyzer_crate_release_date(rust_analyzer_version: str) -> str:
    """Get the creation date of a rust-analyzer crate version."""
    crate_url = f"https://crates.io/api/v1/crates/ra_ap_syntax/{rust_analyzer_version}"
    crate = json.loads(fetch(crate_url))
    return crate["version"]["created_at"].split("T")[0]


def get_rust_analyzer_release_tag(rust_analyzer_version: str) -> str:
    """
    Get the latest rust-analyzer release tag in the git repository before or at
    the crate publication. The returned string has the format `YYYY-MM-DD.N`
    where the `.N` part is optional.

    Empirically, the rust-analyzer crates are published after the corresponding
    git tag. We hence look for the latest git tag that is before or at the crate
    publication date.
    """
    crate_release_date = get_rust_analyzer_crate_release_date(rust_analyzer_version)

    for page in itertools.count(1):
        tags_url = (
            "https://api.github.com/repos/rust-lang/rust-analyzer/tags"
            f"?per_page=100&page={page}"
        )
        tags = json.loads(fetch(tags_url))
        if not tags:
            raise RuntimeError(
                "could not find a rust-analyzer release tag published no later than "
                f"ra_ap_syntax {rust_analyzer_version}"
            )

        for tag in tags:
            name = tag["name"]
            match = re.fullmatch(r"(\d{4}-\d{2}-\d{2})(?:\.(\d+))?", name)
            if match and match[1] <= crate_release_date:
                return name


def get_rust_analyzer_source_integrity(release_tag: str) -> str:
    """Download and compute the integrity of a rust-analyzer source archive."""
    archive_url = (
        "https://github.com/rust-lang/rust-analyzer/archive/refs/tags/"
        f"{release_tag}.tar.gz"
    )
    archive = fetch(archive_url)
    return "sha256-" + base64.b64encode(hashlib.sha256(archive).digest()).decode()


def update_rust_analyzer_sources(
    rust_analyzer_release_tag: str, integrity: str
) -> None:
    """
    Update the rust-analyzer source archive used by the AST generator.

    Concretely, this updates `RUST_ANALYZER_SRC_TAG` and
    `RUST_ANALYZER_SRC_INTEGRITY` in the MODULE.bazel file.
    """

    module = MODULE_BAZEL.read_text()
    module, tag_replacements = re.subn(
        r'RUST_ANALYZER_SRC_TAG = "[^"]+"',
        f'RUST_ANALYZER_SRC_TAG = "{rust_analyzer_release_tag}"',
        module,
    )
    if tag_replacements != 1:
        raise RuntimeError("expected exactly one RUST_ANALYZER_SRC_TAG assignment")
    module, integrity_replacements = re.subn(
        r'RUST_ANALYZER_SRC_INTEGRITY = "[^"]+"',
        f'RUST_ANALYZER_SRC_INTEGRITY = "{integrity}"',
        module,
    )
    if integrity_replacements != 1:
        raise RuntimeError(
            "expected exactly one RUST_ANALYZER_SRC_INTEGRITY assignment"
        )
    MODULE_BAZEL.write_text(module)


def get_compatible_rust_toolchain(rust_analyzer_release_tag: str) -> str:
    """Get the latest Rust toolchain released no later than rust-analyzer."""
    # Keep the `YYYY-MM-DD` part of the release tag, stripping off the optional
    # incrementing suffix.
    rust_analyzer_release = rust_analyzer_release_tag[:10]

    # `manifests.txt` is a list of all toolchains. The one we're interested in looks like
    # ```
    # static.rust-lang.org/dist/YYYY-MM-DD/channel-rust-stable.toml
    # ```
    # where `YYYY-MM-DD` is no later than the rust-analyzer release date.
    manifests = (
        fetch("https://static.rust-lang.org/manifests.txt").decode().splitlines()
    )
    rust_manifest = next(
        manifest
        for manifest in reversed(manifests)
        if manifest.endswith("/channel-rust-stable.toml")
        and manifest.split("/")[2] <= rust_analyzer_release
    )
    manifest = tomllib.loads(fetch(f"https://{rust_manifest}").decode())
    # The version looks like `version = "0.99.0 (797e8a9bc 2026-08-05)"` - we only want the first part.
    return manifest["pkg"]["rust"]["version"].split()[0]


def update_fixed_rust_toolchain_versions(version: str) -> bool:
    """Update the fixed toolchain and return whether its version changed."""
    toolchain_rs = TOOLCHAIN_RS.read_text()
    prefix = 'const FIXED_RUST_TOOLCHAIN: &str = "'
    old_version = toolchain_rs.split(prefix, 1)[1].split('"', 1)[0]
    TOOLCHAIN_RS.write_text(
        toolchain_rs.replace(
            f'{prefix}{old_version}"',
            f'{prefix}{version}"',
        )
    )

    for test_setup in (INTEGRATION_TEST_CONFTEST, QL_TEST_SETUP):
        contents = test_setup.read_text()
        test_setup.write_text(
            contents.replace(
                f"rustup toolchain install {old_version} ",
                f"rustup toolchain install {version} ",
            )
        )
    return old_version != version


def add_change_note(
    rust_analyzer_version: str, rust_toolchain: str | None
) -> None:
    change_note = (
        REPO_ROOT
        / "rust/ql/lib/change-notes"
        / f"{date.today().isoformat()}-rust-analyzer-{rust_analyzer_version}.md"
    )
    contents = (
        "---\ncategory: minorAnalysis\n---\n"
        "* The Rust extractor has been upgraded to use "
        f"`rust-analyzer` version {rust_analyzer_version}.\n"
    )
    if rust_toolchain is not None:
        contents += f"  This brings support for Rust {rust_toolchain}.\n"
    change_note.write_text(contents)


def align_rust_analyzer_versions(manifest: str) -> tuple[str, bool]:
    """Align ra_ap dependency versions in a Cargo manifest.

    rust-analyzer crates may be published gradually, so this selects the newest
    version that is available for every ra_ap dependency.
    """
    dependencies = {
        name: version
        for name, version in tomllib.loads(manifest)["dependencies"].items()
        if name.startswith("ra_ap_")
    }
    if len(set(dependencies.values())) == 1:
        # All the `ra_ap_` dependencies agree
        return manifest, False

    version = get_min_rust_analyzer_version(manifest)

    for name, old_version in dependencies.items():
        manifest = manifest.replace(
            f'{name} = "{old_version}"',
            f'{name} = "{version}"',
        )
    return manifest, True


def commit_all(title: str) -> None:
    run("git", "add", "--all")
    run("git", "commit", "--no-verify", "--allow-empty", "-m", title)


def main() -> None:
    status = subprocess.run(
        ["git", "status", "--porcelain"],
        cwd=REPO_ROOT,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    if status:
        raise RuntimeError("the working tree must be clean")

    print_step(1, "Update rust-analyzer dependencies")
    manifest = RUST_EXTRACTOR_MANIFEST.read_text()
    old_rust_analyzer_version = get_min_rust_analyzer_version(manifest)
    dependencies = tomllib.loads(manifest)["dependencies"]
    # `cargo upgrade` updates dependencies across the entire workspace, we pass
    # it the `ra_ap_` dependencies explicitly to update only those.
    packages = [
        argument
        for name in dependencies
        if name.startswith("ra_ap_")
        for argument in ("--package", name)
    ]
    # The rust-analyzer update we want is not compatible and cargo-edit's
    # compatible upgrade pass also considers unrelated Git dependencies.
    run(
        "cargo",
        "upgrade",
        "--compatible",
        "ignore",
        "--incompatible",
        "--pinned",
        *packages,
    )
    # Re-read the (potentially) changed manifest
    manifest = RUST_EXTRACTOR_MANIFEST.read_text()
    new_rust_analyzer_version = get_min_rust_analyzer_version(manifest)
    if new_rust_analyzer_version == old_rust_analyzer_version:
        run("git", "restore", ".")
        print("No new rust-analyzer version available.")
        return

    rust_analyzer_release_tag = get_rust_analyzer_release_tag(new_rust_analyzer_version)
    rust_analyzer_source_integrity = get_rust_analyzer_source_integrity(
        rust_analyzer_release_tag
    )

    aligned_manifest, manifest_changed = align_rust_analyzer_versions(manifest)
    if manifest_changed:
        RUST_EXTRACTOR_MANIFEST.write_text(aligned_manifest)
        run("cargo", "update", "--package", "codeql-rust")
    commit_all("Rust: Upgrade rust-analyzer dependencies")

    print_step(2, "Update the rust-analyzer sources used by the AST generator")
    update_rust_analyzer_sources(
        rust_analyzer_release_tag, rust_analyzer_source_integrity
    )
    commit_all("Rust: Update rust-analyzer sources")

    print_step(3, "Update the fixed Rust toolchain used by the extractor")
    rust_toolchain = get_compatible_rust_toolchain(rust_analyzer_release_tag)
    rust_toolchain_changed = update_fixed_rust_toolchain_versions(rust_toolchain)
    commit_all("Rust: Update fixed toolchain")

    print_step(4, "Add a change note")
    add_change_note(
        new_rust_analyzer_version,
        rust_toolchain if rust_toolchain_changed else None,
    )
    commit_all("Rust: Add change note for rust-analyzer update")

    print_step(5, "Regenerate vendored bazel files")
    run("misc/bazel/3rdparty/update_rust_workspace_deps.sh")
    commit_all("Bazel: Regenerate vendored cargo dependencies")

    print_step(6, "Run codegen")
    run_codegen()
    commit_all("Rust: Run codegen")

    print_step(7, "Try compiling")
    run("bazel", "run", "//rust:install")


if __name__ == "__main__":
    main()
