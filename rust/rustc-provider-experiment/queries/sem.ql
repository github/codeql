import rust
import codeql.rust.internal.PathResolution
string loc(Locatable e) {
  exists(Location l | l = e.getLocation() |
    result = l.getFile().getAbsolutePath() + ":" + l.getStartLine() + ":" + l.getStartColumn() + "-" + l.getEndLine() + ":" + l.getEndColumn())
}
from string kind, Locatable src, string tgt
where
  src.fromSource() and
  (
    kind = "path" and tgt = loc(resolvePath(src))
    or
    kind = "call" and tgt = loc(src.(Call).getStaticTarget())
  )
select kind, loc(src), tgt
