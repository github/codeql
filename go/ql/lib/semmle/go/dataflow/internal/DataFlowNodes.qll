overlay[local?]
module;

private import go
private import semmle.go.controlflow.ControlFlowGraphImpl
private import semmle.go.dataflow.FunctionInputsAndOutputs
private import semmle.go.dataflow.FlowSummary
private import semmle.go.dataflow.SsaImpl as SsaImpl
private import DataFlowPrivate
private import FlowSummaryImpl as FlowSummaryImpl
private import semmle.go.dataflow.ExternalFlow
private import VariableCapture as VariableCapture

private module SsaFlow = SsaImpl::DataFlowIntegration;

private module TempSsaFlow = SsaImpl::TempDataFlowIntegration;

cached
private newtype TNode =
  MkInstructionNode(IR::Instruction insn) or
  MkSsaNode(SsaDefinition ssa) or
  MkSsaSynthReadNode(SsaFlow::SsaSynthReadNode ssa) or
  MkTempSsaNode(TempSsaFlow::SsaNode ssa) or
  MkGlobalFunctionNode(Function f) or
  MkImplicitVarargsSlice(IR::EvalInstruction ins) {
    // We only use CallExprs with an EvalInstruction to guarantee reachability.
    ins.getExpr().(CallExpr).hasImplicitVarargs()
  } or
  MkSliceElementNode(SliceExpr se) or
  MkFlowSummaryNode(FlowSummaryImpl::Private::SummaryNode sn) or
  MkDefaultPostUpdateNode(IR::Instruction insn) { insnHasPostUpdateNode(insn) } or
  MkCaptureNode(VariableCapture::Flow::SynthesizedCaptureNode capture) or
  MkCapturedVariablesParameterNode(FuncLit function) {
    exists(VariableCapture::Flow::ThisParameterNode parameter | parameter.getCallable() = function)
  }

/** Nodes intended for only use inside the data-flow libraries. */
module Private {
  private import DataFlowDispatch

  /** A synthetic SSA read at a control-flow merge. */
  class SsaSynthReadNode extends Node, MkSsaSynthReadNode {
    private SsaFlow::SsaSynthReadNode ssa;

    SsaSynthReadNode() { this = MkSsaSynthReadNode(ssa) }

    SsaFlow::SsaSynthReadNode getSsaNode() { result = ssa }

    override ControlFlow::Root getRoot() {
      result = SsaImpl::getBasicBlockRoot(ssa.getBasicBlock())
    }

    override BasicBlock getBasicBlock() { result = ssa.getBasicBlock() }

    override Type getType() { result = ssa.getSourceVariable().getType() }

    override string getNodeKind() { result = "SSA synthetic read" }

    override string toString() { result = ssa.toString() }

    override Location getLocation() { result = ssa.getLocation() }
  }

  /** Gets the Go data-flow node corresponding to `n`. */
  Node getNodeFromSsaNode(SsaFlow::Node n) {
    result.(SsaNode).getDefinition() = n.(SsaFlow::SsaDefinitionNode).getDefinition()
    or
    result.(SsaSynthReadNode).getSsaNode() = n
    or
    exists(IR::Instruction insn, SsaSourceVariable v |
      n.(SsaFlow::ReadNode).readsAt(insn, v) and
      insn.reads(v) and
      result.asInstruction() = insn
    )
    or
    exists(IR::Instruction insn, SsaSourceVariable v |
      n.(SsaFlow::PostUpdateReadNode).readsAt(insn, v) and
      insn.reads(v) and
      not insnHasOnlyDeferredPostUpdateNode(insn) and
      result.(PostUpdateNode).getPreUpdateNode().asInstruction() = insn
    )
    or
    result.asInstruction() =
      n.(SsaFlow::WriteDefSourceNode).getDefinition().(SsaExplicitWrite).getDefinition().getRhs()
  }

  /** An SSA node for a synthetic temporary variable (such as a phi merge). */
  class TempSsaNode extends Node, MkTempSsaNode {
    private TempSsaFlow::SsaNode ssa;

    TempSsaNode() { this = MkTempSsaNode(ssa) }

    TempSsaFlow::SsaNode getSsaNode() { result = ssa }

    override ControlFlow::Root getRoot() {
      result = SsaImpl::getBasicBlockRoot(ssa.getBasicBlock())
    }

    override BasicBlock getBasicBlock() { result = ssa.getBasicBlock() }

    override Type getType() { result = ssa.getSourceVariable().getType() }

    override string getNodeKind() { result = "temp SSA node" }

    override string toString() { result = ssa.toString() }

    override Location getLocation() { result = ssa.getLocation() }
  }

  /** Gets the Go data-flow node corresponding to temporary SSA node `n`. */
  Node getNodeFromTempSsaNode(TempSsaFlow::Node n) {
    result.(TempSsaNode).getSsaNode() = n
    or
    exists(ControlFlow::Node insn |
      n.(TempSsaFlow::ReadNode).readsAt(insn, _) and
      result.asInstruction() = insn
    )
    or
    exists(ControlFlow::Node insn |
      n.(TempSsaFlow::PostUpdateReadNode).readsAt(insn, _) and
      result.(PostUpdateNode).getPreUpdateNode().asInstruction() = insn
    )
    or
    exists(BasicBlock bb, int i, IR::TempVariable v, ControlFlow::Node rhs |
      n.(TempSsaFlow::WriteDefSourceNode).getDefinition().definesAt(v, bb, i) and
      SsaImpl::tempDefAt(bb, i, v, rhs) and
      result.asInstruction() = rhs
    )
  }

  /** Gets the callable in which this node occurs. */
  DataFlowCallable nodeGetEnclosingCallable(Node n) {
    result.asCallable() = n.getEnclosingCallable()
    or
    not n instanceof FlowSummaryNode and
    not exists(n.getEnclosingCallable()) and
    (
      result.asFileScope() = n.getFile()
      or
      not exists(n.getFile()) and
      result.isExternalFileScope()
    )
    or
    result.asSummarizedCallable() = n.(FlowSummaryNode).getSummarizedCallable()
  }

  /** Holds if `p` is a `ParameterNode` of `c` with position `pos`. */
  predicate isParameterNode(ParameterNode p, DataFlowCallable c, ParameterPosition pos) {
    p.isParameterOf(c, pos)
  }

  /** Holds if `arg` is an `ArgumentNode` of `c` with position `pos`. */
  predicate isArgumentNode(ArgumentNode arg, DataFlowCall c, ArgumentPosition pos) {
    arg.argumentOf(c, pos)
  }

  /** A data flow node that represents returning a value from a function. */
  class ReturnNode extends Node {
    ReturnKind kind;

    ReturnNode() {
      this.(Public::ResultNode).getIndex() = kind.getIndex()
      or
      this.(FlowSummaryNode).isReturn(kind)
    }

    /** Gets the kind of this returned value. */
    ReturnKind getKind() { result = kind }
  }

  /** A data flow node that represents the output of a call. */
  class OutNode extends Node {
    DataFlow::CallNode call;

    OutNode() { this = call.getResult(_) }

    /** Gets the underlying call. */
    DataFlowCall getCall() { result = call.asExpr() }
  }

