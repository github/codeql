---
applyTo: "rust/extractor/src/translate/**/*.rs"
---
Emit any syntax obtained from a rust-analyzer macro expansion API (`Semantics::expand_*` and similar) within `Translator::in_expansion`, otherwise its locations are silently wrong. Built-in derive expansions are the exception: they are located through `builtin_derive_span_map` instead.
