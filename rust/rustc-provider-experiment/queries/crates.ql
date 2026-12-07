import codeql.rust.elements.internal.generated.Raw
from Raw::Crate c, string cfg, string deps
where
  cfg = concat(int i | | c.getCfgOption(i), "," order by i) and
  deps = concat(int i, Raw::NamedCrate d | d = c.getNamedDependency(i) | d.getName() + "=" + d.getCrate().getName(), "," order by d.getName())
select c.getName(), c.getVersion(), cfg, deps
