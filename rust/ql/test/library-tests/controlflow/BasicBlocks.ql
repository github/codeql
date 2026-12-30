import rust
import codeql.rust.controlflow.ControlFlowGraph
import codeql.rust.controlflow.BasicBlocks
import TestUtils

query predicate dominates(BasicBlock bb1, BasicBlock bb2) {
  toBeTested(bb1.getScope()) and bb1.dominates(bb2)
}

query predicate postDominance(BasicBlock bb1, BasicBlock bb2) {
  toBeTested(bb1.getScope()) and bb1.postDominates(bb2)
}

query predicate immediateDominator(BasicBlock bb1, BasicBlock bb2) {
  toBeTested(bb1.getScope()) and bb1.getImmediateDominator() = bb2
}
