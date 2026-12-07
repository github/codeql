import rust
string loc(Locatable e) {
  exists(Location l | l = e.getLocation() |
    result = l.getFile().getAbsolutePath() + ":" + l.getStartLine() + ":" + l.getStartColumn() + "-" + l.getEndLine() + ":" + l.getEndColumn())
}
from MacroCall mc, AstNode e
where e = mc.getMacroCallExpansion() and mc.fromSource()
select loc(mc), mc.getPath().toString(), e.getPrimaryQlClasses(), loc(e)
