import rust

from MethodCallExpr c
where c.getLocation().getFile().getRelativePath() = "src/lib.rs"
select c, c.getStaticTarget().getCanonicalPath()
