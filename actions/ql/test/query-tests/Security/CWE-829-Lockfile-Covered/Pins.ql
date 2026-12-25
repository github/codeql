import actions

from ActionsLock lock, UsesStep uses, string ref
where
  exists(uses.getEnclosingCompositeAction()) and
  ref = uses.getVersion() and
  lock.pins(uses, ref)
select uses.getLocation().getFile().getRelativePath(), uses.getLocation().getStartLine(),
  uses.getCallee(), ref
