import javascript
import semmle.javascript.dataflow.internal.DataFlowNode
import semmle.javascript.dataflow.internal.DataFlowPrivate as DataFlowPrivate
import semmle.javascript.dataflow.internal.DataFlowImplConsistency as DataFlowImplConsistency
import semmle.javascript.dataflow.internal.VariableOrThis
import semmle.javascript.dataflow.internal.sharedlib.Ssa as Ssa2
import Ssa2::Consistency
import Ssa2::DfConsistency

query predicate localFlowIsLocal = DataFlowImplConsistency::Consistency::localFlowIsLocal/3;

query predicate nonUniqueSsaDefinition(SsaDefinition definition, int nodes) {
  nodes = count(DataFlow::ssaDefinitionNode(definition)) and
  nodes != 1
}

query predicate nonUniqueSsaVariable(DataFlow::SsaDefinitionNode node, int variables) {
  variables = count(node.getSsaVariable()) and
  variables != 1
}

query predicate missingSsaNodeMetadata(DataFlow::Node node, string kind) {
  (
    node instanceof TSsaDefNode or
    node instanceof TSsaUseNode or
    node instanceof TSsaSynthReadNode
  ) and
  (
    not exists(node.toString()) and kind = "toString"
    or
    not exists(node.getBasicBlock()) and
    not node instanceof TSsaUseNode and
    kind = "getBasicBlock"
    or
    not exists(node.getContainer()) and kind = "getContainer"
    or
    not exists(node.getLocation()) and kind = "getLocation"
    or
    not exists(node.getFile()) and kind = "getFile"
  )
}

query predicate orphanSsaDefinitionNode(DataFlow::Node node) {
  node instanceof TSsaDefNode and
  not node instanceof DataFlow::SsaDefinitionNode
}

query predicate ssaDefinitionHasAstNode(DataFlow::SsaDefinitionNode node, AstNode ast) {
  ast = node.getAstNode()
}

query predicate unmappedWriteDefSourceNode(Ssa2::WriteDefSourceNode node, int mapped) {
  mapped = count(DataFlowPrivate::getNodeFromSsa2(node)) and
  mapped != 1
}

query predicate nonUniqueSharedSsaNodeMapping(Ssa2::Node node, int mapped) {
  mapped = count(DataFlowPrivate::getNodeFromSsa2(node)) and
  mapped > 1
}

private DataFlow::Node getReadValueNode(Ssa2::ReadNode read) {
  not read.getControlFlowNode() instanceof ImplicitThisUse and
  result = TValueNode(read.getControlFlowNode())
  or
  result = TImplicitThisUse(read.getControlFlowNode(), false)
}

query predicate sharedReadContainerMismatch(Ssa2::ReadNode read) {
  DataFlowPrivate::getNodeFromSsa2(read).getContainer() != getReadValueNode(read).getContainer()
}

query predicate postUpdateMustFlow(DataFlow::PostUpdateNode update, DataFlow::Node node) {
  node.getImmediatePredecessor() = update
}

query predicate leakedSynthReadInFlowsTo(DataFlow::SourceNode source, DataFlow::Node sink) {
  source.flowsTo(sink) and
  (sink instanceof TSsaSynthReadNode or sink instanceof TSsaUseNode)
}

query predicate leakedSynthReadInGetALocalSource(DataFlow::Node node, DataFlow::SourceNode source) {
  source = node.getALocalSource() and
  (node instanceof TSsaSynthReadNode or node instanceof TSsaUseNode)
}

query predicate leakedSynthReadInAnalyze(DataFlow::Node node) {
  exists(node.analyze()) and
  (node instanceof TSsaSynthReadNode or node instanceof TSsaUseNode)
}

query predicate leakedSynthReadInAccessPath(DataFlow::Node node, string path) {
  (node = AccessPath::getAReferenceTo(_, path) or node = AccessPath::getAReferenceTo(path)) and
  (node instanceof TSsaSynthReadNode or node instanceof TSsaUseNode)
}