  /**
   * A data-flow node used to model flow summaries.
   */
  class FlowSummaryNode extends Node, MkFlowSummaryNode {
    FlowSummaryImpl::Private::SummaryNode getSummaryNode() { this = MkFlowSummaryNode(result) }

    SummarizedCallable getSummarizedCallable() {
      result = this.getSummaryNode().getSummarizedCallable()
    }

    override Location getLocation() { result = this.getSummaryNode().getLocation() }

    override string toString() { result = this.getSummaryNode().toString() }

    /** Holds if this summary node is the `i`th argument of `call`. */
    predicate isArgumentOf(DataFlowCall call, int i) {
      // We do not currently have support for callback-based library models.
      none()
    }

    /** Holds if this summary node is a return node. */
    predicate isReturn(ReturnKind kind) {
      FlowSummaryImpl::Private::summaryReturnNode(this.getSummaryNode(), kind)
    }

    /** Holds if this summary node is an out node for `call`. */
    predicate isOut(DataFlowCall call) {
      // We do not currently have support for callback-based library models.
      none()
    }
  }

  /** A synthesized access to captured storage. */
  class CaptureNode extends Node, MkCaptureNode {
    VariableCapture::Flow::SynthesizedCaptureNode getSynthesizedCaptureNode() {
      this = MkCaptureNode(result)
    }

    override ControlFlow::Root getRoot() {
      result = this.getSynthesizedCaptureNode().getEnclosingCallable()
    }

    override BasicBlock getBasicBlock() {
      result = this.getSynthesizedCaptureNode().getBasicBlock()
    }

    override Type getType() {
      exists(VariableCapture::CapturedVariable v |
        this.getSynthesizedCaptureNode().isVariableAccess(v) and
        result = v.getType()
      )
      or
      this.getSynthesizedCaptureNode().isInstanceAccess() and
      result = this.getRoot().(FuncLit).getType()
    }

    override string getNodeKind() { result = "captured variable" }

    override string toString() { result = this.getSynthesizedCaptureNode().toString() }

    override Location getLocation() { result = this.getSynthesizedCaptureNode().getLocation() }
  }

  /** The closure object passed implicitly when invoking a function literal that captures variables. */
  class CapturedVariablesParameterNode extends ParameterNode, MkCapturedVariablesParameterNode {
    FuncLit getFunction() { this = MkCapturedVariablesParameterNode(result) }

    override predicate isParameterOf(DataFlowCallable c, int i) {
      c.asCallable().getFuncDef() = this.getFunction() and i = -2
    }

    override ControlFlow::Root getRoot() { result = this.getFunction() }

    override Type getType() { result = this.getFunction().getType() }

    override string getNodeKind() { result = "captured variables parameter" }

    override string toString() { result = "captured variables" }

    override Location getLocation() { result = this.getFunction().getLocation() }
  }

  private class CapturePostUpdateNode extends CaptureNode, PostUpdateNode {
    CaptureNode pre;

    CapturePostUpdateNode() {
      VariableCapture::Flow::capturePostUpdateNode(this.getSynthesizedCaptureNode(),
        pre.getSynthesizedCaptureNode())
    }

    override Node getPreUpdateNode() { result = pre }

    override string toString() { result = pre.toString() + " [postupdate]" }
  }
}

/** Nodes intended for use outside the data-flow libraries. */
module Public {
  /**
   * A node in a data flow graph.
   *
   * A node can be either an IR instruction or an SSA definition.
   * Such nodes are created with `DataFlow::instructionNode`
   * and `DataFlow::ssaNode` respectively.
   */
  class Node extends TNode {
    /** Gets the function to which this node belongs. */
    ControlFlow::Root getRoot() { none() } // overridden in subclasses

    /** INTERNAL: Use `getRoot()` instead. */
    Callable getEnclosingCallable() { result.getFuncDef() = this.getRoot() }

    /** Gets the type of this node. */
    Type getType() { none() } // overridden in subclasses

    /** Gets the expression corresponding to this node, if any. */
    Expr asExpr() { none() } // overridden in subclasses

    /** Gets the parameter corresponding to this node, if any. */
    Parameter asParameter() { none() } // overridden in subclasses

    /** Gets the IR instruction corresponding to this node, if any. */
    IR::Instruction asInstruction() { none() } // overridden in subclasses

    /** Gets a textual representation of the kind of this data-flow node. */
    string getNodeKind() { none() } // overridden in subclasses

    /** Gets the basic block to which this data-flow node belongs, if any. */
    BasicBlock getBasicBlock() { result = this.asInstruction().getBasicBlock() }

    /** Gets a textual representation of this element. */
    string toString() { result = "data-flow node" } // overridden in subclasses

    /** Gets the location of this node. */
    Location getLocation() { none() }

    /** Gets the file in which this node appears. */
    File getFile() { result = this.getLocation().getFile() }

    /** Gets the start line of the location of this node. */
    int getStartLine() { result = this.getLocation().getStartLine() }

    /** Gets the start column of the location of this node. */
    int getStartColumn() { result = this.getLocation().getStartColumn() }

    /** Gets the end line of the location of this node. */
    int getEndLine() { result = this.getLocation().getEndLine() }

    /** Gets the end column of the location of this node. */
    int getEndColumn() { result = this.getLocation().getEndColumn() }

    /**
     * Gets an upper bound on the type of this node.
     */
    Type getTypeBound() { result = this.getType() }

    /** Gets the floating-point value this data-flow node contains, if any. */
    float getFloatValue() { result = this.asInstruction().getFloatValue() }

    /**
     * Gets the integer value this data-flow node contains, if any.
     *
     * Note that this does not have a result if the value is too large to fit in a
     * 32-bit signed integer type.
     */
    int getIntValue() { result = this.asInstruction().getIntValue() }

    /** Gets either `getFloatValue` or `getIntValue`. */
    float getNumericValue() { result = this.asInstruction().getNumericValue() }

    /**
     * Holds if the complex value this data-flow node contains has real part `real` and imaginary
     * part `imag`.
     */
    predicate hasComplexValue(float real, float imag) {
      this.asInstruction().hasComplexValue(real, imag)
    }

    /** Gets the string value this data-flow node contains, if any. */
    string getStringValue() { result = this.asInstruction().getStringValue() }

    /**
     * Gets the string representation of the exact value this data-flow node
     * contains, if any.
     *
     * For example, for the constant 3.141592653589793238462, this will
     * result in 1570796326794896619231/500000000000000000000
     */
    string getExactValue() { result = this.asInstruction().getExactValue() }

    /** Gets the Boolean value this data-flow node contains, if any. */
    boolean getBoolValue() { result = this.asInstruction().getBoolValue() }

    /** Holds if the value of this data-flow node is known at compile time. */
    predicate isConst() { this.asInstruction().isConst() }

    /**
     * Holds if the result of this instruction is known at compile time, and is guaranteed not to
     * depend on the platform where it is evaluated.
     */
    predicate isPlatformIndependentConstant() {
      this.asInstruction().isPlatformIndependentConstant()
    }

    /**
     * Gets a data-flow node to which data may flow from this node in one (intra-procedural) step.
     */
    Node getASuccessor() { DataFlow::localFlowStep(this, result) }

    /**
     * Gets a data-flow node from which data may flow to this node in one (intra-procedural) step.
     */
    Node getAPredecessor() { this = result.getASuccessor() }
  }

