import rust

from Call c
where c.fromSource() and not c.getFile().getBaseName() = "deep.rs"
select c, c.getStaticTarget().getCanonicalPath()
