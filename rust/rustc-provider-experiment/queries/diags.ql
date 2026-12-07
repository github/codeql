import rust
import codeql.rust.Diagnostics
from Diagnostic d
select d.getLocation().getFile().getAbsolutePath(), d.getSeverityText(), d.getTag(), d.getMessage()