  /**
   * An IR instruction, viewed as a node in a data flow graph.
   */
  class InstructionNode extends Node, MkInstructionNode {
    IR::Instruction insn;

    InstructionNode() { this = MkInstructionNode(insn) }

    override IR::Instruction asInstruction() { result = insn }

    override ControlFlow::Root getRoot() { result = insn.getRoot() }

    override Type getType() { result = insn.getResultType() }

    override string getNodeKind() { result = insn.getInsnKind() }

    override string toString() {
      result = insn.(IR::DeferReadInstruction).getSavedInstruction().toString()
      or
      not insn instanceof IR::DeferReadInstruction and
      result = insn.toString()
    }

    override Location getLocation() {
      result = insn.(IR::DeferReadInstruction).getSavedInstruction().getLocation()
      or
      not insn instanceof IR::DeferReadInstruction and
      result = insn.getLocation()
    }
  }

  /**
   * An expression, viewed as a node in a data flow graph.
   */
  class ExprNode extends InstructionNode {
    override IR::EvalInstruction insn;
    Expr expr;

    ExprNode() { expr = insn.getExpr() }

    override Expr asExpr() { result = expr }

    /** Gets the underlying expression this node corresponds to. */
    Expr getExpr() { result = expr }
  }

  /**
   * An SSA variable, viewed as a node in a data flow graph.
   */
  class SsaNode extends Node, MkSsaNode {
    SsaDefinition ssa;

    SsaNode() { this = MkSsaNode(ssa) }

    /** Gets the node whose value is stored in this SSA definition, if any. */
    Node getInit() {
      result = DataFlow::instructionNode(ssa.(SsaExplicitWrite).getDefinition().getRhs())
    }

    /** Gets a use of this SSA definition. */
    InstructionNode getAUse() {
      exists(BasicBlock bb, int i |
        result.asInstruction() = bb.getNode(i) and
        SsaImpl::ssaDefReachesRead(ssa.getSourceVariable(), ssa, bb, i) and
        SsaImpl::useAt(bb, i, ssa.getSourceVariable())
      )
    }

    /** Gets the program variable corresponding to this SSA definition. */
    SsaSourceVariable getSourceVariable() { result = ssa.getSourceVariable() }

    /** Gets this SSA definition. */
    SsaDefinition getDefinition() { result = ssa }

    override ControlFlow::Root getRoot() { result = SsaImpl::getSsaDefinitionRoot(ssa) }

    override BasicBlock getBasicBlock() { result = ssa.getBasicBlock() }

    override Type getType() { result = ssa.getSourceVariable().getType() }

    override string getNodeKind() { result = "SSA variable " + ssa.getSourceVariable().getName() }

    override string toString() { result = ssa.toString() }

    override Location getLocation() { result = ssa.getLocation() }
  }

  private module FunctionNode {
    /** A function, viewed as a node in a data flow graph. */
    abstract class Range extends Node {
      /** Gets the `i`th parameter of this function. */
      abstract ParameterNode getParameter(int i);

      /** Gets the name of this function, if it has one. */
      abstract string getName();

      /**
       * Gets the dataflow node holding the value of the receiver, if any.
       */
      abstract ReceiverNode getReceiver();

      /**
       * Gets a value returned by the given function via a return statement or an assignment to a
       * result variable.
       */
      abstract ResultNode getAResult();

      /**
       * Gets the function entity this node corresponds to.
       *
       * Note that this predicate has no result for function literals.
       */
      Function getFunction() { none() }
    }
  }

  /** A function, viewed as a node in a data flow graph. */
  class FunctionNode extends Node instanceof FunctionNode::Range {
    /** Gets the `i`th parameter of this function. */
    ParameterNode getParameter(int i) { result = super.getParameter(i) }

    /** Gets a parameter of this function. */
    ParameterNode getAParameter() { result = this.getParameter(_) }

    /** Gets the number of parameters declared on this function. */
    int getNumParameter() { result = count(this.getAParameter()) }

    /** Gets the name of this function, if it has one. */
    string getName() { result = super.getName() }

    /**
     * Gets the dataflow node holding the value of the receiver, if any.
     */
    ReceiverNode getReceiver() { result = super.getReceiver() }

    /**
     * Gets a value returned by the given function via a return statement or an assignment to a
     * result variable.
     */
    ResultNode getAResult() { result = super.getAResult() }

    /**
     * Gets the data-flow node corresponding to the `i`th result of this function.
     */
    ResultNode getResult(int i) { result = this.getAResult() and result.getIndex() = i }

    /**
     * Gets the function entity this node corresponds to.
     *
     * Note that this predicate has no result for function literals.
     */
    Function getFunction() { result = super.getFunction() }
  }

  /** A representation of a function that is declared in the module scope. */
  class GlobalFunctionNode extends FunctionNode::Range, MkGlobalFunctionNode {
    Function func;

    GlobalFunctionNode() { this = MkGlobalFunctionNode(func) }

    override ParameterNode getParameter(int i) {
      result = DataFlow::parameterNode(func.getParameter(i))
    }

    override string getName() { result = func.getName() }

    override Function getFunction() { result = func }

    override ReceiverNode getReceiver() {
      result = DataFlow::receiverNode(func.(Method).getReceiver())
    }

    override string getNodeKind() { result = "function " + func.getName() }

    override string toString() { result = "function " + func.getName() }

    override Location getLocation() { result = func.getLocation() }

    override ResultNode getAResult() {
      result.getRoot() = this.getFunction().(DeclaredFunction).getFuncDecl()
    }
  }

  /** A representation of the function that is defined by a function literal. */
  class FuncLitNode extends FunctionNode::Range, ExprNode {
    override FuncLit expr;

    override ParameterNode getParameter(int i) {
      result = DataFlow::parameterNode(expr.getParameter(i))
    }

    override string getName() { none() }

    override ReceiverNode getReceiver() { none() }

    override string toString() { result = "function literal" }

    override ResultNode getAResult() { result.getRoot() = this.getExpr() }
  }

  /**
   * An implicit varargs slice creation expression.
   *
   * A variadic function like `f(t1 T1, ..., Tm tm, A... x)` actually sees the
   * varargs parameter as a slice `[]A`. A call `f(t1, ..., tm, x1, ..., xn)`
   * desugars to `f(t1, ..., tm, []A{x1, ..., xn})`, and this node corresponds
   * to this implicit slice creation.
   */
  class ImplicitVarargsSlice extends Node, MkImplicitVarargsSlice {
    CallNode call;

    ImplicitVarargsSlice() { this = MkImplicitVarargsSlice(call.asInstruction()) }

    override ControlFlow::Root getRoot() { result = call.getRoot() }

    /** Gets the call containing this varargs slice creation argument. */
    CallNode getCallNode() { result = call }

    override Type getType() {
      exists(SignatureType t | t = call.getCall().getCalleeType() |
        result = t.getParameterType(t.getNumParameter() - 1)
      )
    }

    override string getNodeKind() { result = "implicit varargs slice" }

    override string toString() { result = "[]type{args}" }

    override Location getLocation() { result = call.getLocation() }
  }

