#!/usr/bin/env python3
"""Select root-workspace packages affected by a PR or push, then run Rust checks.

When changing this script, run its tests with:
    python3 -m unittest discover -s misc/scripts/rust-checks
"""

import argparse
import json
import posixpath
import subprocess
import tomllib
from pathlib import Path


# Changes to any of these select every package.
GLOBAL_INPUTS = (
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "clippy.toml",
    ".clippy.toml",
    "rustfmt.toml",
    ".rustfmt.toml",
    ".cargo/",
    ".github/workflows/rust-checks.yml",
    "misc/scripts/rust-checks/",
)

# Inputs read by build scripts outside their package's directory.
EXTERNAL_INPUTS = {
    "python/extractor/tsg-python/tsp/src/": "python/extractor/yeast-python",
    "misc/bazel/": "rust/ast-generator",
    "MODULE.bazel": "rust/ast-generator",
    ".bazelrc": "rust/ast-generator",
    ".bazelversion": "rust/ast-generator",
}

# We skip running tests for:
# - The unified extractor and swift-syntax-rs: the tests link the swift-syntax
#   parser, which needs a Swift toolchain that this workflow does not install.
# - The ast-generator: its only test comes from the injected rust-analyzer
#   sources. They make no sense to run and expect the rust-analyzer repository
#   layout.
UNTESTED_PACKAGES = {"codeql-extractor-unified", "swift-syntax-rs", "ast-generator"}


# Read workspace packages and map each package to its path dependents.
def workspace(root):
    manifest = tomllib.loads((root / "Cargo.toml").read_text())
    packages = {}
    for member in manifest["workspace"]["members"]:
        packages[member] = tomllib.loads((root / member / "Cargo.toml").read_text())

    dependents = {member: set() for member in packages}
    for member, package in packages.items():
        tables = [package, *package.get("target", {}).values()]
        for table in tables:
            for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
                for alias, dependency in table.get(kind, {}).items():
                    if not isinstance(dependency, dict):
                        continue
                    relative_to = member
                    if dependency.get("workspace"):
                        dependency = manifest["workspace"]["dependencies"][alias]
                        relative_to = ""
                    if isinstance(dependency, dict) and "path" in dependency:
                        path = posixpath.normpath(
                            posixpath.join(relative_to, dependency["path"])
                        )
                        if path in dependents:
                            dependents[path].add(member)
                        else:
                            raise ValueError(f"Path dependency outside workspace: {path}")
    return packages, dependents


# Select changed packages and their transitive dependents.
def select(root, changed):
    packages, dependents = workspace(root)
    owners = {**{member + "/": member for member in packages}, **EXTERNAL_INPUTS}
    # Longest first, so a nested member owns its files, not its containing package.
    prefixes = sorted(owners, key=len, reverse=True)
    affected = set()
    for path in changed:
        if path.startswith(GLOBAL_INPUTS):
            return sorted(package["package"]["name"] for package in packages.values())
        for prefix in prefixes:
            if path.startswith(prefix):
                affected.add(owners[prefix])
                break

    pending = list(affected)
    while pending:
        for member in dependents[pending.pop()] - affected:
            affected.add(member)
            pending.append(member)
    return sorted(packages[member]["package"]["name"] for member in affected)


# List files changed since the PR base or push's before revision.
def changed_files(root, base):
    if base in ("0" * 40, "0" * 64):
        # A newly created branch has no previous tree, so select everything.
        return ["Cargo.toml"]
    if subprocess.run(
        ["git", "cat-file", "-e", base + "^{commit}"],
        cwd=root,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    ).returncode:
        # A force-push may leave the event's previous commit unavailable locally.
        return ["Cargo.toml"]
    return subprocess.check_output(
        ["git", "diff", "--name-only", "--no-renames", "-z", base, "HEAD"],
        cwd=root,
    ).decode().split("\0")


# Run Clippy on the selected packages and return its exit code.
def lint(packages):
    args = ["cargo", "clippy", "--locked", "--all-targets", "--no-deps"]
    for package in packages:
        args.extend(["--package", package])
    return subprocess.run([*args, "--", "-D", "warnings"]).returncode


# Run rustfmt on the selected packages and return its exit code.
def check_format(packages):
    if not packages:
        return 0
    args = ["cargo", "fmt"]
    for package in packages:
        args.extend(["--package", package])
    return subprocess.run([*args, "--", "--check"]).returncode


# Run tests for the selected packages and return Cargo's exit code.
def test(packages):
    packages = [package for package in packages if package not in UNTESTED_PACKAGES]
    if not packages:
        return 0
    args = ["cargo", "test", "--locked", "--no-fail-fast"]
    for package in packages:
        args.extend(["--package", package])
    return subprocess.run(args).returncode


# Parse the command and dispatch selection or checks.
def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    select_parser = commands.add_parser(
        "select", help="print the affected packages as a JSON list",
    )
    select_parser.add_argument(
        "--base", required=True,
        help="PR merge's first parent, or push event's before SHA (zero for a new branch)",
    )

    lint_parser = commands.add_parser("lint", help="run Clippy on the given packages")
    lint_parser.add_argument("packages", help="JSON list printed by the select command")

    format_parser = commands.add_parser("format", help="check formatting of the given packages")
    format_parser.add_argument("packages", help="JSON list printed by the select command")

    test_parser = commands.add_parser("test", help="run tests for the given packages")
    test_parser.add_argument("packages", help="JSON list printed by the select command")

    args = parser.parse_args()
    root = Path(__file__).resolve().parents[3]

    if args.command == "select":
        print(json.dumps(select(root, changed_files(root, args.base))))
    elif args.command == "lint":
        raise SystemExit(lint(json.loads(args.packages)))
    elif args.command == "format":
        raise SystemExit(check_format(json.loads(args.packages)))
    else:
        raise SystemExit(test(json.loads(args.packages)))

if __name__ == "__main__":
    main()
