private import unified
private import codeql.unified.internal.mad.LegacyMaD as MaD

query predicate isSource(DataFlow::Node node, string kind) {
  Models::isSource(node, kind) and
  node.getLocation().getFile().fromSource()
}

query predicate isSink(DataFlow::Node node, string kind) {
  Models::isSink(node, kind) and
  node.getLocation().getFile().fromSource()
}

query predicate matchesCryptoCallable(FunctionDeclaration callable, string model) {
  exists(MaD::MemberSelector selector |
    selector.getTypeString() in ["RNCryptor", "RNCryptor.Type", "RNEncryptor", "RNEncryptor.Type"] and
    selector.getName() in ["key", "keyForPassword", "encryptData"] and
    selector.matchesCallable(callable)
  |
    model = selector.getTypeString() + "." + selector.getName()
  )
}