  /**
   * Gets a possible target of call `cn`.class
   *
   * This is written explicitly like this instead of using `getCalleeNode().getAPredecessor*()`
   * or `result.getASuccessor*() = cn.getCalleeNode()` because the explicit form inhibits the
   * optimizer from combining this with other uses of `getASuccessor*()`, which can lead to
   * recursion through a magic side-condition if those other users call `getACallee()` and thus
   * pointless recomputation of `getACallee()` each recursive iteration.
   */
  private DataFlow::Node getACalleeSource(DataFlow::CallNode cn) {
    result = cn.getCalleeNode()
    or
    basicLocalFlowStep(result, getACalleeSource(cn))
    or
    jumpStep(result, getACalleeSource(cn))
    or
    additionalLambdaFlowStep(result, getACalleeSource(cn), _)
  }

  /** A data flow node that represents a call. */
  class CallNode extends ExprNode {
    override CallExpr expr;

    /**
     * Gets the declared target of this call, if it exists.
     *
     * This doesn't exist when a function is called via a variable.
     */
    Function getTarget() { result = expr.getTarget() }

    private DataFlow::Node getACalleeSource() { result = getACalleeSource(this) }

    /**
     * Gets the definition of a possible target of this call.
     *
     * For non-virtual calls, there is at most one possible call target (but there may be none if the
     * target has no declaration).
     *
     * For virtual calls, we look up possible targets in all types that implement the receiver
     * interface type.
     */
    overlay[global]
    Callable getACalleeIncludingExternals() {
      result = this.getACalleeWithoutVirtualDispatch()
      or
      exists(DataFlow::Node calleeSource | calleeSource = this.getACalleeSource() |
        exists(Method declared, Method actual |
          calleeSource = declared.getARead() and
          actual.implements(declared) and
          result.asFunction() = actual
        )
      )
    }

    /**
     * As `getACalleeIncludingExternals`, except excluding external functions (those for which
     * we lack a definition, such as standard library functions).
     */
    overlay[global]
    pragma[nomagic]
    FuncDef getACallee() { result = this.getACalleeIncludingExternals().getFuncDef() }

    /**
     * Gets the definition of a possible target of this call, excluding targets reachable via virtual dispatch.
     */
    Callable getACalleeWithoutVirtualDispatch() {
      result.asFunction() = this.getTarget()
      or
      exists(DataFlow::Node calleeSource | calleeSource = this.getACalleeSource() |
        result.asFuncLit() = calleeSource.asExpr()
        or
        calleeSource = result.asFunction().getARead()
      )
    }

    /**
     * Gets the name of the function, method or variable that is being called.
     *
     * Note that if we are calling a variable then this gets the variable name.
     * It does not attempt to get the name of the function or method that is
     * assigned to the variable. To do that, use
     * `getACalleeIncludingExternals().asFunction().getName()`.
     */
    string getCalleeName() { result = expr.getCalleeName() }

    /** Gets the data flow node specifying the function to be called. */
    Node getCalleeNode() {
      exists(DeferStmt d | d.getCall() = expr |
        result = DataFlow::instructionNode(IR::deferReadCalleeInstruction(d))
      )
      or
      not exists(DeferStmt d | d.getCall() = expr and exists(IR::deferReadCalleeInstruction(d))) and
      result = DataFlow::exprNode(CfgImpl::unwrapCallee(expr.getCalleeExpr()))
    }

    /** Gets the underlying call. */
    CallExpr getCall() { result = this.getExpr() }

    /**
     * Gets the `i`th argument of this call, where tuple extraction has been
     * done but arguments corresponding to a variadic parameter are still
     * considered separate.
     */
    Node getSyntacticArgument(int i) {
      exists(DeferStmt d | d.getCall() = expr |
        result = DataFlow::instructionNode(IR::deferReadArgInstruction(d, i))
      )
      or
      not exists(DeferStmt d | d.getCall() = expr) and
      if expr.getArgument(0).getType() instanceof TupleType
      then result = DataFlow::extractTupleElement(DataFlow::exprNode(expr.getArgument(0)), i)
      else
        result =
          rank[i + 1](Expr arg, int j |
            arg = expr.getArgument(j)
          |
            DataFlow::exprNode(arg) order by j
          )
    }

    /**
     * Gets a data flow node corresponding to an argument of this call, where
     * tuple extraction has been done but arguments corresponding to a variadic
     * parameter are still considered separate.
     */
    Node getASyntacticArgument() { result = this.getSyntacticArgument(_) }

    /**
     * Gets the data flow node corresponding to the `i`th argument of this call.
     *
     * Note that the first argument in calls to the built-in function `make` is a type, which is
     * not a data-flow node. It is skipped for the purposes of this predicate, so the (syntactically)
     * second argument becomes the first argument in terms of data flow.
     *
     * For calls of the form `f(g())` where `g` has multiple results, the arguments of the call to
     * `i` are the (implicit) element extraction nodes for the call to `g`.
     *
     * Returns a single `Node` corresponding to a variadic parameter. If there is no corresponding
     * argument with an ellipsis (`...`), then it is a `ImplicitVarargsSlice`. This is in contrast
     * to `getArgument` on `CallExpr`, which gets the syntactic arguments. Use
     * `getSyntacticArgument` to get that behavior.
     */
    Node getArgument(int i) {
      result = this.getSyntacticArgument(i) and
      not (expr.hasImplicitVarargs() and i >= expr.getCalleeType().getNumParameter() - 1)
      or
      i = expr.getCalleeType().getNumParameter() - 1 and
      result.(ImplicitVarargsSlice).getCallNode() = this
    }

    /** Gets the data flow node corresponding to an argument of this call. */
    Node getAnArgument() { result = this.getArgument(_) }

    /** Gets the number of arguments of this call, if it can be determined. */
    int getNumArgument() { result = count(this.getAnArgument()) }

    /**
     * Gets the 'i'th argument without an ellipsis after it which is passed to
     * the varargs parameter of the target of this call (if there is one).
     */
    Node getImplicitVarargsArgument(int i) {
      i >= 0 and
      expr.hasImplicitVarargs() and
      exists(int lastParamIndex | lastParamIndex = expr.getCalleeType().getNumParameter() - 1 |
        result = this.getSyntacticArgument(lastParamIndex + i)
      )
    }

    /**
     * Gets an argument without an ellipsis after it which is passed to
     * the varargs parameter of the target of this call (if there is one).
     */
    Node getAnImplicitVarargsArgument() { result = this.getImplicitVarargsArgument(_) }

    /** Gets a function passed as the `i`th argument of this call. */
    FunctionNode getCallback(int i) { result.getASuccessor*() = this.getArgument(i) }

    /**
     * Gets the data-flow node corresponding to the `i`th result of this call.
     *
     * If there is a single result then it is considered to be the 0th result.
     */
    Node getResult(int i) {
      i = 0 and result = this.getResult()
      or
      result = DataFlow::extractTupleElement(this, i)
    }

    /**
     * Gets the data-flow node corresponding to the result of this call.
     *
     * Note that this predicate is not defined for calls with multiple results; use the one-argument
     * variant `getResult(i)` for such calls.
     */
    Node getResult() { not this.getType() instanceof TupleType and result = this }

    /** Gets a result of this call. */
    Node getAResult() { result = this.getResult(_) }

