import rust
import codeql.rust.internal.PathResolution

from string kind, string name, string path
where
  kind = "file" and
  name = "" and
  path in ["src/generated/items.rs", "src/generated/nested/more.rs"] and
  exists(File f | f.getRelativePath() = path)
  or
  kind = "out-file" and
  name = "" and
  path = "generated_by_include_test.rs" and
  exists(File f | f.getBaseName() = path)
  or
  exists(Module m, SourceFile f |
    kind = "module" and
    m.isInMacroExpansion() and
    name = m.getName().getText() and
    name in ["child", "leaf"] and
    fileImport(m, f) and
    path = f.getFile().getRelativePath() and
    path in ["src/generated/child.rs", "src/generated/nested/leaf.rs"]
  )
select kind, name, path
