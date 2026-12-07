import rust
import codeql.rust.internal.PathResolution

query predicate moduleTarget(Module m, SourceFile f) {
  fileImport(m, f) and
  exists(m.getFile().getRelativePath())
}
