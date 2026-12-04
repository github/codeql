"""Extract license facts for vendored crates from their Cargo.toml and license files."""

import json
from pathlib import Path
import re
import sys
import tomllib


# A copyright line, excluding templates such as "Copyright [yyyy] [name of copyright owner]".
COPYRIGHT = re.compile(r"^(?:Copyright\b.*(?:\(c\)|©|\d)|©|\(c\)\s*\d)", re.IGNORECASE)
TEMPLATE = re.compile(r"\[yyyy\]|\{yyyy\}|<year>|\[year\]|\{year\}|<copyright holders?>", re.IGNORECASE)


def copyright_lines(text: str) -> list[str]:
    lines = []
    for line in text.splitlines():
        line = " ".join(line.split())
        if line.startswith(("Copyright", "COPYRIGHT", "©", "(C)", "(c)")) and COPYRIGHT.match(line) and not TEMPLATE.search(line) and line not in lines:
            lines.append(line)
    return lines


def crate_facts(crate: dict) -> dict:
    package = tomllib.loads(Path(crate["cargo_toml"]).read_text(encoding="utf-8"))["package"]
    files = {}
    for path in crate["license_files"]:
        text = Path(path).read_text(encoding="utf-8", errors="replace")
        files[Path(path).name] = copyright_lines(text)
    return {
        "name": crate["name"],
        "version": crate["version"],
        "license": package.get("license"),
        "license_file": package.get("license-file"),
        "repository": package.get("repository"),
        "authors": package.get("authors", []),
        "files": files,
    }


def main() -> None:
    manifest = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    facts = {
        "rust_version": manifest["rust_version"],
        "native": manifest["native"],
        "crates": [crate_facts(crate) for crate in manifest["crates"]],
    }
    Path(sys.argv[2]).write_text(json.dumps(facts, indent=2, sort_keys=True) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
