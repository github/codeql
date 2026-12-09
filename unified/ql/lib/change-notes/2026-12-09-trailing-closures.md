---
category: minorAnalysis
---
* Type inference now filters Swift call targets by argument labels and arity and maps trailing closures to their possible parameters, including skipped default arguments. Data flow uses these target-specific mappings. Variadic parameters consume a run of arguments, and ambiguous structural alignments are preserved. Type-based overload selection and LegacyMaD trailing-closure matching remain unsupported.
