"""Reference-only extractor notices. Legal texts are supplied by the CLI bundle."""

import argparse
from dataclasses import dataclass
from pathlib import Path
import re


REFERENCE_PREFIX = "../Open-Source-Notices/"
FILE_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*\Z")
HEADER = (
    "Generated file; regenerate with the extractor's notices script.\n"
    "Legal texts are provided in the CLI's Open-Source-Notices directory.\n"
    "Extractor-only archives require that shared directory.\n\n"
)


@dataclass(frozen=True)
class Attribution:
    name: str
    origin: str
    license: str
    license_files: tuple[str, ...]
    notice_files: tuple[str, ...] = ()
    # Copyright lines the license requires to accompany the shared legal text (e.g. MIT, BSD).
    copyright: tuple[str, ...] = ()


def reference(file_name: str) -> str:
    if not FILE_NAME.fullmatch(file_name) or file_name in (".", ".."):
        raise ValueError(f"Invalid legal-text file name: {file_name!r}")
    return REFERENCE_PREFIX + file_name


def render(inventory: dict[str, str], catalog: dict[str, Attribution]) -> str:
    missing = inventory.keys() - catalog.keys()
    if missing:
        raise ValueError(
            "Review attribution metadata for new distributed dependencies: "
            + ", ".join(sorted(missing))
        )
    lines = []
    for identity, version in sorted(inventory.items()):
        entry = catalog[identity]
        fields = {
            "Dependency": identity,
            "Name": entry.name,
            "Version": version,
            "Origin": entry.origin,
            "License": entry.license,
        }
        for field, value in fields.items():
            if not value or "\n" in value or "\r" in value:
                raise ValueError(f"{identity}: missing or invalid {field}")
            lines.append(f"{field}: {value}")
        for value in entry.copyright:
            if not value.strip() or "\n" in value or "\r" in value:
                raise ValueError(f"{identity}: invalid Copyright {value!r}")
            lines.append(f"Copyright: {value}")
        if not entry.license_files:
            raise ValueError(f"{identity}: no license file; review its license")
        for file_name in sorted(set(entry.license_files)):
            lines.append(f"License-File: {reference(file_name)}")
        for file_name in sorted(set(entry.notice_files)):
            lines.append(f"Notice-File: {reference(file_name)}")
        lines.append("")
    if not inventory:
        raise ValueError("No distributed dependencies in inventory")
    return HEADER + "\n".join(lines)


def referenced_files(content: str) -> set[str]:
    """Validate the reference-only format, including a license for every entry."""
    files = set()
    dependency = None
    has_license = False
    fields = {"Dependency", "Name", "Version", "Origin", "License"}
    seen = set()
    if not content.startswith(HEADER):
        raise ValueError("Missing reference-only NOTICES header")
    for line in (content[len(HEADER):] + "\n").splitlines():
        if not line:
            if dependency is not None:
                if not has_license:
                    raise ValueError(f"{dependency}: no license-file reference")
                if seen != fields:
                    raise ValueError(f"{dependency}: missing NOTICES fields: {fields - seen}")
            dependency = None
            has_license = False
            seen = set()
            continue
        field, separator, value = line.partition(": ")
        if not separator or field not in fields | {"Copyright", "License-File", "Notice-File"}:
            raise ValueError(f"Invalid NOTICES field: {line!r}")
        if field == "Dependency":
            if dependency is not None:
                raise ValueError("Missing separator between NOTICES entries")
            dependency = value
        elif dependency is None:
            raise ValueError(f"NOTICES field outside dependency entry: {line!r}")
        if not value:
            raise ValueError(f"Empty NOTICES field: {field}")
        if field in fields:
            if field in seen:
                raise ValueError(f"{dependency}: duplicate field {field}")
            seen.add(field)
        if field in {"License-File", "Notice-File"}:
            if not value.startswith(REFERENCE_PREFIX):
                raise ValueError(f"{dependency}: invalid legal-text reference {value!r}")
            name = value[len(REFERENCE_PREFIX):]
            reference(name)
            files.add(name)
            has_license |= field == "License-File"
    if not files:
        raise ValueError("NOTICES contains no legal-text references")
    return files


def validate_files(content: str, legal_files: dict[str, Path]) -> None:
    for name in sorted(referenced_files(content)):
        file = legal_files.get(name)
        if file is None or not file.is_file():
            raise ValueError(
                f"Missing Open-Source-Notices/{name}; manually review and check in "
                "the required legal text before distributing this dependency"
            )
        if not file.read_text(encoding="utf-8").strip():
            raise ValueError(f"Empty legal text: {file}")


def write_or_check(content: str, output: Path, check: bool) -> None:
    if check:
        if not output.is_file() or output.read_text(encoding="utf-8") != content:
            raise ValueError(f"{output} is stale; regenerate and commit the extractor's NOTICES")
    else:
        output.write_text(content, encoding="utf-8", newline="\n")


def validate_main() -> None:
    parser = argparse.ArgumentParser(description="Validate central legal-text references")
    parser.add_argument("--notices", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("legal_files", type=Path, nargs="+")
    args = parser.parse_args()
    try:
        content = args.notices.read_text(encoding="utf-8")
        files = {}
        for file in args.legal_files:
            if file.name in files:
                raise ValueError(f"Duplicate legal-text file name: {file.name}")
            files[file.name] = file
        validate_files(content, files)
        args.output.write_text(content, encoding="utf-8", newline="\n")
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    validate_main()