    /**
     * Gets the data flow node corresponding to the receiver of this call, if any.
     *
     * When a method value is assigned to a variable then when it is called it
     * looks like a function call, as in the following example.
     *
     * ```go
     * file, _ := os.Open("test.txt")
     * f := file.Close
     * f()
     * ```
     *
     * In this case we use local flow to try to find the receiver (`file` in
     * the  above example).
     */
    Node getReceiver() {
      exists(DeferStmt d | d.getCall() = expr |
        result = DataFlow::instructionNode(IR::deferReadReceiverInstruction(d))
      )
      or
      not exists(DeferStmt d | d.getCall() = expr and exists(IR::deferReadReceiverInstruction(d))) and
      result = this.getACalleeSource().(MethodReadNode).getReceiver()
    }

    /** Holds if this call has an ellipsis after its last argument. */
    predicate hasEllipsis() { expr.hasEllipsis() }
  }

  /**
   * A data flow node that represents a direct call to a method.
   *
   * When a method value is assigned to a variable then when it is called it
   * syntactically looks like a function call, as in the following example.
   *
   * ```go
   * file, _ := os.Open("test.txt")
   * f := file.Close
   * f()
   * ```
   *
   * In this case it will not be considered a `MethodCallNode`.
   */
  class MethodCallNode extends CallNode {
    MethodCallNode() { expr.getTarget() instanceof Method }

    override Method getTarget() { result = expr.getTarget() }

    override MethodDecl getACallee() { result = super.getACallee() }
  }

  /** A representation of a parameter initialization. */
  abstract class ParameterNode extends DataFlow::Node {
    /** Holds if this node initializes the `i`th parameter of `c`. */
    abstract predicate isParameterOf(DataFlowCallable c, int i);

    /** Gets the callable that this parameter belongs to. */
    DataFlowCallable getCallable() { this.isParameterOf(result, _) }

    /** Gets this parameter's position. */
    int getPosition() { this.isParameterOf(_, result) }
  }

  /**
   * A summary node which represents a parameter in a function which doesn't
   * already have a parameter nodes.
   */
  class SummarizedParameterNode extends ParameterNode, FlowSummaryNode {
    SummarizedParameterNode() {
      FlowSummaryImpl::Private::summaryParameterNode(this.getSummaryNode(), _)
    }

    private int getPos() {
      FlowSummaryImpl::Private::summaryParameterNode(this.getSummaryNode(), result)
    }

    // There are no AST representations of summarized parameter nodes
    override ControlFlow::Root getRoot() { none() }

    override string getNodeKind() { result = "external parameter node" }

    override Type getType() {
      result =
        this.getSummarizedCallable()
            .getType()
            .getParameterType(pragma[only_bind_into](this.getPos()))
      or
      this.getPos() = -1 and
      result = this.getSummarizedCallable().asFunction().(Method).getReceiverType()
    }

    override predicate isParameterOf(DataFlowCallable call, int idx) {
      this.getSummarizedCallable() = call.asSummarizedCallable() and this.getPos() = idx
    }
  }

  /** A parameter initialization defined in source, via either an SSA node or an instruction. */
  private class SourceParameterNode extends ParameterNode {
    Parameter parm;

    SourceParameterNode() {
      exists(IR::InitParameterInstruction insn |
        insn = this.(InstructionNode).asInstruction() and
        insn = IR::initParamInstruction(parm) and
        not exists(SsaExplicitWrite ssa | ssa.getDefinition() = insn)
      )
      or
      this.(SsaNode).getDefinition().(SsaParameterInit).getParameter() = parm
    }

    /** Gets the parameter this node initializes. */
    override Parameter asParameter() { result = parm }

    override predicate isParameterOf(DataFlowCallable c, int i) {
      parm.isParameterOf(c.asCallable().getFuncDef(), i)
    }
  }

  /**
   * A parameter initialization without a live SSA definition.
   *
   * This includes unused parameters and parameters whose only reads are inside closures.
   */
  class UnusedParameterNode extends SourceParameterNode, InstructionNode {
    override IR::InitParameterInstruction insn;
  }

  /** A representation of a parameter initialization, defined in source via an SSA node. */
  class SsaParameterNode extends SourceParameterNode, SsaNode {
    override SsaParameterInit ssa;
  }

  /**
   * A receiver initialization, represented by either an SSA node or a parameter
   * initialization instruction.
   */
  class ReceiverNode extends SourceParameterNode {
    override ReceiverVariable parm;

    /** Gets the receiver variable this node initializes. */
    ReceiverVariable asReceiverVariable() { result = parm }

    /** Holds if this node initializes the receiver variable of `m`. */
    predicate isReceiverOf(MethodDecl m) { parm.isReceiverOf(m) }
  }

  /**
   * Gets an instruction from which `insn` is read in a single `readStep`
   * (pointer dereference, field or element read, or channel receive).
   */
  private IR::Instruction getAccessPathPredecessorInsn(IR::Instruction insn) {
    exists(Expr e1, Expr e2 |
      insn = IR::evalExprInstruction(e1) and result = IR::evalExprInstruction(e2.stripParens())
    |
      e2 = e1.(DerefExpr).getOperand() or
      e2 = e1.(StarExpr).getBase() or
      e2 = e1.(RecvExpr).getOperand()
    )
    or
    exists(Expr e |
      insn = IR::implicitDerefInstruction(e) and result = IR::evalExprInstruction(e.stripParens())
    )
    or
    result = insn.(IR::ComponentReadInstruction).getBase()
  }

  /**
   * Holds if `insn` is the instruction saved at `defer` registration for an
   * argument or receiver of `d`.
   */
  predicate isDeferSavedArgOrReceiver(DeferStmt d, IR::Instruction insn) {
    exists(IR::DeferReadInstruction invInsn |
      (
        invInsn instanceof IR::DeferReadArgInstruction or
        invInsn instanceof IR::DeferReadReceiverInstruction
      ) and
      invInsn.getDeferStmt() = d and
      insn = invInsn.getSavedInstruction()
    )
  }

  /**
   * Holds if `insn` lies on the access path of an instruction saved at `defer`
   * registration for an argument or receiver of `d`.
   */
  predicate isOnDeferSavedAccessPath(DeferStmt d, IR::Instruction insn) {
    isDeferSavedArgOrReceiver(d, insn)
    or
    exists(IR::Instruction succ | isOnDeferSavedAccessPath(d, succ) |
      insn = getAccessPathPredecessorInsn(succ)
      or
      exists(AddressExpr ae |
        succ = IR::evalExprInstruction(ae) and
        insn = IR::evalExprInstruction(ae.getOperand().stripParens())
      )
    )
  }

  /**
   * Holds if `tp` is a type that may (directly or indirectly) reference a memory location.
   *
   * If a value with a mutable type is passed to a function, the function could potentially
   * mutate it or something it points to.
   */
  predicate mutableType(Type tp) {
    exists(Type underlying | underlying = tp.getUnderlyingType() |
      not underlying instanceof BoolType and
      not underlying instanceof NumericType and
      not underlying instanceof StringType and
      not underlying instanceof LiteralType
    )
  }

  /**
   * A node associated with an object after an operation that might have
   * changed its state.
   *
   * This can be either the argument to a callable after the callable returns
   * (which might have mutated the argument), or the qualifier of a field after
   * an update to the field.
   *
   * Nodes corresponding to AST elements, for example `ExprNode`, usually refer
   * to the value before the update with the exception of `ClassInstanceExpr`,
   * which represents the value after the constructor has run.
   */
  abstract class PostUpdateNode extends Node {
    /**
     * Gets the node before the state update.
     */
    abstract Node getPreUpdateNode();
  }

