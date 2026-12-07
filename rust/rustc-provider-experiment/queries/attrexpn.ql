import rust
import codeql.rust.elements.internal.generated.Raw
string loc(Locatable e) {
  exists(Location l | l = e.getLocation() |
    result = l.getFile().getAbsolutePath() + ":" + l.getStartLine() + ":" + l.getStartColumn() + "-" + l.getEndLine() + ":" + l.getEndColumn())
}
from Item i, string kind, int idx, AstNode e
where
  i.fromSource() and
  (
    kind = "attr" and e = i.getAttributeMacroExpansion() and idx = 0
    or
    kind = "derive" and e = i.(TypeItem).getDeriveMacroExpansion(idx)
  )
select loc(i), kind, idx, e.getPrimaryQlClasses(), loc(e)
