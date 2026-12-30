import rust

from Call c
where c.fromSource()
select c, c.getStaticTarget().getCanonicalPath()
