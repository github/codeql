import rust
import codeql.rust.internal.typeinference.Type
import codeql.rust.internal.typeinference.TypeInference as TypeInference
import TypeInference
from AstNode n, Type t
where n.fromSource() and t = TypeInference::inferType(n, TypePath::nil()) and not t instanceof PseudoType
select n.getLocation().getFile().getAbsolutePath(), n.getLocation().getStartLine(), n.getLocation().getStartColumn(),
  n.getLocation().getEndLine(), n.getLocation().getEndColumn(), n.getPrimaryQlClasses(), t.toString()