  private predicate insnDirectlyHasSyncPostUpdateNode(IR::Instruction insn) {
    exists(CallExpr call |
      not exists(DeferStmt d | d.getCall() = call) and
      isLambdaCall(call) and
      insn = IR::evalExprInstruction(CfgImpl::unwrapCallee(call.getCalleeExpr()))
    )
    or
    exists(AddressExpr ae |
      not isOnDeferSavedAccessPath(_, IR::evalExprInstruction(ae)) and
      (
        insn = IR::evalExprInstruction(ae) or
        insn = IR::evalExprInstruction(ae.getOperand().stripParens())
      )
    )
    or
    (
      exists(CallExpr ce | not exists(DeferStmt d | d.getCall() = ce) |
        ce.getArgument(0).stripParens().getType() instanceof TupleType and
        insn = IR::extractTupleElement(IR::evalExprInstruction(ce.getArgument(0).stripParens()), _)
        or
        not ce.getArgument(0).stripParens().getType() instanceof TupleType and
        insn = IR::evalExprInstruction(ce.getAnArgument().stripParens())
      )
      or
      // Receiver of a non-deferred method call
      exists(CallExpr call, IR::MethodReadInstruction methodRead |
        not exists(DeferStmt d | d.getCall() = call) and
        methodRead = IR::evalExprInstruction(call.getCalleeExpr().stripParens()) and
        insn = methodRead.getReceiver()
      )
    ) and
    mutableType(insn.getResultType())
    or
    exists(Write w | w.writesComponentInstruction(insn, _))
    or
    insn = any(Write w).getLhs().(IR::PointerTarget).getBase()
    or
    insn = IR::evalExprInstruction(any(SendStmt s).getChannel().stripParens())
  }

  private predicate insnDirectlyHasDeferredPostUpdateNode(IR::Instruction insn) {
    exists(DeferStmt d |
      isLambdaCall(d.getCall()) and
      insn = IR::deferReadCalleeInstruction(d)
    )
    or
    exists(AddressExpr ae |
      isOnDeferSavedAccessPath(_, IR::evalExprInstruction(ae)) and
      (
        insn = IR::evalExprInstruction(ae) or
        insn = IR::evalExprInstruction(ae.getOperand().stripParens())
      )
    )
    or
    (
      insn = IR::deferReadArgInstruction(_, _)
      or
      insn = IR::deferReadReceiverInstruction(_)
      or
      isDeferSavedArgOrReceiver(_, insn)
    ) and
    mutableType(insn.getResultType())
  }

  /**
   * Holds if `insn` has a post-update node for a state update that occurs
   * synchronously when `insn` is evaluated.
   */
  private predicate insnHasSyncPostUpdateNode(IR::Instruction insn) {
    insnDirectlyHasSyncPostUpdateNode(insn)
    or
    exists(IR::Instruction succ |
      insnHasSyncPostUpdateNode(succ) and
      insn = getAccessPathPredecessorInsn(succ)
    )
  }

  cached
  private module PostUpdateCached {
    /** Holds if the node corresponding to `insn` has a post-update node. */
    cached
    predicate insnHasPostUpdateNode(IR::Instruction insn) {
      insnHasSyncPostUpdateNode(insn)
      or
      insnDirectlyHasDeferredPostUpdateNode(insn)
      or
      exists(IR::Instruction succ |
        insnHasPostUpdateNode(succ) and
        insn = getAccessPathPredecessorInsn(succ)
      )
    }

    /**
     * Holds if `insn` has a post-update node only for a deferred call, and not
     * for a synchronous state update when `insn` is evaluated.
     */
    cached
    predicate insnHasOnlyDeferredPostUpdateNode(IR::Instruction insn) {
      insnHasPostUpdateNode(insn) and
      not insnHasSyncPostUpdateNode(insn)
    }
  }

  import PostUpdateCached

  private class DefaultPostUpdateNode extends PostUpdateNode, MkDefaultPostUpdateNode {
    Node preupd;

    DefaultPostUpdateNode() { this = MkDefaultPostUpdateNode(preupd.asInstruction()) }

    override Node getPreUpdateNode() { result = preupd }

    override ControlFlow::Root getRoot() { result = preupd.getRoot() }

    override Type getType() { result = preupd.getType() }

    override string getNodeKind() { result = "post-update node" }

    override string toString() { result = preupd.toString() + " [postupdate]" }

    override Location getLocation() { result = preupd.getLocation() }
  }

  /**
   * A data-flow node that occurs as an argument in a call, including receiver and closure arguments.
   */
  class ArgumentNode extends Node {
    CallNode c;
    int i;

    ArgumentNode() { this = getArgument(c, i) }

    /**
     * Holds if this argument occurs at the given position in the given call.
     *
     * The receiver argument has index `-1`. The closure object of a call through
     * a function value has index `-2`.
     *
     * Note that we currently do not track receiver arguments into calls to interface methods.
     */
    predicate argumentOf(CallExpr call, int pos) {
      call = c.asExpr() and
      pos = i
    }

    /**
     * Gets the `CallNode` this is an argument to.
     */
    CallNode getCall() { result = c }

    /**
     * Gets this argument's position.
     */
    int getPosition() { result = i }

    /**
     * Gets a data-flow node for a syntactic argument corresponding to this
     * argument. If this argument is not an implicit varargs slice then this
     * will just be the argument itself. If this argument is an implicit
     * varargs slice then this will be a data-flow node that for an argument
     * that is stored in the implicit varargs slice.
     */
    Node getACorrespondingSyntacticArgument() {
      not this instanceof DataFlow::ImplicitVarargsSlice and
      result = this
      or
      this instanceof DataFlow::ImplicitVarargsSlice and
      result = c.getAnImplicitVarargsArgument()
    }
  }

  /**
   * A node whose value is returned as a result from a function.
   *
   * If the function declares named result variables or contains `defer`
   * statements, this is a synthetic instruction node reading the result at
   * function exit after deferred calls have run. Otherwise, this is a node
   * corresponding to an expression in a `return` statement.
   */
  class ResultNode extends InstructionNode {
    int i;

    ResultNode() {
      exists(FuncDef fd |
        // If the function has named result variables or `defer` statements,
        // the result-read instructions at function exit are the result nodes.
        // Otherwise, the returned expressions are the result nodes.
        not exists(fd.getAResultVar()) and
        not CfgImpl::funcHasDefer(fd) and
        exists(IR::ReturnInstruction ret | ret.getRoot() = fd | insn = ret.getResult(i))
        or
        insn.(IR::ReadResultInstruction).reads(fd.getResultVar(i))
        or
        exists(IR::ReadUnnamedResultInstruction rr |
          insn = rr and
          rr.getFunction() = fd and
          rr.getIndex() = i
        )
      )
    }

    /** Gets the index of this result among all results of the function. */
    int getIndex() { result = i }
  }

  /**
   * A data-flow node that reads the value of a variable, constant, field or array element,
   * or refers to a function.
   */
  class ReadNode extends InstructionNode {
    override IR::ReadInstruction insn;

