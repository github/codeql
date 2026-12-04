"""Generate reference-only notices for the code linked into an extractor's Rust binaries.

The inventory is produced by `rust_notice_inventory` (misc/bazel/rust_notices.bzl). Licenses are
chosen automatically where the crate's SPDX expression allows a reviewed shared legal text; anything
else fails, asking for a review in `crate_reviews.py` or for a new text in Open-Source-Notices.
"""

import argparse
from dataclasses import replace
import json
import os
from pathlib import Path
import re

from misc.notices.crate_reviews import CRATE_REVIEWS
from misc.notices.notices import Attribution, render, validate_files, write_or_check


# Shared legal texts, in order of preference when a crate offers a choice.
LICENSE_TEXTS = {
    "Apache-2.0": ("apache-2.0.txt",),
    "Apache-2.0 WITH LLVM-exception": ("apache-2.0.txt", "llvm-exception.txt"),
    "MIT": ("mit.txt",),
    "BSD-3-Clause": ("bsd-3-clause.txt",),
    "BSD-2-Clause": ("bsd-2-clause.txt",),
    "ISC": ("isc-license.txt",),
    "Zlib": ("zlib-license.txt",),
    "bzip2-1.0.6": ("bzip2-1.0.6.txt",),
    "Unicode-3.0": ("unicode-3.0.txt",),
    "CC0-1.0": ("cc-0.txt",),
}
# These shared texts defer to the per-package copyright lines in NOTICES.
NEEDS_COPYRIGHT = {"MIT", "BSD-3-Clause", "BSD-2-Clause", "ISC", "Zlib", "Unicode-3.0", "bzip2-1.0.6"}
AUTHOR_EMAIL = re.compile(r"\s*<[^>]*>")
RUST_STD = Attribution(
    name="Rust standard library",
    origin="https://github.com/rust-lang/rust",
    license="Apache-2.0",
    license_files=("apache-2.0.txt",),
)
TOKEN = re.compile(r"\(|\)|[^\s()]+")


def license_options(expression: str) -> list[tuple[str, ...]]:
    """Expand an SPDX expression into the license combinations it allows."""
    tokens = TOKEN.findall(expression.replace("/", " OR "))
    position = 0

    def peek():
        return tokens[position] if position < len(tokens) else None

    def take(expected=None):
        nonlocal position
        token = peek()
        if token is None or (expected and token != expected):
            raise ValueError(f"Invalid license expression: {expression!r}")
        position += 1
        return token

    def primary():
        if peek() == "(":
            take("(")
            options = disjunction()
            take(")")
            return options
        license = take()
        if license in ("AND", "OR", "WITH", ")"):
            raise ValueError(f"Invalid license expression: {expression!r}")
        if peek() == "WITH":
            take()
            license += " WITH " + take()
        return [(license,)]

    def conjunction():
        options = primary()
        while peek() == "AND":
            take()
            rights = primary()
            options = [left + right for left in options for right in rights]
        return options

    def disjunction():
        options = conjunction()
        while peek() == "OR":
            take()
            options += conjunction()
        return options

    options = disjunction()
    if peek() is not None:
        raise ValueError(f"Invalid license expression: {expression!r}")
    return [tuple(sorted(set(option), key=lambda license: list(LICENSE_TEXTS).index(license)
                         if license in LICENSE_TEXTS else len(LICENSE_TEXTS))) for option in options]


def preference(licenses: tuple[str, ...]) -> list[int]:
    """Prefer the combination whose least preferred license is most preferred, and so on."""
    ranks = list(LICENSE_TEXTS)
    return sorted((ranks.index(license) if license in ranks else len(ranks) for license in licenses), reverse=True)


def copyright_lines(crate: dict, licenses: tuple[str, ...]) -> tuple[str, ...]:
    files = crate["files"]
    apache = [name for name in files if "APACHE" in name.upper()]
    lines = [line for name, found in sorted(files.items()) if name not in apache for line in found]
    if not lines and "Apache-2.0" not in licenses:
        lines = [line for found in files.values() for line in found]
    if not lines and crate.get("authors"):
        # Common for crates whose license file omits the copyright line; Cargo authors are the
        # copyright holders crates.io records.
        lines = ["Copyright (c) " + ", ".join(AUTHOR_EMAIL.sub("", author) for author in crate["authors"])]
    return tuple(dict.fromkeys(lines))


