# JDUMP fixtures for the loader tests

`es.js`, `jsx.jsx`, `flow.js`, `ts.ts` and `error.js` are synthetic inputs written for these tests.
`jdump.jsonl` is their dump by the Java extractor (JDUMP, `harness/jdump` of the benchmark setup),
regenerated with

```sh
cd javascript/extractor-rs/ast/tests/jdump
jdump es.js jsx.jsx flow.js ts.ts error.js > jdump.jsonl
```

`tests/load.rs` loads every line and requires that `dump::to_json` reproduces its document byte for
byte.
