import csharp

query predicate methodGroupTarget(MethodCall call, string target) {
  call.getTarget().hasName("Accept") and
  target = call.getArgument(0).stripCasts().(CallableAccess).getTarget().getName()
}
