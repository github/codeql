"""Manually reviewed license facts for crates whose own metadata is insufficient.

Every entry records a human review; keep the reason next to it. Legal texts themselves belong in
Open-Source-Notices, never here.
"""

from dataclasses import dataclass


@dataclass(frozen=True)
class Review:
    # SPDX expression replacing a missing or inaccurate Cargo.toml `license` field.
    license: str | None = None
    # Copyright lines for licenses requiring them, when the crate's license files have none.
    copyright: tuple[str, ...] = ()
    # Reviewed Open-Source-Notices files reproducing an Apache-2.0 crate's NOTICE file.
    notice_files: tuple[str, ...] = ()


TREE_SITTER = Review(copyright=("Copyright (c) 2018-2024 Max Brunsfeld",))

CRATE_REVIEWS: dict[str, Review] = {
    # The crates.io packages omit the repository's LICENSE file.
    # The derived-work copyright is mid-sentence, so it is not detected automatically.
    "libbz2-rs-sys": Review(
        copyright=(
            "Copyright (C) 1996-2021 Julian R Seward.",
            "Copyright (C) 2019-2020 Federico Mena Quintero",
            "Copyright (C) 2021 Micah Snyder",
            "Copyright (C) 2024-2025 Trifecta Tech Foundation and contributors",
        )
    ),
    "tree-sitter": TREE_SITTER,
    "tree-sitter-language": TREE_SITTER,
    "tree-sitter-ruby": Review(copyright=("Copyright (c) 2016 Rob Rix",)),
    # LICENSE-MIT has no copyright line nor Cargo authors; the crate is a fork of nom (MIT).
    "winnow": Review(
        copyright=("Copyright (c) The winnow contributors", "Copyright (c) 2014-2019 Geoffroy Couprie")
    ),
    # LICENSE-MIT has no copyright line; the crate is a translation of libyaml (MIT).
    "unsafe-libyaml": Review(
        copyright=(
            "Copyright (c) David Tolnay",
            "Copyright (c) 2017-2020 Ingy döt Net",
            "Copyright (c) 2006-2016 Kirill Simonov",
        )
    ),
    # LICENSE-MIT has no copyright line; the crate is a port of Victor Zverovich's zmij (MIT).
    # A port of zlib, whose license requires keeping the original copyright too.
    "zlib-rs": Review(
        copyright=(
            "(C) 2024 Trifecta Tech Foundation",
            "Copyright (C) 1995-2024 Jean-loup Gailly and Mark Adler",
        )
    ),
    "zmij": Review(copyright=("Copyright (c) David Tolnay", "Copyright (c) 2025 Victor Zverovich")),
}
