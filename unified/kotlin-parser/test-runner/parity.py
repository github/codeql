#!/usr/bin/env python3
"""Batch differential tests against Kotlin 2.5.0. All downloads are test-only."""

import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
from uuid import uuid4
from urllib.request import urlopen
import zipfile


CRATE = Path(__file__).resolve().parents[1]
ROOT = CRATE.parents[1]
CACHE = ROOT / "target/kotlin-oracle"
FIXTURES = CRATE / "tests/fixtures"
VERSION = "2.5.0"
ZIP_SHA = "eed3e0c994d7588d27f74e80c5623a97118006d78ed2c5bb756af97903815a27"


def oracle():
    CACHE.mkdir(parents=True, exist_ok=True)
    distribution = CACHE / ZIP_SHA
    if not distribution.is_dir():
        archive = CACHE / f"kotlin-compiler-{VERSION}.zip"
        if not archive.exists():
            url = f"https://github.com/JetBrains/kotlin/releases/download/v{VERSION}/{archive.name}"
            part = archive.with_suffix("." + uuid4().hex)
            try:
                with urlopen(url) as src, part.open("wb") as dst:
                    shutil.copyfileobj(src, dst)
                part.replace(archive)
            finally:
                part.unlink(missing_ok=True)
        if hashlib.sha256(archive.read_bytes()).hexdigest() != ZIP_SHA:
            raise RuntimeError(f"Incorrect SHA-256; remove {archive} before retrying")
        def extract(dest):
            with zipfile.ZipFile(archive) as z:
                for name in z.namelist():
                    if name.startswith("kotlinc/lib/") and name.endswith(".jar"):
                        z.extract(name, dest)
        populate(distribution, extract)
    classpath = str(distribution / "kotlinc/lib/*")
    src = CRATE / "oracle/Oracle.java"
    classes = CACHE / "classes" / reference_directory().name
    if not classes.is_dir():
        populate(classes, lambda dest: subprocess.run(
            ["javac", "-proc:none", "-cp", classpath, "-d", dest, src], check=True))
    return ["java", "-cp", f"{classes}{os.pathsep}{classpath}", "Oracle"]


def populate(directory, producer):
    partial = directory.with_suffix("." + uuid4().hex)
    partial.mkdir(parents=True)
    try:
        producer(partial)
        try:
            partial.rename(directory)
        except OSError:
            if not directory.is_dir():
                raise
    finally:
        shutil.rmtree(partial, ignore_errors=True)


def native():
    cmd = ["cargo", "build", "--release", "-p", "kotlin-parser", "--example", "kotlin-tree",
           "--target-dir", CACHE / "native", "--message-format=json-render-diagnostics"]
    result = subprocess.run(cmd, check=True, stdout=subprocess.PIPE, text=True, cwd=ROOT)
    for msg in map(json.loads, result.stdout.splitlines()):
        if msg.get("target", {}).get("name") == "kotlin-tree" and msg.get("executable"):
            return msg["executable"]
    raise RuntimeError("Cargo did not report the example executable")


def fetch_sources(directory, repo, sha, prefix):
    url = f"https://codeload.github.com/{repo}/tar.gz/{sha}"
    with urlopen(url) as stream, tarfile.open(fileobj=stream, mode="r|gz") as archive:
        for entry in archive:
            path = Path(*Path(entry.name).parts[1:])
            if (entry.isfile() and path.is_relative_to(prefix) and ".." not in path.parts
                    and path.suffix in (".kt", ".kts")):
                target = directory / path.relative_to(prefix)
                target.parent.mkdir(parents=True, exist_ok=True)
                with archive.extractfile(entry) as src, target.open("wb") as out:
                    shutil.copyfileobj(src, out)
    if not any(directory.iterdir()):
        raise RuntimeError(f"No sources selected from {repo}/{prefix}")


def corpus():
    paths = []
    for project in json.loads((CRATE / "test-corpus.json").read_text()):
        repo, sha, prefix = project["repository"], project["revision"], Path(project["source"])
        dest = CACHE / "corpus" / repo / sha / prefix
        if not dest.is_dir():
            populate(dest, lambda d: fetch_sources(d, repo, sha, prefix))
        paths.extend(sorted(p for p in dest.rglob("*") if p.suffix in (".kt", ".kts")))
    return paths


