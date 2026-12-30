import rust

from Call c, Function target
where
  c.fromSource() and target = c.getStaticTarget() and target.getName().getText().matches("from_%")
select c, target.getCanonicalPath()
