"""Generate reference-only notices for the JavaScript extractor dependencies."""

import argparse
import json
import os
from pathlib import Path

from misc.notices.notices import Attribution, render, write_or_check


CATALOG = {
    "typescript": Attribution(
        name="TypeScript",
        origin="https://github.com/microsoft/TypeScript",
        license="Apache-2.0",
        license_files=("apache-2.0.txt",),
        notice_files=("typescript-notice.txt",),
    ),
}


def _resolve_package(packages: dict, parent: str, dependency: str) -> str:
    """Resolve an installed npm package using node_modules lookup rules."""
    directory = parent
    while True:
        candidate = f"{directory}/node_modules/{dependency}" if directory else f"node_modules/{dependency}"
        if candidate in packages:
            return candidate
        if not directory:
            break
        marker = "/node_modules/"
        directory = directory.rsplit(marker, 1)[0] if marker in directory else ""
    raise ValueError(f"Package lock is missing production dependency {dependency!r}")


def dependency_inventory(package_json: dict, lock: dict) -> dict[str, str]:
    if lock.get("lockfileVersion") != 3:
        raise ValueError("Review JavaScript notices generator for a new npm lockfile version")

    packages = lock.get("packages")
    if not isinstance(packages, dict) or "" not in packages:
        raise ValueError("Invalid npm package lock")

    inventory = {}
    pending = [
        ("", dependency)
        for dependency in package_json.get("dependencies", {})
    ]
    while pending:
        parent, dependency = pending.pop()
        package_path = _resolve_package(packages, parent, dependency)
        record = packages[package_path]
        name = record.get("name") or package_path.rsplit("/node_modules/", 1)[-1].removeprefix(
            "node_modules/"
        )
        version = record.get("version")
        if not version:
            raise ValueError(f"Production dependency {name!r} has no locked version")
        previous = inventory.get(name)
        if previous is not None and previous != version:
            raise ValueError(f"Multiple production versions of {name}: {previous}, {version}")
        if previous is not None:
            continue
        inventory[name] = version
        for child in record.get("dependencies", {}):
            pending.append((package_path, child))
        for child in record.get("optionalDependencies", {}):
            pending.append((package_path, child))

    if not inventory:
        raise ValueError("No production dependencies in JavaScript package.json")
    return inventory


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package-json", type=Path, required=True)
    parser.add_argument("--package-lock", type=Path, required=True)
    parser.add_argument("--checked-in", type=Path, required=True)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--write", action="store_true", help="Update javascript/NOTICES")
    args = parser.parse_args()
    try:
        inventory = dependency_inventory(
            json.loads(args.package_json.read_text(encoding="utf-8")),
            json.loads(args.package_lock.read_text(encoding="utf-8")),
        )
        content = render(inventory, CATALOG)
        checked_in = args.checked_in
        if args.write:
            workspace = Path(os.environ["BUILD_WORKSPACE_DIRECTORY"])
            if not (workspace / "javascript/extractor/lib/typescript/package.json").is_file():
                workspace /= "ql"
            checked_in = workspace / "javascript/NOTICES"
        write_or_check(content, checked_in, check=not args.write)
        if args.output:
            args.output.write_text(content, encoding="utf-8", newline="\n")
    except (OSError, ValueError, KeyError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