def trees(command, paths):
    # Pass a batch to each JVM rather than paying startup costs for every file.
    output = subprocess.check_output([*command, *paths]).decode("utf-8").split("\n\n")
    if len(output) != len(paths) + 1 or output[-1]:
        raise RuntimeError(f"Malformed tree stream from {command[0]}")
    return [tree + "\n" for tree in output[:-1]]


def reference_directory():
    # Pin the driver, artifact, and cache format independently of corpus paths.
    digest = hashlib.sha256(b"preorder-tsv-v1\0" + ZIP_SHA.encode() + b"\0"
                            + (CRATE / "oracle/Oracle.java").read_bytes()).hexdigest()
    return CACHE / "references" / VERSION / digest


def cached_trees(directory, paths, refresh=False):
    directory.mkdir(parents=True, exist_ok=True)
    keys = [directory / (hashlib.sha256(path.read_bytes()).hexdigest()
                         + (".script" if path.suffix == ".kts" else ".file") + ".gz")
            for path in paths]
    result = []
    missing = []
    for i, key in enumerate(keys):
        if not refresh:
            try:
                result.append(gzip.decompress(key.read_bytes()).decode())
                continue
            except (FileNotFoundError, gzip.BadGzipFile, EOFError):
                pass
        result.append(None)
        missing.append(i)
    if missing:
        # Check subprocess exit and framing for the *entire* batch before publishing.
        generated = trees(oracle(), [paths[i] for i in missing])
        for i, tree in zip(missing, generated):
            key = keys[i]
            part = key.with_suffix("." + uuid4().hex)
            try:
                part.write_bytes(gzip.compress(tree.encode(), compresslevel=1, mtime=0))
                part.replace(key)
            finally:
                part.unlink(missing_ok=True)
            result[i] = tree
    return result, len(missing)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["dump", "check", "update", "corpus", "bench"])
    parser.add_argument("files", nargs="*", type=Path)
    parser.add_argument("--refresh", action="store_true", help="regenerate cached corpus trees")
    args = parser.parse_intermixed_args()
    if args.refresh and args.command != "corpus":
        parser.error("--refresh is only supported for corpus")
    files = args.files
    if not files:
        files = (corpus() if args.command in ("corpus", "bench") else
                 sorted(p for p in FIXTURES.iterdir() if p.suffix in (".kt", ".kts")))
    if args.command == "bench":
        paths = b"\0".join(str(path).encode() for path in files)
        print("Native Rust:", flush=True)
        subprocess.run([native(), "bench"], input=paths, check=True)
        print("JetBrains JVM:", flush=True)
        subprocess.run([*oracle(), "--bench"], input=paths, check=True)
        return 0
    if args.command == "dump":
        subprocess.run([*oracle(), *files], check=True)
        return 0
    rust = [native(), "dump"] if args.command == "corpus" else None
    directory = reference_directory() if rust else None
    exact = 0
    generated = 0
    for i in range(0, len(files), 32):
        batch = files[i:i + 32]
        if directory is not None:
            reference, misses = cached_trees(directory, batch, args.refresh)
            generated += misses
        else:
            reference = trees(oracle(), batch)
        actual = trees(rust, batch) if rust else None
        for j, (path, expected) in enumerate(zip(batch, reference)):
            snapshot = path.with_suffix(".tree")
            if args.command == "update":
                snapshot.write_bytes(expected.encode())
            obtained = (actual[j] if actual is not None else
                        snapshot.read_bytes().decode() if snapshot.exists() else "")
            if expected == obtained:
                exact += 1
            else:
                left, right = expected.splitlines(), obtained.splitlines()
                n = next((k for k, (a, b) in enumerate(zip(left, right)) if a != b),
                         min(len(left), len(right)))
                print(f"{path}: first difference at node {n + 1}: "
                      f"oracle={left[n:n+1]} actual={right[n:n+1]}")
    print(f"{exact}/{len(files)} files exactly match the Kotlin {VERSION} LightTree")
    if directory is not None:
        print(f"Oracle reference cache: {len(files) - generated} hits, {generated} generated")
    return int(exact != len(files))


if __name__ == "__main__":
    sys.exit(main())
