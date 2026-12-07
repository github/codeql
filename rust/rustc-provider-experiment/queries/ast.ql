import rust
from Locatable n, Location l
where n.fromSource() and l = n.getLocation()
select l.getFile().getAbsolutePath(), l.getStartLine(), l.getStartColumn(), l.getEndLine(),
  l.getEndColumn(), n.getPrimaryQlClasses(), any(boolean b | if n.(AstNode).isFromMacroExpansion() then b = true else b = false)