def attribution(crate: dict) -> Attribution:
    name = crate["name"]
    review = CRATE_REVIEWS.get(name)
    expression = review.license if review and review.license else crate["license"]
    if not expression:
        raise ValueError(
            f"Crate {name} {crate['version']} has no SPDX license expression "
            f"(license-file: {crate['license_file']}); review it in crate_reviews.py"
        )
    notice_files = review.notice_files if review else ()
    has_notice = any(file.upper().startswith("NOTICE") for file in crate["files"])
    problems = []
    for licenses in sorted(license_options(expression), key=preference):
        unmapped = [license for license in licenses if license not in LICENSE_TEXTS]
        if unmapped:
            problems.append(f"no reviewed Open-Source-Notices text for {', '.join(unmapped)}")
            continue
        copyright = review.copyright if review and review.copyright else copyright_lines(crate, licenses)
        if NEEDS_COPYRIGHT & set(licenses) and not copyright:
            problems.append(f"{' AND '.join(licenses)} needs a copyright line, but none was found")
            continue
        if "Apache-2.0" in licenses and has_notice and not notice_files:
            problems.append("Apache-2.0 requires its NOTICE file to be reviewed")
            continue
        return Attribution(
            name=name,
            origin=crate["repository"] or f"https://crates.io/crates/{name}",
            license=" AND ".join(licenses),
            license_files=tuple(file for license in licenses for file in LICENSE_TEXTS[license]),
            notice_files=notice_files,
            copyright=copyright if NEEDS_COPYRIGHT & set(licenses) else (),
        )
    raise ValueError(
        f"Review the license of crate {name} {crate['version']} ({expression}): "
        + "; ".join(problems)
        + ". Add a reviewed entry to misc/notices/crate_reviews.py or the missing legal text to "
        "Open-Source-Notices."
    )


def extra_attribution(identity: str, entry: dict) -> Attribution:
    return Attribution(
        name=entry["name"],
        origin=entry["origin"],
        license=entry["license"],
        license_files=tuple(entry["license_files"]),
        notice_files=tuple(entry.get("notice_files", ())),
        copyright=tuple(entry.get("copyright", ())),
    )


def notices(facts: dict, extras: dict) -> str:
    inventory = {"rust-std": facts["rust_version"]}
    catalog = {"rust-std": RUST_STD}
    problems = []
    for crate in facts["crates"]:
        identity = f"crates.io/{crate['name']}/{crate['version']}"
        inventory[identity] = crate["version"]
        try:
            catalog[identity] = attribution(crate)
        except ValueError as error:
            problems.append(str(error))
    covered = set()
    for identity, entry in extras.items():
        inventory[identity] = entry["version"]
        catalog[identity] = extra_attribution(identity, entry)
        covered.update(entry.get("covers", ()))
    unreviewed = sorted(set(facts["native"]) - covered)
    if unreviewed:
        problems.append(
            "Review attribution for native code linked into Rust binaries, and list it under "
            "`covers` in the extractor's notices extras: " + ", ".join(unreviewed)
        )
    if problems:
        raise ValueError("\n".join(problems))
    return render(inventory, catalog)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inventory", type=Path, required=True)
    parser.add_argument("--extras", type=Path)
    parser.add_argument("--checked-in", type=Path, required=True)
    parser.add_argument("--workspace-path", required=True, help="NOTICES path in the ql repository")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--legal-dir", type=Path)
    parser.add_argument("--write", action="store_true", help="Update the checked-in NOTICES")
    args = parser.parse_args()
    try:
        extras = json.loads(args.extras.read_text(encoding="utf-8")) if args.extras else {}
        content = notices(json.loads(args.inventory.read_text(encoding="utf-8")), extras)
        if args.legal_dir:
            validate_files(content, {file.name: file for file in args.legal_dir.iterdir()})
        checked_in = args.checked_in
        if args.write:
            workspace = Path(os.environ["BUILD_WORKSPACE_DIRECTORY"])
            if not (workspace / "misc/notices").is_dir():
                workspace /= "ql"
            checked_in = workspace / args.workspace_path
        write_or_check(content, checked_in, check=not args.write)
        if args.output:
            args.output.write_text(content, encoding="utf-8", newline="\n")
    except (OSError, ValueError, KeyError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