    /**
     * Holds if this data-flow node evaluates to value of `v`, which is a value entity, that is, a
     * constant, variable, field, function, or method.
     */
    predicate reads(ValueEntity v) { insn.reads(v) }

    /**
     * Holds if this data-flow node reads the value of SSA definition `def`.
     */
    predicate readsSsaDefinition(SsaDefinition def) {
      exists(SsaNode ssa | ssa.getDefinition() = def and this = ssa.getAUse())
    }

    /**
     * DEPRECATED: Use `readsSsaDefinition` instead.
     *
     * Holds if this data-flow node reads the value of SSA variable `v`.
     */
    deprecated predicate readsSsaVariable(SsaVariable v) { this.readsSsaDefinition(v) }

    /**
     * Holds if this data-flow node reads the value of field `f` on the value of `base` or its
     * implicit dereference.
     *
     * For example, for the field read `x.width`, `base` is either the data-flow node corresponding
     * to `x` or (if `x` is a pointer) the data-flow node corresponding to the implicit dereference
     * `*x`, and `f` is the field referenced by `width`.
     */
    predicate readsField(Node base, Field f) {
      insn.readsField(base.asInstruction(), f)
      or
      insn.readsField(IR::implicitDerefInstruction(base.asExpr()), f)
    }

    /**
     * Holds if this data-flow node reads the value of field `package.type.field` on the value of `base` or its
     * implicit dereference.
     *
     * For example, for the field read `x.width`, `base` is either the data-flow node corresponding
     * to `x` or (if `x` is a pointer) the data-flow node corresponding to the implicit dereference
     * `*x`, and `x` has the type `package.type`.
     */
    predicate readsField(Node base, string package, string type, string field) {
      exists(Field f | f.hasQualifiedName(package, type, field) | this.readsField(base, f))
    }

    /**
     * Holds if this data-flow node looks up method `m` on the value of `receiver` or its implicit
     * dereference.
     *
     * For example, for the method read `x.area`, `receiver` is either the data-flow node corresponding
     * to `x` or (if `x` is a pointer) the data-flow node corresponding to the implicit dereference
     * `*x`, and `m` is the method referenced by `area`.
     */
    predicate readsMethod(Node receiver, Method m) {
      insn.readsMethod(receiver.asInstruction(), m)
      or
      insn.readsMethod(IR::implicitDerefInstruction(receiver.asExpr()), m)
    }

    /**
     * Holds if this data-flow node looks up method `package.type.name` on the value of `receiver`
     * or its implicit dereference.
     *
     * For example, for the method read `x.name`, `receiver` is either the data-flow node corresponding
     * to `x` or (if `x` is a pointer) the data-flow node corresponding to the implicit dereference
     * `*x`, and `package.type` is a type of `x` that defines a method named `name`.
     */
    predicate readsMethod(Node receiver, string package, string type, string name) {
      exists(Method m | m.hasQualifiedName(package, type, name) | this.readsMethod(receiver, m))
    }

    /**
     * Holds if this data-flow node reads the value of element `index` on the value of `base` or its
     * implicit dereference.
     *
     * For example, for the element read `xs[i]`, `base` is either the data-flow node corresponding
     * to `xs` or (if `xs` is a pointer) the data-flow node corresponding to the implicit dereference
     * `*xs`, and `index` is the data-flow node corresponding to `i`.
     */
    predicate readsElement(Node base, Node index) {
      insn.readsElement(base.asInstruction(), index.asInstruction())
      or
      insn.readsElement(IR::implicitDerefInstruction(base.asExpr()), index.asInstruction())
    }
  }

  /**
   * A data-flow node that reads the value of a field from a struct, or an element from an array, slice, map or string.
   */
  class ComponentReadNode extends ReadNode {
    override IR::ComponentReadInstruction insn;

    /** Gets the data-flow node representing the base from which the field or element is read. */
    Node getBase() { result = DataFlow::instructionNode(insn.getBase()) }
  }

  /**
   * A data-flow node that reads an element of an array, map, slice or string.
   */
  class ElementReadNode extends ComponentReadNode {
    override IR::ElementReadInstruction insn;

    /** Gets the data-flow node representing the index of the element being read. */
    Node getIndex() { result = DataFlow::instructionNode(insn.getIndex()) }

    /** Holds if this data-flow node reads element `index` of `base`. */
    predicate reads(Node base, Node index) { this.readsElement(base, index) }
  }

  /**
   * A data-flow node that extracts a substring or slice from a string, array, pointer to array,
   * or slice.
   */
  class SliceNode extends InstructionNode {
    override IR::SliceInstruction insn;

    /** Gets the base of this slice node. */
    Node getBase() { result = DataFlow::instructionNode(insn.getBase()) }

    /** Gets the lower bound of this slice node. */
    Node getLow() { result = DataFlow::instructionNode(insn.getLow()) }

    /** Gets the upper bound of this slice node. */
    Node getHigh() { result = DataFlow::instructionNode(insn.getHigh()) }

    /** Gets the maximum of this slice node. */
    Node getMax() { result = DataFlow::instructionNode(insn.getMax()) }
  }

  /**
   * A data-flow node which exists solely to model the value flow from array
   * elements of the base of a `SliceNode` to array elements of the `SliceNode`
   * itself.
   */
  class SliceElementNode extends Node, MkSliceElementNode {
    IR::SliceInstruction si;

    SliceElementNode() { this = MkSliceElementNode(si.getExpr()) }

    override ControlFlow::Root getRoot() { result = this.getSliceNode().getRoot() }

    override Type getType() {
      result = si.getResultType().(ArrayType).getElementType() or
      result = si.getResultType().(SliceType).getElementType()
    }

    override string getNodeKind() { result = "slice element node" }

    override string toString() { result = "slice element node" }

    override Location getLocation() { result = si.getLocation() }

    /** Gets the `SliceNode` which this node relates to. */
    SliceNode getSliceNode() { result = DataFlow::instructionNode(si) }
  }

  /**
   * A data-flow node corresponding to an expression with a binary operator.
   */
  class BinaryOperationNode extends Node {
    Node left;
    Node right;
    string op;

    BinaryOperationNode() {
      exists(BinaryExpr bin | bin = this.asExpr() |
        left = DataFlow::exprNode(bin.getLeftOperand()) and
        right = DataFlow::exprNode(bin.getRightOperand()) and
        op = bin.getOperator()
      )
      or
      exists(IR::EvalCompoundAssignRhsInstruction rhs, CompoundAssignStmt assgn, string o |
        rhs = this.asInstruction() and assgn = rhs.getAssignment() and o = assgn.getOperator()
      |
        left = DataFlow::exprNode(assgn.getLhs()) and
        right = DataFlow::exprNode(assgn.getRhs()) and
        op = o.substring(0, o.length() - 1)
      )
    }

    /** Holds if this operation may have observable side effects. */
    predicate mayHaveSideEffects() { this.asExpr().mayHaveOwnSideEffects() }

    /** Gets the left operand of this operation. */
    Node getLeftOperand() { result = left }

    /** Gets the right operand of this operation. */
    Node getRightOperand() { result = right }

    /** Gets an operand of this operation. */
    Node getAnOperand() { result = left or result = right }

    /** Gets the operator of this operation. */
    string getOperator() { result = op }

