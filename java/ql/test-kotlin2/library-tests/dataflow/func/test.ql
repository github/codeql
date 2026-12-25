import java
import semmle.code.java.dataflow.TaintTracking

module Config implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node n) { n.asExpr().(MethodCall).getMethod().hasName("taint") }

  predicate isSink(DataFlow::Node n) { n.asExpr().(Argument).getCall().getCallee().hasName("sink") }
}

module Flow = TaintTracking::Global<Config>;

from DataFlow::Node src, DataFlow::Node sink
where
  Flow::flow(src, sink)
  or
  // Check that the generated adapter forwards its bound receiver and argument to the target.
  exists(MethodCall call |
    call.getMethod().hasName("target") and
    call.getMethod().getDeclaringType().hasName("AdaptedFunctionReference") and
    src.asParameter() = call.getEnclosingCallable().getAParameter() and
    (sink.asExpr() = call.getQualifier() or sink.asExpr() = call.getArgument(0)) and
    DataFlow::localFlow(src, sink)
  )
select src, sink
