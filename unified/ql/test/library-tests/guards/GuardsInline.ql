import unified
import codeql.unified.internal.controlflow.Guards
import codeql.util.Boolean

private string ppLiteral(Expr e) {
  result = e.getStringValue()
  or
  result = e.(IntLiteral).getRawText()
}

string ppGuard(Guard g, Boolean branch) {
  exists(CallExpr call, Argument arg |
    call = g and
    call.getAnArgument() = arg and
    result =
      call.getCallee().(Token).getValue() + "(" + ppLiteral(arg.getValue()) + ")" + ":" + branch
  )
  or
  exists(BinaryExpr bin |
    bin = g and
    result =
      "'" + bin.getLeft() + " " + bin.getOperator().getValue() + " " + bin.getRight() + ":" + branch
        + "'"
  )
}

bindingset[s]
private string quoteIfSpaces(string s) {
  if s.contains(" ") then result = "'" + s + "'" else result = s
}

query predicate guarded(CallExpr call, string guard) {
  call.getCallee().(Token).getValue() = "chk" and
  exists(Guard g, BasicBlock bb, boolean branch |
    g.controls(bb, branch) and
    call.getBasicBlock() = bb
  |
    guard = ppGuard(g, branch)
    or
    not exists(ppGuard(g, branch)) and
    guard = quoteIfSpaces(g.toString() + ":" + branch)
  )
  or
  call.getCallee().(Token).getValue() = "chk" and
  exists(Guard g, BasicBlock bb, GuardValue val |
    g.valueControls(bb, val) and
    not exists(val.asBooleanValue()) and
    call.getBasicBlock() = bb
  |
    guard = "'" + g.toString() + ":" + val + "'"
  )
}
