"""Generate reference-only Go extractor notices from the shipped dependency graph."""

import argparse
import json
import os
from pathlib import Path
import re

from misc.notices.notices import Attribution, render, validate_files, write_or_check


# Reviewed references only. Legal texts must never be embedded in this catalog.
GO_LICENSE = Attribution(
    name="Go",
    origin="https://go.dev/",
    license="BSD-3-Clause",
    license_files=("go-license.txt",),
    notice_files=("go-patents.txt",),
)
CATALOG = {
    "go": GO_LICENSE,
    **{
        f"golang.org/x/{module}": Attribution(
            name=f"Go {module} libraries",
            origin=f"https://go.googlesource.com/{module}/",
            license=GO_LICENSE.license,
            license_files=GO_LICENSE.license_files,
            notice_files=GO_LICENSE.notice_files,
        )
        for module in ("mod", "sync", "sys", "tools")
    },
    "opencsv": Attribution(
        name="OpenCSV",
        origin="https://opencsv.sourceforge.net/",
        license="Apache-2.0",
        license_files=("apache-2.0.txt",),
        notice_files=("opencsv-notice.txt",),
    ),
}

# Sources copied into tokenizer.jar. Compile-only PMD API stubs are not shipped.
COPIED_SOURCES = {
    "go/extractor/opencsv/CSVParser.java": "opencsv",
    "go/extractor/opencsv/CSVReader.java": "opencsv",
    "go/extractor/net/sourceforge/pmd/cpd/GoLanguage.java": None,
}


def read_modules(content: str) -> tuple[str, dict[str, str]]:
    module = None
    versions = {}
    in_require = False
    for raw_line in content.splitlines():
        line = raw_line.split("//", 1)[0].strip()
        if not line:
            continue
        if line.startswith(("replace ", "replace(", "exclude ", "exclude(")):
            raise ValueError("Go notices: review module replacements/exclusions before generating")
        if line.startswith("module "):
            module = line.split()[1]
        elif line == "require (":
            in_require = True
        elif line == ")":
            in_require = False
        elif line.startswith("require ") or in_require:
            parts = line.removeprefix("require ").split()
            if len(parts) != 2 or not re.fullmatch(r"v[^\s]+", parts[1]):
                raise ValueError(f"Unrecognized Go dependency: {raw_line}")
            versions[parts[0]] = parts[1]
    if module is None:
        raise ValueError("Missing module directive in go.mod")
    return module, versions


def dependency_inventory(discovered: dict, go_mod: str) -> dict[str, str]:
    local, versions = read_modules(go_mod)
    inventory = {"go": discovered["go_version"]}
    if not discovered["packages"]:
        raise ValueError("No distributed Go packages discovered")
    for package in discovered["packages"]:
        if package == local or package.startswith(local + "/"):
            continue
        matches = [name for name in versions if package == name or package.startswith(name + "/")]
        if not matches:
            raise ValueError(f"No module version found for distributed Go package {package}")
        module = max(matches, key=len)
        inventory[module] = versions[module]
    for source in discovered["sources"]:
        if source not in COPIED_SOURCES:
            raise ValueError(f"Review attribution for newly distributed Java source: {source}")
        identity = COPIED_SOURCES[source]
        if identity:
            inventory[identity] = "vendored source"
    return inventory


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inventory", type=Path, required=True)
    parser.add_argument("--go-mod", type=Path, required=True)
    parser.add_argument("--checked-in", type=Path, required=True)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--legal-dir", type=Path)
    parser.add_argument("--write", action="store_true", help="Update go/NOTICES in the workspace")
    args = parser.parse_args()
    try:
        inventory = dependency_inventory(
            json.loads(args.inventory.read_text(encoding="utf-8")),
            args.go_mod.read_text(encoding="utf-8"),
        )
        content = render(inventory, CATALOG)
        if args.legal_dir:
            validate_files(content, {file.name: file for file in args.legal_dir.iterdir()})
        checked_in = args.checked_in
        if args.write:
            workspace = Path(os.environ["BUILD_WORKSPACE_DIRECTORY"])
            if not (workspace / "go/extractor/go.mod").is_file():
                workspace /= "ql"
            checked_in = workspace / "go/NOTICES"
        write_or_check(content, checked_in, check=not args.write)
        if args.output:
            args.output.write_text(content, encoding="utf-8", newline="\n")
    except (OSError, ValueError, KeyError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