    /** Holds if `x` and `y` are the operands of this operation, in either order. */
    predicate hasOperands(Node x, Node y) {
      x = this.getAnOperand() and
      y = this.getAnOperand() and
      x != y
    }
  }

  /**
   * A data-flow node corresponding to an expression with a unary operator.
   */
  class UnaryOperationNode extends InstructionNode {
    UnaryOperationNode() {
      this.asExpr() instanceof UnaryExpr
      or
      this.asExpr() instanceof StarExpr
      or
      insn instanceof IR::EvalImplicitDerefInstruction
    }

    /** Holds if this operation may have observable side effects. */
    predicate mayHaveSideEffects() {
      this.asExpr().mayHaveOwnSideEffects()
      or
      insn instanceof IR::EvalImplicitDerefInstruction
    }

    /** Gets the operand of this operation. */
    Node getOperand() {
      result = DataFlow::exprNode(this.asExpr().(UnaryExpr).getOperand())
      or
      result = DataFlow::exprNode(this.asExpr().(StarExpr).getBase())
      or
      result = DataFlow::exprNode(insn.(IR::EvalImplicitDerefInstruction).getOperand())
    }

    /** Gets the operator of this operation. */
    string getOperator() {
      result = this.asExpr().(UnaryExpr).getOperator()
      or
      this.asExpr() instanceof StarExpr and
      result = "*"
      or
      insn instanceof IR::EvalImplicitDerefInstruction and
      result = "*"
    }
  }

  /**
   * A data-flow node that dereferences a pointer.
   */
  class PointerDereferenceNode extends UnaryOperationNode {
    PointerDereferenceNode() {
      this.asExpr() instanceof StarExpr
      or
      this.asExpr() instanceof DerefExpr
      or
      insn instanceof IR::EvalImplicitDerefInstruction
    }
  }

  /**
   * A data-flow node that takes the address of a memory location.
   */
  class AddressOperationNode extends UnaryOperationNode, ExprNode {
    override AddressExpr expr;
  }

  /**
   * A data-flow node that reads the value of a field.
   */
  class FieldReadNode extends ComponentReadNode {
    override IR::FieldReadInstruction insn;

    /** Gets the field this node reads. */
    Field getField() { result = insn.getField() }

    /** Gets the name of the field this node reads. */
    string getFieldName() { result = this.getField().getName() }
  }

  /**
   * A data-flow node that refers to a method.
   */
  class MethodReadNode extends ReadNode {
    override IR::MethodReadInstruction insn;

    /** Gets the receiver node on which the method is referenced. */
    Node getReceiver() { result = DataFlow::instructionNode(insn.getReceiver()) }

    /** Gets the method this node refers to. */
    Method getMethod() { result = insn.getMethod() }

    /** Gets the name of the method this node refers to. */
    string getMethodName() { result = this.getMethod().getName() }
  }

  /**
   * A data-flow node performing a relational comparison using `<`, `<=`, `>` or `>=`.
   */
  class RelationalComparisonNode extends BinaryOperationNode, ExprNode {
    override RelationalComparisonExpr expr;

    /** Holds if this comparison evaluates to `outcome` iff `lesser <= greater + bias`. */
    predicate leq(boolean outcome, Node lesser, Node greater, int bias) {
      outcome = true and
      lesser = DataFlow::exprNode(expr.getLesserOperand()) and
      greater = DataFlow::exprNode(expr.getGreaterOperand()) and
      (if expr.isStrict() then bias = -1 else bias = 0)
      or
      outcome = false and
      lesser = DataFlow::exprNode(expr.getGreaterOperand()) and
      greater = DataFlow::exprNode(expr.getLesserOperand()) and
      (if expr.isStrict() then bias = 0 else bias = -1)
    }
  }

  /**
   * A data-flow node performing an equality test using `==` or `!=`.
   */
  class EqualityTestNode extends BinaryOperationNode, ExprNode {
    override EqualityTestExpr expr;

    /** Holds if this comparison evaluates to `outcome` iff `lhs == rhs`. */
    predicate eq(boolean outcome, Node lhs, Node rhs) {
      outcome = expr.getPolarity() and
      expr.hasOperands(lhs.asExpr(), rhs.asExpr())
    }

    /** Gets the polarity of this equality test, that is, `true` for `==` and `false` for `!=`. */
    boolean getPolarity() { result = expr.getPolarity() }
  }

  /**
   * A data-flow node performing a type cast using either a type conversion
   * or an assertion.
   */
  class TypeCastNode extends ExprNode {
    TypeCastNode() {
      expr instanceof TypeAssertExpr
      or
      expr instanceof ConversionExpr
    }

    /**
     * Gets the type being converted to. Note this differs from `this.getType()` for
     * `TypeAssertExpr`s that return a (result, ok) tuple.
     */
    Type getResultType() {
      if this.getType() instanceof TupleType
      then result = this.getType().(TupleType).getComponentType(0)
      else result = this.getType()
    }

    /** Gets the operand of the type cast. */
    DataFlow::Node getOperand() {
      result.asExpr() = expr.(TypeAssertExpr).getExpr()
      or
      result.asExpr() = expr.(ConversionExpr).getOperand()
    }
  }

  /**
   * A data-flow node representing an element of an array, map, slice or string defined from `range` statement.
   *
   * Example: in `_, x := range y { ... }`, this represents the `Node` that extracts the element from the
   * range statement, which will flow to `x`.
   */
  class RangeElementNode extends Node {
    DataFlow::Node base;

    RangeElementNode() {
      exists(IR::ExtractTupleElementInstruction extract | extract = this.asInstruction() |
        extract.extractsElement(_, 1) and
        extract.getBase().(IR::GetNextEntryInstruction).getDomain() = base.asInstruction()
      )
    }

    /** Gets the data-flow node representing the base from which the element is read. */
    DataFlow::Node getBase() { result = base }
  }

  /**
   * A data-flow node representing an index of an array, map, slice or string defined from `range` statement.
   *
   * Example: in `i, _ := range y { ... }`, this represents the `Node` that extracts the index from the
   * range statement, which will flow to `i`.
   */
  class RangeIndexNode extends Node {
    DataFlow::Node base;

    RangeIndexNode() {
      // when there is a comma, as in `i, x := range y { ... }`
      exists(IR::ExtractTupleElementInstruction extract |
        this.asInstruction() = extract and
        extract.extractsElement(_, 0) and
        extract.getBase().(IR::GetNextEntryInstruction).getDomain() = base.asInstruction()
      )
      or
      // when there is no comma, as in `i := range y { ... }`
      not exists(IR::ExtractTupleElementInstruction extract |
        extract.getBase() = this.asInstruction()
      ) and
      base.asInstruction() = this.asInstruction().(IR::GetNextEntryInstruction).getDomain()
    }

    /** Gets the data-flow node representing the base from which the element is read. */
    DataFlow::Node getBase() { result = base }
  }
}

private import Public

class SummaryPostUpdateNode extends FlowSummaryNode, PostUpdateNode {
  private FlowSummaryNode pre;

  SummaryPostUpdateNode() {
    FlowSummaryImpl::Private::summaryPostUpdateNode(this.getSummaryNode(), pre.getSummaryNode())
  }

  override Node getPreUpdateNode() { result = pre }
}
