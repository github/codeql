/** Provides functionality for inferring types. */

private import codeql.util.Boolean
private import codeql.util.Option
private import rust
private import codeql.rust.internal.PathResolution
private import Type
private import TypeAbstraction
private import TypeAbstraction as TA
private import Type as T
private import TypeMention
private import codeql.rust.internal.typeinference.DerefChain
private import FunctionType
private import FunctionOverloading as FunctionOverloading
private import BlanketImplementation as BlanketImplementation
private import codeql.rust.elements.internal.VariableImpl::Impl as VariableImpl
private import codeql.typeinference.internal.TypeInference
private import codeql.rust.frameworks.stdlib.Stdlib
private import codeql.rust.frameworks.stdlib.Builtins as Builtins
private import codeql.rust.elements.internal.CallExprImpl::Impl as CallExprImpl
private import utils.test.InlineExpectationsTest

class Type = T::Type;

private module Input1 implements InputSig1<Location> {
  private import Type as T
  private import codeql.rust.elements.internal.generated.Raw
  private import codeql.rust.elements.internal.generated.Synth

  class Type = T::Type;

  class PseudoType = T::PseudoType;

  class TypeParameter = T::TypeParameter;

  class TypeAbstraction = TA::TypeAbstraction;

  int getTypeParameterId(TypeParameter tp) {
    CachedStage::ref() and
    tp =
      rank[result](TypeParameter tp0, int kind, int id1, int id2 |
        kind = 1 and
        id1 = idOfTypeParameterAstNode(tp0.(DynTraitTypeParameter).getTrait()) and
        id2 =
          idOfTypeParameterAstNode([
              tp0.(DynTraitTypeParameter).getTypeParam().(AstNode),
              tp0.(DynTraitTypeParameter).getTypeAlias()
            ])
        or
        kind = 2 and
        id1 = idOfTypeParameterAstNode(tp0.(ImplTraitTypeParameter).getImplTraitTypeRepr()) and
        id2 = idOfTypeParameterAstNode(tp0.(ImplTraitTypeParameter).getTypeParam())
        or
        kind = 3 and
        id1 = idOfTypeParameterAstNode(tp0.(AssociatedTypeTypeParameter).getTrait()) and
        id2 = idOfTypeParameterAstNode(tp0.(AssociatedTypeTypeParameter).getTypeAlias())
        or
        kind = 4 and
        id1 = idOfTypeParameterAstNode(tp0.(TypeParamAssociatedTypeTypeParameter).getTypeParam()) and
        id2 = idOfTypeParameterAstNode(tp0.(TypeParamAssociatedTypeTypeParameter).getTypeAlias())
        or
        kind = 5 and
        id1 = 0 and
        exists(AstNode node | id2 = idOfTypeParameterAstNode(node) |
          node = tp0.(TypeParamTypeParameter).getTypeParam() or
          node = tp0.(SelfTypeParameter).getTrait() or
          node = tp0.(ImplTraitTypeTypeParameter).getImplTraitTypeRepr()
        )
      |
        tp0 order by kind, id1, id2
      )
  }
}

private import Input1

private module M1 = Make1<Location, Input1>;

import M1

predicate getTypePathLimit = Input1::getTypePathLimit/0;

predicate getTypeParameterId = Input1::getTypeParameterId/1;

class TypePath = M1::TypePath;

module TypePath = M1::TypePath;

/**
 * Provides shared logic for implementing `InputSig2<PreTypeMention>` and
 * `InputSig2<TypeMention>`.
 */
private module Input2Common {
  AstNode getATypeParameterConstraint(TypeParameter tp) {
    result = tp.(TypeParamTypeParameter).getTypeParam().getATypeBound().getTypeRepr() or
    result = tp.(SelfTypeParameter).getTrait() or
    result =
      tp.(ImplTraitTypeTypeParameter)
          .getImplTraitTypeRepr()
          .getTypeBoundList()
          .getABound()
          .getTypeRepr()
  }

  /**
   * Use the constraint mechanism in the shared type inference library to
   * support traits. In Rust `constraint` is always a trait.
   *
   * See the documentation of `conditionSatisfiesConstraint` in the shared type
   * inference module for more information.
   */
  predicate conditionSatisfiesConstraint(
    TypeAbstraction abs, AstNode condition, AstNode constraint, boolean transitive
  ) {
    // `impl` blocks implementing traits
    transitive = false and
    exists(Impl impl |
      abs = impl and
      condition = impl.getSelfTy() and
      constraint = impl.getTraitTy()
    )
    or
    transitive = true and
    (
      // supertraits
      exists(Trait trait |
        abs = trait and
        condition = trait and
        constraint = trait.getATypeBound().getTypeRepr()
      )
      or
      // trait bounds on type parameters
      exists(TypeParam param |
        abs = param.getATypeBound() and
        condition = param and
        constraint = abs.(TypeBound).getTypeRepr()
      )
      or
      // the implicit `Self` type parameter satisfies the trait
      exists(SelfTypeParameterMention self |
        abs = self and
        condition = self and
        constraint = self.getTrait()
      )
      or
      exists(ImplTraitTypeRepr impl |
        abs = impl and
        condition = impl and
        constraint = impl.getTypeBoundList().getABound().getTypeRepr()
      )
      or
      // a `dyn Trait` type implements `Trait`. See the comment on
      // `DynTypeBoundListMention` for further details.
      exists(DynTraitTypeRepr object |
        abs = object and
        condition = object.getTypeBoundList() and
        constraint = object.getTrait()
      )
    )
  }

  predicate typeParameterIsFunctionallyDetermined(TypeParameter tp) {
    tp instanceof AssociatedTypeTypeParameter
  }
}

private module PreInput2 implements InputSig2<PreTypeMention> {
  PreTypeMention getATypeParameterConstraint(TypeParameter tp) {
    result = Input2Common::getATypeParameterConstraint(tp)
  }

  predicate conditionSatisfiesConstraint(
    TypeAbstraction abs, PreTypeMention condition, PreTypeMention constraint, boolean transitive
  ) {
    Input2Common::conditionSatisfiesConstraint(abs, condition, constraint, transitive)
  }

  predicate typeAbstractionHasAmbiguousConstraintAt(
    TypeAbstraction abs, Type constraint, TypePath path
  ) {
    FunctionOverloading::preImplHasAmbiguousSiblingAt(abs, constraint.(TraitType).getTrait(), path)
  }

  predicate typeParameterIsFunctionallyDetermined =
    Input2Common::typeParameterIsFunctionallyDetermined/1;
}

/** Provides an instantiation of the shared type inference library for `PreTypeMention`s. */
module PreM2 = Make2<PreTypeMention, PreInput2>;

private module Input2 implements InputSig2<TypeMention> {
  TypeMention getATypeParameterConstraint(TypeParameter tp) {
    result = Input2Common::getATypeParameterConstraint(tp)
  }

  predicate conditionSatisfiesConstraint(
    TypeAbstraction abs, TypeMention condition, TypeMention constraint, boolean transitive
  ) {
    Input2Common::conditionSatisfiesConstraint(abs, condition, constraint, transitive)
  }

  predicate typeAbstractionHasAmbiguousConstraintAt(
    TypeAbstraction abs, Type constraint, TypePath path
  ) {
    FunctionOverloading::implHasAmbiguousSiblingAt(abs, constraint.(TraitType).getTrait(), path)
  }

  predicate typeParameterIsFunctionallyDetermined =
    Input2Common::typeParameterIsFunctionallyDetermined/1;
}

private import Input2

private module M2 = Make2<TypeMention, Input2>;

import M2

/** A function without a `self` parameter. */
private class NonMethodFunction extends Function {
  NonMethodFunction() { not this.hasSelfParam() }
}

private module ImplOrTraitItemNodeOption = Option<ImplOrTraitItemNode>;

private class ImplOrTraitItemNodeOption = ImplOrTraitItemNodeOption::Option;

private class FunctionDeclaration extends Function {
  private ImplOrTraitItemNodeOption parent;

  FunctionDeclaration() {
    not this = any(ImplOrTraitItemNode i).getAnAssocItem() and parent.isNone()
    or
    this = parent.asSome().getASuccessor(_)
  }

  /** Holds if this function is associated with `i`. */
  predicate isAssoc(ImplOrTraitItemNode i) { i = parent.asSome() }

  /** Holds if this is a free function. */
  predicate isFree() { parent.isNone() }

  /** Holds if this function is valid for `i`. */
  predicate isFor(ImplOrTraitItemNodeOption i) { i = parent }

  /**
   * Holds if this function is valid for `i`. If `i` is a trait or `impl` block then
   * this function must be declared directly inside `i`.
   */
  predicate isDirectlyFor(ImplOrTraitItemNodeOption i) {
    i.isNone() and
    this.isFree()
    or
    this = i.asSome().getAnAssocItem()
  }
}

private class AssocFunctionDeclaration extends FunctionDeclaration {
  AssocFunctionDeclaration() { this.isAssoc(_) }
}

/**
 * Holds if `me` is a call to the `panic!` macro.
 *
 * `panic!` needs special treatment, because it expands to a block expression
 * that looks like it should have type `()` instead of the correct `!` type.
 */
pragma[nomagic]
private predicate isPanicMacroCall(MacroExpr me) {
  me.getMacroCall().resolveMacro().(MacroRules).getName().getText() = "panic"
}

private Type inferStructExprType(StructExpr se, TypePath path) {
  result = se.getPath().(TypeMention).getTypeAt(path)
}

private Type inferStructPatType(StructPat sp, TypePath path) {
  result = sp.getPath().(TypeMention).getTypeAt(path)
}

pragma[nomagic]
private Struct getRangeType(RangeExpr re) {
  re instanceof RangeFromExpr and
  result instanceof RangeFromStruct
  or
  re instanceof RangeToExpr and
  result instanceof RangeToStruct
  or
  re instanceof RangeFromToExpr and
  result instanceof RangeStruct
  or
  re instanceof RangeInclusiveExpr and
  result instanceof RangeInclusiveStruct
  or
  re instanceof RangeToInclusiveExpr and
  result instanceof RangeToInclusiveStruct
}

pragma[nomagic]
private DataType inferRangeFullExprType(RangeFullExpr re) {
  exists(re) and result.getTypeItem() instanceof RangeFullStruct
}

pragma[nomagic]
private TupleType inferTupleRootType(AstNode n) {
  result.getArity() = [n.(TupleExpr).getNumberOfFields(), n.(TuplePat).getTupleArity()]
}

pragma[nomagic]
private Path getCallExprPathQualifier(CallExpr ce) {
  result = CallExprImpl::getFunctionPath(ce).getQualifier()
}

/**
 * Gets the type qualifier of function call `ce`, if any.
 *
 * For example, the type qualifier of `Foo::<i32>::default()` is `Foo::<i32>`,
 * but only when `Foo` is not a trait. The type qualifier of `<Foo as Bar>::baz()`
 * is `Foo`.
 *
 * `isDefaultTypeArg` indicates whether the returned type is a default type
 * argument, for example in `Vec::new()` the default type for the type parameter
 * `A` of `Vec` is `Global`.
 */
pragma[nomagic]
private Type getCallExprTypeQualifier(CallExpr ce, TypePath path, boolean isDefaultTypeArg) {
  exists(Path p, TypeMention tm |
    p = getCallExprPathQualifier(ce) and
    tm = [p.(AstNode), p.getSegment().getTypeRepr()]
  |
    result = tm.getTypeAt(path) and
    not resolvePath(tm) instanceof Trait and
    isDefaultTypeArg = false
    or
    exists(TypeParameter tp, TypePath suffix |
      result =
        tm.(NonAliasPathTypeMention).getDefaultTypeForTypeParameterInNonAnnotationAt(tp, suffix) and
      path = TypePath::cons(tp, suffix) and
      isDefaultTypeArg = true
    )
  )
}

/**
 * Gets the trait qualifier of function call `ce`, if any.
 *
 * For example, the trait qualifier of `Default::<i32>::default()` is `Default`.
 */
pragma[nomagic]
private Trait getCallExprTraitQualifier(CallExpr ce) {
  exists(PathExt qualifierPath |
    qualifierPath = getCallExprPathQualifier(ce) and
    result = resolvePath(qualifierPath) and
    // When the qualifier is `Self` and resolves to a trait, it's inside a
    // trait method's default implementation. This is not a dispatch whose
    // target is inferred from the type of the receiver, but should always
    // resolve to the function in the trait block as path resolution does.
    not qualifierPath.isUnqualified("Self")
  )
}

pragma[nomagic]
private predicate nonAssocFunction(ItemNode i) { not i instanceof AssocFunctionDeclaration }

/**
 * A call expression that can only resolve to something that is not an associated
 * function, and hence does not need type inference for resolution.
 */
private class NonAssocCallExpr extends CallExpr {
  NonAssocCallExpr() {
    forex(ItemNode i | i = CallExprImpl::getResolvedFunction(this) | nonAssocFunction(i))
  }

  /**
   * Gets the target of this call, which can be resolved using only path resolution.
   */
  ItemNode resolveCallTargetViaPathResolution() { result = CallExprImpl::getResolvedFunction(this) }

  Expr getArgument(int i) {
    exists(ArgumentPosition pos |
      i = pos.asPosition() and
      result = this.getSyntacticArgument(pos)
    )
  }
}

/**
 * Holds if the type path `path` pointing to `type` is stripped of any leading
 * complex root type allowed for `self` parameters, such as `&`, `Box`, `Rc`,
 * `Arc`, and `Pin`.
 *
 * We strip away the complex root type for performance reasons only, which will
 * allow us to construct a much smaller set of candidate call targets (otherwise,
 * for example _a lot_ of methods have a `self` parameter with a `&` root type).
 */
bindingset[path, type]
private predicate isComplexRootStripped(TypePath path, Type type) {
  path.isEmpty() and
  not validSelfType(type)
  or
  exists(TypeParameter tp |
    complexSelfRoot(_, tp) and
    path = TypePath::singleton(tp) and
    exists(type)
  )
}

private newtype TBorrowKind =
  TNoBorrowKind() or
  TSomeBorrowKind(Boolean isMutable)

private class BorrowKind extends TBorrowKind {
  predicate isNoBorrow() { this = TNoBorrowKind() }

  predicate isSharedBorrow() { this = TSomeBorrowKind(false) }

  predicate isMutableBorrow() { this = TSomeBorrowKind(true) }

  RefType getRefType() {
    exists(boolean isMutable |
      this = TSomeBorrowKind(isMutable) and
      result = getRefType(isMutable)
    )
  }

  string toString() {
    this.isNoBorrow() and
    result = ""
    or
    this.isMutableBorrow() and
    result = "&mut"
    or
    this.isSharedBorrow() and
    result = "&"
  }
}

/**
 * Provides logic for resolving calls to associated functions.
 *
 * When resolving a method call, a list of [candidate receiver types][1] is constructed
 *
 * > by repeatedly dereferencing the receiver expression's type, adding each type
 * > encountered to the list, then finally attempting an unsized coercion at the end,
 * > and adding the result type if that is successful.
 * >
 * > Then, for each candidate `T`, add `&T` and `&mut T` to the list immediately after `T`.
 *
 * We do not currently model unsized coercions, and we do not yet model the `Deref` trait,
 * instead we limit dereferencing to standard dereferencing and the fact that `String`
 * dereferences to `str`.
 *
 * Instead of constructing the full list of candidate receiver types
 *
 * ```
 * T1, &T1, &mut T1, ..., Tn, &Tn, &mut Tn
 * ```
 *
 * we recursively compute a set of candidates, only adding a new candidate receiver type
 * to the set when we can rule out that the method cannot be found for the current
 * candidate:
 *
 * ```text
 * forall method:
 *   not current_candidate matches method
 * ```
 *
 * Care must be taken to ensure that the `not current_candidate matches method` check is
 * monotonic, which we achieve using the monotonic `isNotInstantiationOf` predicate.
 *
 * [1]: https://doc.rust-lang.org/reference/expressions/method-call-expr.html#r-expr.method.candidate-receivers
 */
private module AssocFunctionResolution {
  /**
   * Holds if function `f` with the name `name` and the arity `arity` exists in
   * `i`, and the type at function-call adjusted position `pos` is `t`.
   */
  pragma[nomagic]
  private predicate assocFunctionInfo(
    Function f, string name, int arity, ImplOrTraitItemNode i, FunctionPosition pos,
    AssocFunctionType t
  ) {
    f = i.getASuccessor(name) and
    arity = f.getNumberOfParamsInclSelf() and
    t.appliesTo(f, i, pos)
  }

  /**
   * Holds if the non-method trait function `f` mentions the implicit `Self` type
   * parameter at position `pos`.
   */
  pragma[nomagic]
  private predicate traitSelfTypeParameterOccurrence(
    TraitItemNode trait, NonMethodFunction f, FunctionPosition pos
  ) {
    FunctionOverloading::traitTypeParameterOccurrence(trait, f, _, pos, _, TSelfTypeParameter(trait))
  }

  /**
   * Holds if the non-method function `f` implements a trait function that mentions
   * the implicit `Self` type parameter at position `pos`.
   */
  pragma[nomagic]
  private predicate traitImplSelfTypeParameterOccurrence(
    ImplItemNode impl, NonMethodFunction f, FunctionPosition pos
  ) {
    exists(NonMethodFunction traitFunction |
      f = impl.getAnAssocItem() and
      f.implements(traitFunction) and
      traitSelfTypeParameterOccurrence(_, traitFunction, pos)
    )
  }

  private module TypeOption = Option<Type>;

  private class TypeOption = TypeOption::Option;

  /**
   * Holds if function `f` with the name `name` and the arity `arity` exists in
   * `i`, and the type at function-call adjusted position `selfPos` is `selfType`.
   *
   * `selfPos` is a position relevant for call resolution: either a position
   * corresponding to the `self` parameter of `f` (if present); a type qualifier
   * position; or a position where the implicit `Self` type parameter of some trait
   * is mentioned in some non-method function `f_trait`, and either `f = f_trait`
   * or `f` implements `f_trait`.
   *
   * `strippedTypePath` points to the type `strippedType` inside `selfType`, which
   * is the (possibly complex-stripped) root type of `selfType`. For example, if
   * `f` has a `&self` parameter, then `strippedTypePath` is `getRefSharedTypeParameter()`
   * and `strippedType` is the type inside the reference.
   *
   * `implType` is the type being implemented by `i` (`None` when `i` is a trait).
   *
   * `trait` is the trait being implemented by `i` or `i` itself (`None` when `i` is inherent).
   *
   * `isMethod` indicates whether `f` is a method.
   */
  pragma[nomagic]
  private predicate assocFunctionInfo(
    Function f, string name, int arity, FunctionPosition selfPos, ImplOrTraitItemNode i,
    AssocFunctionType selfType, TypePath strippedTypePath, Type strippedType, TypeOption implType,
    TypeOption trait, boolean isMethod
  ) {
    assocFunctionInfo(f, name, arity, i, selfPos, selfType) and
    strippedType = selfType.getTypeAt(strippedTypePath) and
    (
      isComplexRootStripped(strippedTypePath, strippedType)
      or
      selfPos.isTypeQualifier() and strippedTypePath.isEmpty()
    ) and
    (
      f instanceof Method and
      selfPos.asPosition() = 0
      or
      selfPos.isTypeQualifier()
      or
      traitSelfTypeParameterOccurrence(i, f, selfPos)
      or
      traitImplSelfTypeParameterOccurrence(i, f, selfPos)
    ) and
    (
      implType.asSome() = resolveImplSelfTypeAt(i, TypePath::nil())
      or
      i instanceof Trait and
      implType.isNone()
    ) and
    (
      trait.asSome() =
        [
          TTrait(i).(Type),
          TTrait(i.(ImplItemNode).resolveTraitTy()).(Type)
        ]
      or
      i.(Impl).isInherent() and trait.isNone()
    ) and
    if f instanceof Method then isMethod = true else isMethod = false
  }

  /**
   * Holds if function `f` with the name `name` and the arity `arity` exists in
   * blanket (like) implementation `impl`, and the type at function-call adjusted
   * position `selfPos` is `selfType`.
   *
   * `selfPos` is a position relevant for call resolution: either a position
   * corresponding to the `self` parameter of `f` (if present); a type qualifier
   * position; or a position where the implicit `Self` type parameter of some trait
   * is mentioned in some non-method function `f_trait`, and `f` implements `f_trait`.
   *
   * `blanketPath` points to the type `blanketTypeParam` inside `selfType`, which
   * is the type parameter used in the blanket implementation.
   *
   * `implType` is the type being implemented by `i`.
   *
   * `trait` is the trait being implemented by `i`.
   *
   * `isMethod` indicates whether `f` is a method.
   */
  pragma[nomagic]
  private predicate assocFunctionInfoBlanketLike(
    Function f, string name, int arity, ImplItemNode impl, TypeOption implType, TypeOption trait,
    FunctionPosition selfPos, AssocFunctionType selfType, TypePath blanketPath,
    TypeParam blanketTypeParam, boolean isMethod
  ) {
    exists(TypePath blanketSelfPath |
      assocFunctionInfo(f, name, arity, selfPos, impl, selfType, _, _, implType, trait, isMethod) and
      TTypeParamTypeParameter(blanketTypeParam) = selfType.getTypeAt(blanketPath) and
      blanketPath = any(string s) + blanketSelfPath and
      BlanketImplementation::isBlanketLike(impl, blanketSelfPath, blanketTypeParam)
    )
  }

  pragma[nomagic]
  private predicate assocFunctionTraitInfo(string name, int arity, Trait trait) {
    exists(ImplItemNode i |
      assocFunctionInfo(_, name, arity, i, _, _) and
      trait = i.resolveTraitTy()
    )
    or
    assocFunctionInfo(_, name, arity, trait, _, _)
  }

  pragma[nomagic]
  private predicate assocFunctionCallTraitCandidate(Element afc, Trait trait) {
    afc =
      any(AssocFunctionCall afc0 |
        exists(string name, int arity |
          afc0.hasNameAndArity(name, arity) and
          assocFunctionTraitInfo(name, arity, trait) and
          // we only need to check visibility of traits that are not mentioned explicitly
          not afc0.hasATrait()
        )
      )
  }

  private module AssocFunctionTraitIsVisible = TraitIsVisible<assocFunctionCallTraitCandidate/2>;

  bindingset[afc, impl]
  pragma[inline_late]
  private predicate callVisibleImplTraitCandidate(AssocFunctionCall afc, ImplItemNode impl) {
    AssocFunctionTraitIsVisible::traitIsVisible(afc, impl.resolveTraitTy())
  }

  /**
   * Checks that the explicit type qualifier of a call (if any), `typeQualifier`,
   * matches the type being implemented by the target, `implType`.
   */
  bindingset[implType]
  private predicate callTypeQualifierCheck(TypeOption implType, TypeOption typeQualifier) {
    typeQualifier = [implType, TypeOption::none_()]
  }

  /**
   * Checks that the explicit trait qualifier of a call (if any), `traitQualifier`,
   * matches the trait being implemented by the target (or in which the target is defined),
   * `trait`, and that when a receiver is present in the call, the target is a method.
   */
  bindingset[trait, isMethod]
  pragma[inline_late]
  private predicate callTraitQualifierAndReceiverCheck(
    TypeOption trait, Boolean isMethod, TypeOption traitQualifier, boolean hasReceiver
  ) {
    traitQualifier = [trait, TypeOption::none_()] and
    hasReceiver = [isMethod, false]
  }

  bindingset[implType, trait, isMethod]
  private predicate callCheck(
    TypeOption implType, TypeOption trait, Boolean isMethod, TypeOption typeQualifier,
    TypeOption traitQualifier, boolean hasReceiver
  ) {
    callTypeQualifierCheck(implType, typeQualifier) and
    callTraitQualifierAndReceiverCheck(trait, isMethod, traitQualifier, hasReceiver)
  }

  pragma[nomagic]
  private predicate assocFunctionInfoNonBlanketLikeCheck(
    Function f, string name, int arity, FunctionPosition selfPos, ImplOrTraitItemNode i,
    AssocFunctionType selfType, TypePath strippedTypePath, Type strippedType,
    TypeOption typeQualifier, TypeOption traitQualifier, boolean hasReceiver
  ) {
    exists(TypeOption implType, TypeOption trait, boolean isMethod |
      assocFunctionInfo(f, name, arity, selfPos, i, selfType, strippedTypePath, strippedType,
        implType, trait, isMethod) and
      not BlanketImplementation::isBlanketLike(i, _, _) and
      callCheck(implType, trait, isMethod, typeQualifier, traitQualifier, hasReceiver)
    )
  }

  pragma[nomagic]
  private predicate assocFunctionInfoNonBlanketLikeTypeParamCheck(
    Function f, string name, int arity, FunctionPosition selfPos, ImplOrTraitItemNode i,
    AssocFunctionType selfType, TypePath strippedTypePath, TypeOption typeQualifier,
    TypeOption traitQualifier, boolean hasReceiver
  ) {
    assocFunctionInfoNonBlanketLikeCheck(f, name, arity, selfPos, i, selfType, strippedTypePath,
      TTypeParamTypeParameter(_), typeQualifier, traitQualifier, hasReceiver)
  }

  /**
   * Holds if call `afc` may target function `f` in `i` with type `selfType` at
   * function-call adjusted position `selfPos`.
   *
   * `strippedTypePath` points to the type `strippedType` inside `selfType`,
   * which is the (possibly complex-stripped) root type of `selfType`.
   */
  bindingset[afc, strippedTypePath, strippedType]
  pragma[inline_late]
  private predicate nonBlanketLikeCandidate(
    AssocFunctionCall afc, Function f, FunctionPosition selfPos, ImplOrTraitItemNode i,
    AssocFunctionType selfType, TypePath strippedTypePath, Type strippedType
  ) {
    exists(
      string name, int arity, TypeOption typeQualifier, TypeOption traitQualifier,
      boolean hasReceiver
    |
      afc.hasSyntacticInfo(name, arity, typeQualifier, traitQualifier, hasReceiver) and
      if not afc.hasATrait() and i.(Impl).hasTraitTy()
      then callVisibleImplTraitCandidate(afc, i)
      else any()
    |
      assocFunctionInfoNonBlanketLikeCheck(f, name, arity, selfPos, i, selfType, strippedTypePath,
        strippedType, typeQualifier, traitQualifier, hasReceiver)
      or
      assocFunctionInfoNonBlanketLikeTypeParamCheck(f, name, arity, selfPos, i, selfType,
        strippedTypePath, typeQualifier, traitQualifier, hasReceiver)
    )
  }

  bindingset[name, arity, typeQualifier, traitQualifier, hasReceiver]
  pragma[inline_late]
  private predicate assocFunctionInfoBlanketLikeCheck(
    Function f, string name, int arity, FunctionPosition selfPos, ImplItemNode impl,
    AssocFunctionType selfType, TypePath blanketPath, TypeParam blanketTypeParam,
    TypeOption typeQualifier, TypeOption traitQualifier, boolean hasReceiver
  ) {
    exists(TypeOption implType, TypeOption trait, boolean isMethod |
      assocFunctionInfoBlanketLike(f, name, arity, impl, implType, trait, selfPos, selfType,
        blanketPath, blanketTypeParam, isMethod) and
      callTraitQualifierAndReceiverCheck(trait, isMethod, traitQualifier, hasReceiver) and
      if impl.isBlanketImplementation()
      then any()
      else callTypeQualifierCheck(implType, typeQualifier)
    )
  }

  /**
   * Holds if call `afc` may target function `f` in blanket (like) implementation
   * `impl` with type `selfType` at function-call adjusted position `selfPos`.
   *
   * `blanketPath` points to the type `blanketTypeParam` inside `selfType`, which
   * is the type parameter used in the blanket implementation.
   */
  bindingset[afc]
  pragma[inline_late]
  private predicate blanketLikeCandidate(
    AssocFunctionCall afc, Function f, FunctionPosition selfPos, ImplItemNode impl,
    AssocFunctionType self, TypePath blanketPath, TypeParam blanketTypeParam
  ) {
    exists(
      string name, int arity, TypeOption typeQualifier, TypeOption traitQualifier,
      boolean hasReceiver
    |
      afc.hasSyntacticInfo(name, arity, typeQualifier, traitQualifier, hasReceiver) and
      assocFunctionInfoBlanketLikeCheck(f, name, arity, selfPos, impl, self, blanketPath,
        blanketTypeParam, typeQualifier, traitQualifier, hasReceiver)
    |
      if not afc.hasATrait() then callVisibleImplTraitCandidate(afc, impl) else any()
    )
  }

  /**
   * A (potential) call to an associated function.
   *
   * This is either:
   *
   * 1. `MethodCallExprAssocFunctionCall`: a method call, `x.m()`;
   * 2. `IndexExprAssocFunctionCall`: an index expression, `x[i]`, which is [syntactic sugar][1]
   *    for `*x.index(i)`;
   * 3. `CallExprAssocFunctionCall`: a qualified function call, `Q::f(x)`; or
   * 4. `OperationAssocFunctionCall`: an operation expression, `x + y`, which is syntactic sugar
   *    for `Add::add(x, y)`.
   * 5. `DynamicAssocFunctionCall`: a call to a closure, `c(x)`, which is syntactic sugar for
   *    `c.call_once(x)`, `c.call_mut(x)`, or `c.call(x)`.
   *
   * Note that only in case 1 and 2 is auto-dereferencing and borrowing allowed.
   *
   * Note also that only case 3 is a _potential_ call; in all other cases, we are guaranteed that
   * the target is an associated function (in fact, a method).
   *
   * [1]: https://doc.rust-lang.org/std/ops/trait.Index.html
   */
  abstract class AssocFunctionCall extends Expr {
    /**
     * Holds if this call targets a function named `name` with `arity` parameters
     * (including `self`).
     */
    pragma[nomagic]
    abstract predicate hasNameAndArity(string name, int arity);

    abstract AstNode getNonReturnNodeAt(FunctionPosition pos);

    AstNode getNodeAt(FunctionPosition pos) {
      result = this.getNonReturnNodeAt(pos)
      or
      result = this and pos.isReturn()
    }

    /** Holds if this call has a receiver and hence must target a method. */
    abstract predicate hasReceiver();

    abstract predicate supportsAutoDerefAndBorrow();

    /** Gets the trait targeted by this call, if any. */
    abstract Trait getTrait();

    /** Holds if this call targets a trait. */
    predicate hasTrait() { exists(this.getTrait()) }

    Trait getATrait() {
      result = this.getTrait()
      or
      result = getALookupTrait(this, getCallExprTypeQualifier(this, TypePath::nil(), _))
    }

    predicate hasATrait() { exists(this.getATrait()) }

    private Type getNonTypeParameterTypeQualifier() {
      result = getCallExprTypeQualifier(this, TypePath::nil(), _) and
      not result instanceof TypeParameter
    }

    /**
     * Holds if this call has the given purely syntactic information, that is,
     * information that does not rely on type inference.
     */
    pragma[nomagic]
    predicate hasSyntacticInfo(
      string name, int arity, TypeOption typeQualifier, TypeOption traitQualifier,
      boolean hasReceiver
    ) {
      this.hasNameAndArity(name, arity) and
      (if this.hasReceiver() then hasReceiver = true else hasReceiver = false) and
      (
        typeQualifier.asSome() = this.getNonTypeParameterTypeQualifier()
        or
        not exists(this.getNonTypeParameterTypeQualifier()) and
        typeQualifier.isNone()
      ) and
      (
        traitQualifier.asSome() = TTrait(this.getATrait())
        or
        not this.hasATrait() and
        traitQualifier.isNone()
      )
    }

    Type getTypeAt(FunctionPosition pos, TypePath path) {
      result = inferType(this.getNodeAt(pos), path)
    }

    /**
     * Holds if `selfPos` is a potentially relevant function-call adjusted position
     * for resolving this call.
     *
     * Only holds when we don't know for sure that the target is a method (in those
     * cases we rely on the receiver only).
     */
    pragma[nomagic]
    private predicate isRelevantSelfPos(FunctionPosition selfPos) {
      not this.hasReceiver() and
      exists(TypePath strippedTypePath, Type strippedType |
        strippedType = substituteLookupTraits(this, this.getTypeAt(selfPos, strippedTypePath)) and
        not strippedType instanceof PseudoType
      |
        nonBlanketLikeCandidate(this, _, selfPos, _, _, strippedTypePath, strippedType)
        or
        blanketLikeCandidate(this, _, selfPos, _, _, strippedTypePath, _)
      )
    }

    predicate hasReceiverAtPos(FunctionPosition pos) { this.hasReceiver() and pos.asPosition() = 0 }

    pragma[nomagic]
    private predicate hasIncompatibleArgsTarget(
      ImplOrTraitItemNode i, FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow,
      AssocFunctionType selfType
    ) {
      SelfArgIsInstantiationOf::argIsInstantiationOf(this, i, selfPos, derefChain, borrow, selfType) and
      OverloadedCallArgsAreInstantiationsOf::argsAreNotInstantiationsOf(this, i)
    }

    /**
     * Holds if the function inside `i` with matching name and arity can be ruled
     * out as a target of this call, because the candidate receiver type represented
     * by `derefChain` and `borrow` is incompatible with the type at function-call
     * adjusted position `selfPos`.
     *
     * The types are incompatible because they disagree on a concrete type somewhere
     * inside `root`.
     */
    pragma[nomagic]
    predicate hasIncompatibleTarget(
      ImplOrTraitItemNode i, FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow,
      Type root
    ) {
      exists(AssocFunctionType selfType | root = selfType.getTypeAt(TypePath::nil()) |
        this.hasIncompatibleArgsTarget(i, selfPos, derefChain, borrow, selfType)
        or
        SelfArgIsInstantiationOf::argIsNotInstantiationOf(this, i, selfPos, derefChain, borrow,
          selfType)
      )
    }

    /**
     * Holds if the function inside blanket-like implementation `impl` with matching name
     * and arity can be ruled out as a target of this call, either because the candidate
     * receiver type represented by `derefChain` and `borrow` is incompatible with the type
     * at function-call adjusted position `selfPos`, or because the blanket constraint
     * is not satisfied.
     */
    pragma[nomagic]
    predicate hasIncompatibleBlanketLikeTarget(
      ImplItemNode impl, FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow
    ) {
      SelfArgIsNotInstantiationOfBlanketLike::argIsNotInstantiationOf(MkAssocFunctionCallCand(this,
          selfPos, derefChain, borrow), impl, _, _)
      or
      ArgSatisfiesBlanketLikeConstraint::dissatisfiesBlanketConstraint(MkAssocFunctionCallCand(this,
          selfPos, derefChain, borrow), impl)
    }

    pragma[nomagic]
    private predicate hasNoInherentTargetCheck(
      FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow
    ) {
      MkAssocFunctionCallCand(this, selfPos, derefChain, borrow)
          .(AssocFunctionCallCand)
          .hasNoInherentTargetCheck()
    }

    pragma[nomagic]
    private predicate hasNoInherentTargetTypeQualifierCheck() {
      exists(FunctionPosition typeQualifierPos |
        typeQualifierPos.isTypeQualifier() and
        this.hasNoInherentTargetCheck(typeQualifierPos, DerefChain::nil(), TNoBorrowKind())
      )
    }

    pragma[nomagic]
    predicate hasNoInherentTarget(FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow) {
      this.hasNoInherentTargetCheck(selfPos, derefChain, borrow) and
      if exists(this.getNonTypeParameterTypeQualifier()) and not selfPos.isTypeQualifier()
      then
        // If this call is of the form `Foo::bar(x)` and we are resolving with respect to the type
        // of `x`, then we additionally need to check that the type qualifier does not give rise
        // to an inherent target
        this.hasNoInherentTargetTypeQualifierCheck()
      else any()
    }

    /**
     * Same as `getSelfTypeAt`, but excludes pseudo types `!` and `unknown`.
     */
    pragma[nomagic]
    Type getANonPseudoSelfTypeAt(
      FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow, TypePath path
    ) {
      result = this.getSelfTypeAt(selfPos, derefChain, borrow, path) and
      not result instanceof PseudoType
    }

    pragma[nomagic]
    Type getComplexStrippedSelfType(
      FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow, TypePath strippedTypePath
    ) {
      result = this.getANonPseudoSelfTypeAt(selfPos, derefChain, borrow, strippedTypePath) and
      (
        isComplexRootStripped(strippedTypePath, result)
        or
        selfPos.isTypeQualifier() and strippedTypePath.isEmpty()
      )
    }

    /**
     * Holds if the candidate receiver type represented by `derefChain` and `borrow`
     * does not have a matching call target at function-call adjusted position `selfPos`.
     */
    predicate hasNoCompatibleTarget(
      FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow
    ) {
      NoCompatibleTarget::hasNoCompatibleTarget(this, selfPos, derefChain, borrow)
    }

    /**
     * Holds if the candidate receiver type represented by `derefChain` and `borrow`
     * does not have a matching non-blanket call target at function-call adjusted
     * position `selfPos`.
     */
    predicate hasNoCompatibleNonBlanketTarget(
      FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow
    ) {
      NoCompatibleTarget::hasNoCompatibleNonBlanketTarget(this, selfPos, derefChain, borrow)
    }

    /**
     * Same as `getSelfTypeAt`, but without borrows.
     */
    pragma[nomagic]
    Type getSelfTypeAtNoBorrow(FunctionPosition selfPos, DerefChain derefChain, TypePath path) {
      result = this.getTypeAt(selfPos, path) and
      derefChain.isEmpty() and
      (
        this.hasReceiverAtPos(selfPos)
        or
        selfPos.isTypeQualifier()
        or
        this.isRelevantSelfPos(selfPos)
      )
      or
      exists(DerefImplItemNode impl, DerefChain suffix |
        result =
          ImplicitDeref::getDereferencedCandidateReceiverType(this, selfPos, impl, suffix, path) and
        derefChain = DerefChain::cons(impl, suffix)
      )
    }

    /**
     * Holds if this call may have an implicit borrow of kind `borrow` at
     * function-call adjusted position `selfPos` with the given `derefChain`.
     */
    pragma[nomagic]
    predicate hasImplicitBorrowCand(
      FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow
    ) {
      exists(BorrowKind prev | this.hasNoCompatibleTarget(selfPos, derefChain, prev) |
        // first try shared borrow
        prev.isNoBorrow() and
        borrow.isSharedBorrow()
        or
        // then try mutable borrow
        prev.isSharedBorrow() and
        borrow.isMutableBorrow()
      )
    }

    /**
     * Gets the type of this call at function-call adjusted position `selfPos` and
     * type path `path`.
     *
     * In case this call supports auto-dereferencing and borrowing and `selfPos` is
     * position 0 (corresponding to the receiver), the result is a
     * [candidate receiver type][1]:
     *
     * The type is obtained by repeatedly dereferencing the receiver expression's type,
     * as long as the method cannot be resolved in an earlier candidate type, and possibly
     * applying a borrow at the end.
     *
     * The parameter `derefChain` encodes the sequence of dereferences, and `borrows` indicates
     * whether a borrow has been applied.
     *
     * [1]: https://doc.rust-lang.org/reference/expressions/method-call-expr.html#r-expr.method.candidate-receivers
     */
    pragma[nomagic]
    Type getSelfTypeAt(
      FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow, TypePath path
    ) {
      result = this.getSelfTypeAtNoBorrow(selfPos, derefChain, path) and
      borrow.isNoBorrow()
      or
      exists(RefType rt |
        this.hasImplicitBorrowCand(selfPos, derefChain, borrow) and
        rt = borrow.getRefType()
      |
        path.isEmpty() and
        result = rt
        or
        exists(TypePath suffix |
          result = this.getSelfTypeAtNoBorrow(selfPos, derefChain, suffix) and
          path = TypePath::cons(rt.getPositionalTypeParameter(0), suffix)
        )
      )
    }

    /**
     * Gets a function that this call resolves to after having applied a sequence of
     * dereferences and possibly a borrow on the receiver type at `selfPos`, encoded
     * in `derefChain` and `borrow`.
     */
    pragma[nomagic]
    AssocFunctionDeclaration resolveCallTarget(
      ImplOrTraitItemNode i, FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow
    ) {
      exists(AssocFunctionCallCand afcc |
        afcc = MkAssocFunctionCallCand(this, selfPos, derefChain, borrow) and
        result = afcc.resolveCallTarget(i)
      )
    }

    pragma[nomagic]
    predicate resolutionDependsOnReturnType(TypePath path) {
      exists(AssocFunctionCallCand afcc |
        afcc = MkAssocFunctionCallCand(this, _, _, _) and
        afcc.resolutionDependsOnReturnType(path)
      )
    }

    /**
     * Holds if the argument `arg` of this call has been implicitly dereferenced
     * and borrowed according to `derefChain` and `borrow`, in order to be able to
     * resolve the call target.
     */
    predicate argumentHasImplicitDerefChainBorrow(Expr arg, DerefChain derefChain, BorrowKind borrow) {
      exists(FunctionPosition selfAdj |
        this.hasReceiverAtPos(selfAdj) and
        exists(this.resolveCallTarget(_, selfAdj, derefChain, borrow)) and
        arg = this.getNodeAt(selfAdj) and
        not (derefChain.isEmpty() and borrow.isNoBorrow())
      )
    }
  }

  private class MethodCallExprAssocFunctionCall extends AssocFunctionCall instanceof MethodCallExpr {
    override predicate hasNameAndArity(string name, int arity) {
      name = super.getIdentifier().getText() and
      arity = super.getNumberOfSyntacticArguments()
    }

    override predicate hasReceiver() { any() }

    override Expr getNonReturnNodeAt(FunctionPosition pos) {
      result = super.getReceiver() and
      pos.asPosition() = 0
      or
      result = super.getPositionalArgument(pos.asPosition() - 1)
    }

    override predicate supportsAutoDerefAndBorrow() { any() }

    override Trait getTrait() { none() }
  }

  private class IndexExprAssocFunctionCall extends AssocFunctionCall, IndexExpr {
    private predicate isInMutableContext() {
      // todo: does not handle all cases yet
      VariableImpl::assignmentOperationDescendant(_, this)
    }

    override predicate hasNameAndArity(string name, int arity) {
      (if this.isInMutableContext() then name = "index_mut" else name = "index") and
      arity = 2
    }

    override predicate hasReceiver() { any() }

    override Expr getNonReturnNodeAt(FunctionPosition pos) {
      pos.asPosition() = 0 and
      result = this.getBase()
      or
      pos.asPosition() = 1 and
      result = this.getIndex()
    }

    override predicate supportsAutoDerefAndBorrow() { any() }

    override Trait getTrait() {
      if this.isInMutableContext()
      then result instanceof IndexMutTrait
      else result instanceof IndexTrait
    }
  }

  private class CallExprAssocFunctionCall extends AssocFunctionCall, CallExpr {
    CallExprAssocFunctionCall() {
      exists(getCallExprPathQualifier(this)) and
      // even if a target cannot be resolved by path resolution, it may still
      // be possible to resolve a blanket implementation (so not `forex`)
      forall(ItemNode i | i = CallExprImpl::getResolvedFunction(this) |
        i instanceof AssocFunctionDeclaration
      )
    }

    override predicate hasNameAndArity(string name, int arity) {
      name = CallExprImpl::getFunctionPath(this).getText() and
      arity = this.getNumberOfSyntacticArguments()
    }

    override predicate hasReceiver() { none() }

    override Expr getNonReturnNodeAt(FunctionPosition pos) {
      result = this.getSyntacticPositionalArgument(pos.asPosition())
    }

    override Type getTypeAt(FunctionPosition pos, TypePath path) {
      result = super.getTypeAt(pos, path)
      or
      pos.isTypeQualifier() and
      result = getCallExprTypeQualifier(this, path, _)
    }

    override predicate supportsAutoDerefAndBorrow() { none() }

    override Trait getTrait() { result = getCallExprTraitQualifier(this) }
  }

  final class OperationAssocFunctionCall extends AssocFunctionCall, Operation {
    override predicate hasNameAndArity(string name, int arity) {
      this.isOverloaded(_, name, _) and
      arity = this.getNumberOfOperands()
    }

    override predicate hasReceiver() { any() }

    override Expr getNonReturnNodeAt(FunctionPosition pos) {
      result = this.getOperand(pos.asPosition())
    }

    predicate implicitBorrowAt(FunctionPosition pos, boolean isMutable) {
      exists(int borrows | this.isOverloaded(_, _, borrows) |
        pos.asPosition() = 0 and
        borrows >= 1 and
        if this instanceof CompoundAssignmentExpr then isMutable = true else isMutable = false
        or
        pos.asPosition() = 1 and
        borrows = 2 and
        isMutable = false
      )
    }

    override Type getTypeAt(FunctionPosition pos, TypePath path) {
      exists(boolean isMutable, RefType rt |
        this.implicitBorrowAt(pos, isMutable) and
        rt = getRefType(isMutable)
      |
        result = rt and
        path.isEmpty()
        or
        exists(TypePath path0 |
          result = inferType(this.getNodeAt(pos), path0) and
          path = TypePath::cons(rt.getPositionalTypeParameter(0), path0)
        )
      )
      or
      not this.implicitBorrowAt(pos, _) and
      result = inferType(this.getNodeAt(pos), path)
    }

    override predicate argumentHasImplicitDerefChainBorrow(
      Expr arg, DerefChain derefChain, BorrowKind borrow
    ) {
      exists(FunctionPosition pos, boolean isMutable |
        this.implicitBorrowAt(pos, isMutable) and
        arg = this.getNodeAt(pos) and
        derefChain = DerefChain::nil() and
        borrow = TSomeBorrowKind(isMutable)
      )
    }

    override predicate supportsAutoDerefAndBorrow() { none() }

    override Trait getTrait() { this.isOverloaded(result, _, _) }
  }

  private class DynamicAssocFunctionCall extends AssocFunctionCall instanceof CallExprImpl::DynamicCallExpr
  {
    pragma[nomagic]
    override predicate hasNameAndArity(string name, int arity) {
      name = "call_once" and // todo: handle call_mut and call
      arity = 2 // args are passed in a tuple
    }

    override predicate hasReceiver() { any() }

    override AstNode getNonReturnNodeAt(FunctionPosition pos) {
      pos.asPosition() = 0 and
      result = super.getFunction()
      or
      pos.asPosition() = 1 and
      result = super.getArgList()
    }

    override predicate supportsAutoDerefAndBorrow() { any() }

    override Trait getTrait() { result instanceof AnyFnTrait }
  }

  /**
   * Provides logic for efficiently checking that there are no compatible call
   * targets for a given candidate receiver type.
   *
   * For calls with non-blanket target candidates, we need to check:
   *
   * ```text
   * forall types `t` where `t` is a lookup type for the given candidate receiver type:
   *   forall non-blanket candidates `c` matching `t`:
   *     check that `c` is not a compatible target
   * ```
   *
   * Instead of implementing the above using `forall`, we apply the standard trick
   * of using ranked recursion.
   */
  private module NoCompatibleTarget {
    private import codeql.rust.elements.internal.generated.Raw
    private import codeql.rust.elements.internal.generated.Synth

    private class RawImplOrTrait = @impl or @trait;

    private predicate id(RawImplOrTrait x, RawImplOrTrait y) { x = y }

    private predicate idOfRaw(RawImplOrTrait x, int y) = equivalenceRelation(id/2)(x, y)

    private int idOfImplOrTraitItemNode(ImplOrTraitItemNode i) {
      idOfRaw(Synth::convertAstNodeToRaw(i), result)
    }

    /**
     * Holds if `t` is the `n`th lookup type for the candidate receiver type
     * represented by `derefChain` and `borrow` at function-call adjusted position
     * `selfPos` of `afc`.
     *
     * There are no compatible non-blanket-like candidates for lookup types `0` to `n - 1`.
     */
    pragma[nomagic]
    private predicate noCompatibleNonBlanketLikeTargetCandNthLookupType(
      AssocFunctionCall afc, FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow,
      TypePath strippedTypePath, Type strippedType, int n, Type t
    ) {
      (
        (
          (
            afc.supportsAutoDerefAndBorrow() and
            afc.hasReceiverAtPos(selfPos)
            or
            // needed for the `hasNoCompatibleNonBlanketTarget` check in
            // `ArgSatisfiesBlanketLikeConstraintInput::hasBlanketCandidate`
            exists(ImplItemNode i |
              derefChain.isEmpty() and
              blanketLikeCandidate(afc, _, selfPos, i, _, _, _) and
              i.isBlanketImplementation()
            )
          ) and
          borrow.isNoBorrow()
          or
          afc.hasImplicitBorrowCand(selfPos, derefChain, borrow)
        ) and
        strippedType = afc.getComplexStrippedSelfType(selfPos, derefChain, borrow, strippedTypePath) and
        n = 0
        or
        hasNoCompatibleNonBlanketLikeTargetForNthLookupType(afc, selfPos, derefChain, borrow,
          strippedTypePath, strippedType, n - 1)
      ) and
      t = getNthLookupType(afc, strippedType, n)
    }

    pragma[nomagic]
    private ImplOrTraitItemNode getKthNonBlanketLikeCandidateForNthLookupType(
      AssocFunctionCall afc, FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow,
      TypePath strippedTypePath, Type strippedType, int n, Type t, int k
    ) {
      noCompatibleNonBlanketLikeTargetCandNthLookupType(afc, selfPos, derefChain, borrow,
        strippedTypePath, strippedType, n, t) and
      result =
        rank[k + 1](ImplOrTraitItemNode i, int id |
          nonBlanketLikeCandidate(afc, _, selfPos, i, _, strippedTypePath, t) and
          id = idOfImplOrTraitItemNode(i)
        |
          i order by id
        )
    }

    pragma[nomagic]
    private int getLastNonBlanketLikeCandidateForNthLookupType(
      AssocFunctionCall afc, FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow,
      TypePath strippedTypePath, Type strippedType, int n
    ) {
      exists(Type t |
        noCompatibleNonBlanketLikeTargetCandNthLookupType(afc, selfPos, derefChain, borrow,
          strippedTypePath, strippedType, n, t) and
        result =
          count(ImplOrTraitItemNode i |
              nonBlanketLikeCandidate(afc, _, selfPos, i, _, strippedTypePath, t)
            ) - 1
      )
    }

    pragma[nomagic]
    private predicate hasNoCompatibleNonBlanketLikeTargetForNthLookupTypeToIndex(
      AssocFunctionCall afc, FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow,
      TypePath strippedTypePath, Type strippedType, int n, int k
    ) {
      exists(Type t |
        noCompatibleNonBlanketLikeTargetCandNthLookupType(afc, selfPos, derefChain, borrow,
          strippedTypePath, strippedType, n, t)
      |
        k = -1
        or
        hasNoCompatibleNonBlanketLikeTargetForNthLookupTypeToIndex(afc, selfPos, derefChain, borrow,
          strippedTypePath, strippedType, n, k - 1) and
        exists(ImplOrTraitItemNode i |
          i =
            getKthNonBlanketLikeCandidateForNthLookupType(afc, selfPos, derefChain, borrow,
              strippedTypePath, strippedType, n, t, k) and
          afc.hasIncompatibleTarget(i, selfPos, derefChain, borrow, t)
        )
      )
    }

    pragma[nomagic]
    private predicate hasNoCompatibleNonBlanketLikeTargetForNthLookupType(
      AssocFunctionCall afc, FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow,
      TypePath strippedTypePath, Type strippedType, int n
    ) {
      exists(int last |
        last =
          getLastNonBlanketLikeCandidateForNthLookupType(afc, selfPos, derefChain, borrow,
            strippedTypePath, strippedType, n) and
        hasNoCompatibleNonBlanketLikeTargetForNthLookupTypeToIndex(afc, selfPos, derefChain, borrow,
          strippedTypePath, strippedType, n, last)
      )
    }

    pragma[nomagic]
    private predicate hasNoCompatibleNonBlanketLikeTarget(
      AssocFunctionCall afc, FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow
    ) {
      exists(Type strippedType |
        hasNoCompatibleNonBlanketLikeTargetForNthLookupType(afc, selfPos, derefChain, borrow, _,
          strippedType, getLastLookupTypeIndex(afc, strippedType))
      )
    }

    pragma[nomagic]
    predicate hasNoCompatibleTarget(
      AssocFunctionCall afc, FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow
    ) {
      hasNoCompatibleNonBlanketLikeTarget(afc, selfPos, derefChain, borrow) and
      // todo: replace with ranked recursion if needed
      forall(ImplItemNode i | blanketLikeCandidate(afc, _, selfPos, i, _, _, _) |
        afc.hasIncompatibleBlanketLikeTarget(i, selfPos, derefChain, borrow)
      )
    }

    pragma[nomagic]
    predicate hasNoCompatibleNonBlanketTarget(
      AssocFunctionCall afc, FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow
    ) {
      hasNoCompatibleNonBlanketLikeTarget(afc, selfPos, derefChain, borrow) and
      // todo: replace with ranked recursion if needed
      forall(ImplItemNode i |
        blanketLikeCandidate(afc, _, selfPos, i, _, _, _) and
        not i.isBlanketImplementation()
      |
        afc.hasIncompatibleBlanketLikeTarget(i, selfPos, derefChain, borrow)
      )
    }
  }

  pragma[nomagic]
  private AssocFunctionDeclaration getAssocFunctionSuccessor(
    ImplOrTraitItemNode i, string name, int arity
  ) {
    result = i.getASuccessor(name) and
    arity = result.getNumberOfParamsInclSelf()
  }

  private newtype TAssocFunctionCallCand =
    MkAssocFunctionCallCand(
      AssocFunctionCall afc, FunctionPosition selfPos, DerefChain derefChain, BorrowKind borrow
    ) {
      exists(afc.getANonPseudoSelfTypeAt(selfPos, derefChain, borrow, _))
    }

  /** A call with a dereference chain and a potential borrow at a given position. */
  final private class AssocFunctionCallCand extends MkAssocFunctionCallCand {
    AssocFunctionCall afc_;
    FunctionPosition selfPos_;
    DerefChain derefChain;
    BorrowKind borrow;

    AssocFunctionCallCand() { this = MkAssocFunctionCallCand(afc_, selfPos_, derefChain, borrow) }

    AssocFunctionCall getAssocFunctionCall() { result = afc_ }

    ItemNode getEnclosingItemNode() { result.getADescendant() = afc_ }

    Type getTypeAt(TypePath path) {
      result =
        substituteLookupTraits(afc_,
          afc_.getANonPseudoSelfTypeAt(selfPos_, derefChain, borrow, path))
    }

    pragma[nomagic]
    predicate hasNoCompatibleNonBlanketTarget() {
      afc_.hasNoCompatibleNonBlanketTarget(selfPos_, derefChain, borrow)
    }

    pragma[nomagic]
    predicate hasSignature(
      AssocFunctionCall afc, FunctionPosition selfPos, TypePath strippedTypePath, Type strippedType,
      string name, int arity
    ) {
      strippedType = this.getTypeAt(strippedTypePath) and
      (
        isComplexRootStripped(strippedTypePath, strippedType)
        or
        selfPos_.isTypeQualifier() and strippedTypePath.isEmpty()
      ) and
      afc = afc_ and
      afc.hasNameAndArity(name, arity) and
      selfPos = selfPos_
    }

    /**
     * Holds if the inherent function inside `impl` with matching name and arity can be
     * ruled out as a candidate for this call.
     */
    pragma[nomagic]
    private predicate hasIncompatibleInherentTarget(Impl impl) {
      SelfArgIsNotInstantiationOfInherent::argIsNotInstantiationOf(this, impl, _, _)
    }

    pragma[nomagic]
    predicate hasNoInherentTargetCheck() {
      exists(
        TypePath strippedTypePath, Type strippedType, string name, int arity,
        TypeOption typeQualifier, TypeOption traitQualifier, boolean hasReceiver,
        boolean targetMustBeMethod
      |
        // Calls to inherent functions are always of the form `x.m(...)` or `Foo::bar(...)`,
        // where `Foo` is a type. In case `bar` is a method, we can use both the type qualifier
        // and the type of the first argument to rule out candidates
        selfPos_.isTypeQualifier() and targetMustBeMethod = false
        or
        selfPos_.asPosition() = 0 and targetMustBeMethod = true
      |
        afc_.hasSyntacticInfo(name, arity, typeQualifier, traitQualifier, hasReceiver) and
        (if hasReceiver = true then targetMustBeMethod = true else any()) and
        this.hasSignature(_, selfPos_, strippedTypePath, strippedType, name, arity) and
        forall(Impl i |
          i.isInherent() and
          (
            assocFunctionInfoNonBlanketLikeCheck(_, name, arity, selfPos_, i, _, strippedTypePath,
              strippedType, typeQualifier, traitQualifier, targetMustBeMethod)
            or
            assocFunctionInfoNonBlanketLikeTypeParamCheck(_, name, arity, selfPos_, i, _,
              strippedTypePath, typeQualifier, traitQualifier, targetMustBeMethod)
          )
        |
          this.hasIncompatibleInherentTarget(i)
        )
      )
    }

    /**
     * Holds if this function call has no inherent target, i.e., it does not
     * resolve to a function in an `impl` block for the type of the receiver.
     */
    pragma[nomagic]
    predicate hasNoInherentTarget() {
      afc_.hasTrait()
      or
      afc_.hasNoInherentTarget(selfPos_, derefChain, borrow)
    }

    pragma[nomagic]
    private predicate selfArgIsInstantiationOf(ImplOrTraitItemNode i, string name, int arity) {
      SelfArgIsInstantiationOf::argIsInstantiationOf(this, i, _) and
      afc_.hasNameAndArity(name, arity)
    }

    pragma[nomagic]
    AssocFunctionDeclaration resolveCallTargetCand(ImplOrTraitItemNode i) {
      exists(string name, int arity |
        this.selfArgIsInstantiationOf(i, name, arity) and
        result = getAssocFunctionSuccessor(i, name, arity)
      )
    }

    /** Gets the associated function targeted by this call, if any. */
    pragma[nomagic]
    AssocFunctionDeclaration resolveCallTarget(ImplOrTraitItemNode i) {
      result = this.resolveCallTargetCand(i) and
      not FunctionOverloading::functionResolutionDependsOnArgument(i, result, _, _, _)
      or
      OverloadedCallArgsAreInstantiationsOf::argsAreInstantiationsOf(this, i, result)
    }

    pragma[nomagic]
    private predicate hasUnknownTypeAtPos(int pos, TypePath path) {
      exists(FunctionPosition pos0 |
        inferType(afc_.getNodeAt(pos0), path) = TUnknownType() and
        pos = pos0.asPosition()
      )
    }

    pragma[nomagic]
    private predicate resolutionDependsOnReturnTypeCand(
      ImplOrTraitItemNode i, AssocFunctionDeclaration target, TypeParameter traitTp, TypePath path
    ) {
      exists(FunctionPosition pos |
        target = this.resolveCallTargetCand(i) and
        FunctionOverloading::functionResolutionDependsOnArgument(i, target, traitTp, pos, path) and
        pos.isReturn()
      )
    }

    pragma[nomagic]
    private predicate resolutionDependsOnPositionalAndReturnTypeCand(
      ImplOrTraitItemNode i, AssocFunctionDeclaration target, TypePath path, int pos0,
      TypePath prefix
    ) {
      exists(TypeParameter traitTp, TypePath path0 |
        this.resolutionDependsOnReturnTypeCand(i, target, traitTp, path) and
        FunctionOverloading::functionResolutionDependsOnPositionalArgumentCand(i, target, _,
          traitTp, pos0, path0) and
        prefix = path0.getAPrefix()
      )
    }

    /**
     * Holds if resolving this call requires contextual information about the
     * return type at `path`.
     */
    pragma[nomagic]
    predicate resolutionDependsOnReturnType(TypePath path) {
      exists(ImplOrTraitItemNode i, AssocFunctionDeclaration target |
        exists(TypeParameter traitTp |
          this.resolutionDependsOnReturnTypeCand(i, target, traitTp, path) and
          not FunctionOverloading::functionResolutionDependsOnPositionalArgumentCand(i, target, _,
            traitTp, _, _)
        )
        or
        // when `traitTp` is also mentioned in a parameter, require that typing of the
        // corresponding argument also needs contextual typing
        exists(int pos0, TypePath prefix |
          this.resolutionDependsOnPositionalAndReturnTypeCand(i, target, path, pos0, prefix) and
          this.hasUnknownTypeAtPos(pos0, prefix)
        )
      )
    }

    string toString() {
      result = afc_ + " at " + selfPos_ + " [" + derefChain.toString() + "; " + borrow + "]"
    }

    Location getLocation() { result = afc_.getLocation() }
  }

  /**
   * Provides logic for resolving implicit `Deref::deref` calls.
   */
  private module ImplicitDeref {
    private newtype TCallDerefCand =
      MkCallDerefCand(AssocFunctionCall afc, FunctionPosition selfPos, DerefChain derefChain) {
        afc.supportsAutoDerefAndBorrow() and
        afc.hasReceiverAtPos(selfPos) and
        afc.hasNoCompatibleTarget(selfPos, derefChain, TSomeBorrowKind(true)) and
        exists(afc.getSelfTypeAtNoBorrow(selfPos, derefChain, TypePath::nil()))
      }

    /** A call with a dereference chain. */
    private class CallDerefCand extends MkCallDerefCand {
      AssocFunctionCall afc;
      FunctionPosition selfPos;
      DerefChain derefChain;

      CallDerefCand() { this = MkCallDerefCand(afc, selfPos, derefChain) }

      Type getTypeAt(TypePath path) {
        result = substituteLookupTraits(afc, afc.getSelfTypeAtNoBorrow(selfPos, derefChain, path)) and
        not result instanceof PseudoType
      }

      string toString() { result = afc + " [" + derefChain.toString() + "]" }

      Location getLocation() { result = afc.getLocation() }
    }

    private module CallSatisfiesDerefConstraintInput implements SatisfiesTypeInputSig<CallDerefCand>
    {
      pragma[nomagic]
      predicate relevantConstraint(CallDerefCand mc, Type constraint) {
        exists(mc) and
        constraint.(TraitType).getTrait() instanceof DerefTrait
      }
    }

    private module CallSatisfiesDerefConstraint =
      SatisfiesType<CallDerefCand, CallSatisfiesDerefConstraintInput>;

    pragma[nomagic]
    private AssociatedTypeTypeParameter getDerefTargetTypeParameter() {
      result.getTypeAlias() = any(DerefTrait ft).getTargetType()
    }

    /**
     * Gets the type of the receiver of `afc` at `path` after applying the implicit
     * dereference inside `impl`, following the existing dereference chain `derefChain`.
     */
    pragma[nomagic]
    Type getDereferencedCandidateReceiverType(
      AssocFunctionCall afc, FunctionPosition selfPos, DerefImplItemNode impl,
      DerefChain derefChain, TypePath path
    ) {
      exists(CallDerefCand cdc, TypePath exprPath |
        cdc = MkCallDerefCand(afc, selfPos, derefChain) and
        CallSatisfiesDerefConstraint::satisfiesConstraintThrough(cdc, impl, _, exprPath, result) and
        exprPath.isCons(getDerefTargetTypeParameter(), path)
      )
    }
  }

  private module ArgSatisfiesBlanketLikeConstraintInput implements
    BlanketImplementation::SatisfiesBlanketConstraintInputSig<AssocFunctionCallCand>
  {
    pragma[nomagic]
    predicate hasBlanketCandidate(
      AssocFunctionCallCand afcc, ImplItemNode impl, TypePath blanketPath,
      TypeParam blanketTypeParam
    ) {
      exists(AssocFunctionCall afc, FunctionPosition selfPos, BorrowKind borrow |
        afcc = MkAssocFunctionCallCand(afc, selfPos, _, borrow) and
        blanketLikeCandidate(afc, _, selfPos, impl, _, blanketPath, blanketTypeParam) and
        // Only apply blanket implementations when no other implementations are possible;
        // this is to account for codebases that use the (unstable) specialization feature
        // (https://rust-lang.github.io/rfcs/1210-impl-specialization.html), as well as
        // cases where our blanket implementation filtering is not precise enough.
        if impl.isBlanketImplementation() then afcc.hasNoCompatibleNonBlanketTarget() else any()
      )
    }
  }

  private module ArgSatisfiesBlanketLikeConstraint =
    BlanketImplementation::SatisfiesBlanketConstraint<AssocFunctionCallCand,
      ArgSatisfiesBlanketLikeConstraintInput>;

  /**
   * A configuration for matching the type of an argument against the type of
   * a function at a function-call adjusted position relevant for dispatch
   * (such as a `self` parameter).
   */
  private module SelfArgIsInstantiationOfInput implements
    IsInstantiationOfInputSig<AssocFunctionCallCand, AssocFunctionType>
  {
    pragma[nomagic]
    additional predicate potentialInstantiationOf0(
      AssocFunctionCallCand afcc, ImplOrTraitItemNode i, AssocFunctionType selfType
    ) {
      exists(
        AssocFunctionCall afc, FunctionPosition selfPos, Function f, TypePath strippedTypePath,
        Type strippedType
      |
        afcc.hasSignature(afc, selfPos, strippedTypePath, strippedType, _, _)
      |
        nonBlanketLikeCandidate(afc, f, selfPos, i, selfType, strippedTypePath, strippedType)
        or
        blanketLikeCandidate(afc, f, selfPos, i, selfType, _, _) and
        ArgSatisfiesBlanketLikeConstraint::satisfiesBlanketConstraint(afcc, i)
      )
    }

    pragma[nomagic]
    predicate potentialInstantiationOf(
      AssocFunctionCallCand afcc, TypeAbstraction abs, AssocFunctionType constraint
    ) {
      potentialInstantiationOf0(afcc, abs, constraint) and
      if abs.(Impl).hasTraitTy()
      then
        // inherent functions take precedence over trait functions, so only allow
        // trait functions when there are no matching inherent functions
        afcc.hasNoInherentTarget()
      else any()
    }

    predicate relevantConstraint(AssocFunctionType constraint) {
      assocFunctionInfo(_, _, _, _, _, constraint, _, _, _, _, _)
    }
  }

  private module SelfArgIsInstantiationOf {
    import ArgIsInstantiationOf<AssocFunctionCallCand, SelfArgIsInstantiationOfInput>

    pragma[nomagic]
    predicate argIsNotInstantiationOf(
      AssocFunctionCall afc, ImplOrTraitItemNode i, FunctionPosition selfPos, DerefChain derefChain,
      BorrowKind borrow, AssocFunctionType selfType
    ) {
      exists(TypePath path |
        argIsNotInstantiationOf(MkAssocFunctionCallCand(afc, selfPos, derefChain, borrow), i,
          selfType, path) and
        not path.isEmpty()
      )
    }

    pragma[nomagic]
    predicate argIsInstantiationOf(
      AssocFunctionCall afc, ImplOrTraitItemNode i, FunctionPosition selfPos, DerefChain derefChain,
      BorrowKind borrow, AssocFunctionType selfType
    ) {
      argIsInstantiationOf(MkAssocFunctionCallCand(afc, selfPos, derefChain, borrow), i, selfType)
    }
  }

  /**
   * A configuration for anti-matching the type of an argument against the type of
   * a function at a function-call adjusted position relevant for dispatch
   * (such as a `self` parameter) in a blanket (like) implementation.
   */
  private module SelfArgIsNotInstantiationOfBlanketLikeInput implements
    IsInstantiationOfInputSig<AssocFunctionCallCand, AssocFunctionType>
  {
    pragma[nomagic]
    predicate potentialInstantiationOf(
      AssocFunctionCallCand afcc, TypeAbstraction abs, AssocFunctionType constraint
    ) {
      exists(AssocFunctionCall afc, FunctionPosition selfPos |
        afcc = MkAssocFunctionCallCand(afc, selfPos, _, _) and
        blanketLikeCandidate(afc, _, selfPos, abs, constraint, _, _) and
        if abs.(Impl).hasTraitTy()
        then
          // inherent functions take precedence over trait functions, so only allow
          // trait functions when there are no matching inherent functions
          afcc.hasNoInherentTarget()
        else any()
      )
    }
  }

  private module SelfArgIsNotInstantiationOfBlanketLike =
    ArgIsInstantiationOf<AssocFunctionCallCand, SelfArgIsNotInstantiationOfBlanketLikeInput>;

  /**
   * A configuration for anti-matching the type of an argument against the type of
   * a function at a function-call adjusted position relevant for dispatch (such as
   * a `self` parameter) in an inherent function.
   */
  private module SelfArgIsNotInstantiationOfInherentInput implements
    IsInstantiationOfInputSig<AssocFunctionCallCand, AssocFunctionType>
  {
    pragma[nomagic]
    predicate potentialInstantiationOf(
      AssocFunctionCallCand afcc, TypeAbstraction abs, AssocFunctionType constraint
    ) {
      SelfArgIsInstantiationOfInput::potentialInstantiationOf0(afcc, abs, constraint) and
      abs.(Impl).isInherent() and
      exists(AssocFunctionCall afc, FunctionPosition selfPos |
        afcc = MkAssocFunctionCallCand(afc, selfPos, _, _)
      |
        selfPos.isTypeQualifier() or
        afc.hasReceiverAtPos(selfPos)
      )
    }
  }

  private module SelfArgIsNotInstantiationOfInherent =
    ArgIsInstantiationOf<AssocFunctionCallCand, SelfArgIsNotInstantiationOfInherentInput>;

  /**
   * A configuration for matching the types of positional arguments against the
   * types of parameters, when needed to disambiguate the call.
   */
  private module OverloadedCallArgsAreInstantiationsOfInput implements
    ArgsAreInstantiationsOfInputSig
  {
    predicate toCheck(ImplOrTraitItemNode i, Function f, TypeParameter traitTp, FunctionPosition pos) {
      FunctionOverloading::functionResolutionDependsOnArgument(i, f, traitTp, pos, _)
    }

    class Call extends AssocFunctionCallCand {
      Type getArgType(FunctionPosition pos, TypePath path) {
        result = this.getAssocFunctionCall().getTypeAt(pos, path)
      }

      predicate hasTargetCand(ImplOrTraitItemNode i, Function f) {
        f = this.resolveCallTargetCand(i)
      }
    }
  }

  private module OverloadedCallArgsAreInstantiationsOf {
    import ArgsAreInstantiationsOf<OverloadedCallArgsAreInstantiationsOfInput>

    pragma[nomagic]
    predicate argsAreNotInstantiationsOf(AssocFunctionCall afc, ImplOrTraitItemNode i) {
      argsAreNotInstantiationsOf(MkAssocFunctionCallCand(afc, _, _, _), i, _)
    }
  }
}

pragma[nomagic]
private Type getFieldExprLookupType(FieldExpr fe, string name, DerefChain derefChain) {
  exists(TypePath path |
    result = inferType(fe.getContainer(), path) and
    name = fe.getIdentifier().getText() and
    isComplexRootStripped(path, result)
  |
    // TODO: Support full derefence chains as for method calls
    path.isEmpty() and
    derefChain = DerefChain::nil()
    or
    exists(DerefImplItemNode impl, TypeParamTypeParameter tp |
      tp = impl.getFirstSelfTypeParameter() and
      path.getHead() = tp and
      derefChain = DerefChain::singleton(impl)
    )
  )
}

pragma[nomagic]
private Type getTupleFieldExprLookupType(FieldExpr fe, int pos, DerefChain derefChain) {
  exists(string name |
    result = getFieldExprLookupType(fe, name, derefChain) and
    pos = name.toInt()
  )
}

/** Gets the root type of the reference expression `ref`. */
pragma[nomagic]
private Type inferRefExprType(RefExpr ref) {
  if ref.isRaw()
  then
    ref.isMut() and result instanceof PtrMutType
    or
    ref.isConst() and result instanceof PtrConstType
  else
    if ref.isMut()
    then result instanceof RefMutType
    else result instanceof RefSharedType
}

/** Gets the root type of the reference node `ref`. */
pragma[nomagic]
private Type inferRefPatType(AstNode ref) {
  exists(boolean isMut |
    ref =
      any(IdentPat ip |
        ip.isRef() and
        if ip.isMut() then isMut = true else isMut = false
      ).getName()
    or
    ref = any(RefPat rp | if rp.isMut() then isMut = true else isMut = false)
  |
    result = getRefType(isMut)
  )
}

pragma[nomagic]
private StructType getStrStruct() { result = TDataType(any(Builtins::Str s)) }

pragma[nomagic]
private Type inferLiteralType(LiteralExpr le, TypePath path, boolean certain) {
  path.isEmpty() and
  exists(Builtins::BuiltinType t | result = TDataType(t) |
    le instanceof CharLiteralExpr and
    t instanceof Builtins::Char and
    certain = true
    or
    le =
      any(NumberLiteralExpr ne |
        t.getName() = ne.getSuffix() and
        certain = true
        or
        // When a number literal has no suffix, the type may depend on the context.
        // For simplicity, we assume either `i32` or `f64`.
        not exists(ne.getSuffix()) and
        certain = false and
        (
          ne instanceof IntegerLiteralExpr and
          t instanceof Builtins::I32
          or
          ne instanceof FloatLiteralExpr and
          t instanceof Builtins::F64
        )
      )
    or
    le instanceof BooleanLiteralExpr and
    t instanceof Builtins::Bool and
    certain = true
  )
  or
  le instanceof StringLiteralExpr and
  (
    path.isEmpty() and result instanceof RefSharedType
    or
    path = TypePath::singleton(getRefTypeParameter(false)) and
    result = getStrStruct()
  ) and
  certain = true
}

pragma[nomagic]
private DynTraitType getFutureTraitType() { result.getTrait() instanceof FutureTrait }

pragma[nomagic]
private AssociatedTypeTypeParameter getFutureOutputTypeParameter() {
  result = getAssociatedTypeTypeParameter(any(FutureTrait ft).getOutputType())
}

pragma[nomagic]
private DynTraitTypeParameter getDynFutureOutputTypeParameter() {
  result.getTraitTypeParameter() = getFutureOutputTypeParameter()
}

pragma[nomagic]
predicate isUnitBlockExpr(BlockExpr be) {
  not be.getStmtList().hasTailExpr() and
  not exists(Callable c |
    be = c.getBody() and
    c = any(ReturnExpr re).getEnclosingCallable()
  ) and
  not be.hasLabel()
}

pragma[nomagic]
private Type inferAsyncUnitBlockExprType(AsyncBlockExpr be, TypePath path) {
  isUnitBlockExpr(be) and
  path = TypePath::singleton(getDynFutureOutputTypeParameter()) and
  result instanceof UnitType
}

pragma[nomagic]
private predicate exprHasUnitType(AstNode e) {
  e = any(IfExpr ie | not ie.hasElse())
  or
  e instanceof WhileExpr
  or
  e instanceof ForExpr
  or
  e instanceof AssignmentOperation
  or
  e = any(BlockExpr be | isUnitBlockExpr(be) and not be.isAsync())
  or
  exists(CallExprImpl::DynamicCallExpr dce |
    e = dce.getArgList() and
    dce.getNumberOfSyntacticArguments() = 0
  )
}

final private class AwaitTarget extends Expr {
  AwaitTarget() { this = any(AwaitExpr ae).getExpr() }

  Type getTypeAt(TypePath path) { result = inferType(this, path) }
}

private module AwaitSatisfiesTypeInput implements SatisfiesTypeInputSig<AwaitTarget> {
  pragma[nomagic]
  predicate relevantConstraint(AwaitTarget term, Type constraint) {
    exists(term) and
    constraint.(TraitType).getTrait() instanceof FutureTrait
  }
}

private module AwaitSatisfiesType = SatisfiesType<AwaitTarget, AwaitSatisfiesTypeInput>;

pragma[nomagic]
private Type inferAwaitExprType(AstNode n, TypePath path) {
  exists(TypePath exprPath |
    AwaitSatisfiesType::satisfiesConstraint(n.(AwaitExpr).getExpr(), _, exprPath, result) and
    exprPath.isCons(getFutureOutputTypeParameter(), path)
  )
}

pragma[nomagic]
private Type inferEmptyArrayListExprType(ArrayListExpr ae) {
  ae.getNumberOfExprs() = 0 and result instanceof ArrayType
}

/**
 * A matching configuration for resolving types of deconstruction patterns like
 * `let Foo { bar } = ...` or `let Some(x) = ...`.
 */
private module DeconstructionPatMatchingInput implements MatchingInputSig {
  import FunctionPositionMatchingInput

  class Declaration extends Input3::Constructor {
    Type getDeclaredType(FunctionPosition pos, TypePath path) {
      result = this.getParameter(pos.asPosition()).getType().getTypeAt(path)
      or
      pos.isReturn() and
      result = this.getType().getTypeAt(path)
    }
  }

  class Access extends Pat instanceof PathAstNode {
    Access() { this instanceof TupleStructPat or this instanceof StructPat }

    Type getTypeArgument(int pos, TypePath path) { none() }

    AstNode getNodeAt(AccessPosition apos) {
      this =
        any(StructPat sp |
          result =
            sp.getPatField(pragma[only_bind_into](sp.getNthStructField(apos.asPosition())
                  .getName()
                  .getText())).getPat()
        )
      or
      result = this.(TupleStructPat).getField(apos.asPosition())
      or
      result = this and
      apos.isReturn()
    }

    Type getInferredType(AccessPosition apos, TypePath path) {
      result = inferType(this.getNodeAt(apos), path)
      or
      // The struct/enum type is supplied explicitly as a type qualifier, e.g.
      // `let Foo::<Bar>::Variant { ... } = ...` or
      // `let Option::<Foo>::Some(x) = ...`.
      apos.isReturn() and
      result = super.getPath().(TypeMention).getTypeAt(path)
    }

    Declaration getTarget() { result = resolvePath(super.getPath()) }
  }
}

private module DeconstructionPatMatching = Matching<DeconstructionPatMatchingInput>;

/**
 * Gets the type of `n` at `path`, where `n` is a pattern for a constructor,
 * either a struct pattern or a tuple-struct pattern.
 */
pragma[nomagic]
private Type inferDeconstructionPatType(AstNode n, TypePath path) {
  exists(DeconstructionPatMatchingInput::Access a, FunctionPosition apos |
    n = a.getNodeAt(apos) and
    result = DeconstructionPatMatching::inferAccessType(a, apos, path)
  )
}

final private class ForIterableExpr extends Expr {
  ForIterableExpr() { this = any(ForExpr fe).getIterable() }

  Type getTypeAt(TypePath path) { result = inferType(this, path) }
}

private module ForIterableSatisfiesTypeInput implements SatisfiesTypeInputSig<ForIterableExpr> {
  predicate relevantConstraint(ForIterableExpr term, Type constraint) {
    exists(term) and
    exists(Trait t | t = constraint.(TraitType).getTrait() |
      // TODO: Remove the line below once we can handle the `impl<I: Iterator> IntoIterator for I` implementation
      t instanceof IteratorTrait or
      t instanceof IntoIteratorTrait
    )
  }
}

pragma[nomagic]
private AssociatedTypeTypeParameter getIteratorItemTypeParameter() {
  result = getAssociatedTypeTypeParameter(any(IteratorTrait t).getItemType())
}

pragma[nomagic]
private AssociatedTypeTypeParameter getIntoIteratorItemTypeParameter() {
  result = getAssociatedTypeTypeParameter(any(IntoIteratorTrait t).getItemType())
}

private module ForIterableSatisfiesType =
  SatisfiesType<ForIterableExpr, ForIterableSatisfiesTypeInput>;

pragma[nomagic]
private Type inferForLoopExprType(AstNode n, TypePath path) {
  // type of iterable -> type of pattern (loop variable)
  exists(ForExpr fe, TypePath exprPath, AssociatedTypeTypeParameter tp |
    n = fe.getPat() and
    ForIterableSatisfiesType::satisfiesConstraint(fe.getIterable(), _, exprPath, result) and
    exprPath.isCons(tp, path)
  |
    tp = getIntoIteratorItemTypeParameter()
    or
    // TODO: Remove once we can handle the `impl<I: Iterator> IntoIterator for I` implementation
    tp = getIteratorItemTypeParameter() and
    inferType(fe.getIterable()) != getArrayTypeParameter()
  )
}

/** Holds if `n` is implicitly dereferenced and/or borrowed. */
cached
predicate implicitDerefChainBorrow(Expr e, DerefChain derefChain, boolean borrow) {
  CachedStage::ref() and
  exists(BorrowKind bk |
    any(AssocFunctionResolution::AssocFunctionCall afc)
        .argumentHasImplicitDerefChainBorrow(e, derefChain, bk) and
    if bk.isNoBorrow() then borrow = false else borrow = true
  )
  or
  e =
    any(FieldExpr fe |
      exists(resolveStructFieldExpr(fe, derefChain))
      or
      exists(resolveTupleFieldExpr(fe, derefChain))
    ).getContainer() and
  not derefChain.isEmpty() and
  borrow = false
}

/**
 * Gets an item (function or tuple struct/variant) that `call` resolves to, if
 * any.
 *
 * The parameter `dispatch` is `true` if and only if the resolved target is a
 * trait item because a precise target could not be determined from the
 * types (for instance in the presence of generics or `dyn` types)
 */
cached
Addressable resolveCallTarget(InvocationExpr call, boolean dispatch) {
  CachedStage::ref() and
  dispatch = false and
  result = call.(NonAssocCallExpr).resolveCallTargetViaPathResolution()
  or
  exists(ImplOrTraitItemNode i |
    i instanceof TraitItemNode and dispatch = true
    or
    i instanceof ImplItemNode and dispatch = false
  |
    result = call.(AssocFunctionResolution::AssocFunctionCall).resolveCallTarget(i, _, _, _) and
    not call instanceof CallExprImpl::DynamicCallExpr and
    not i instanceof Builtins::BuiltinImpl
  )
}

/**
 * Gets the struct field that the field expression `fe` resolves to, if any.
 */
cached
StructField resolveStructFieldExpr(FieldExpr fe, DerefChain derefChain) {
  CachedStage::ref() and
  exists(string name, DataType ty |
    ty = getFieldExprLookupType(fe, pragma[only_bind_into](name), derefChain)
  |
    result = ty.(StructType).getTypeItem().getStructField(pragma[only_bind_into](name)) or
    result = ty.(UnionType).getTypeItem().getStructField(pragma[only_bind_into](name))
  )
}

/**
 * Gets the tuple field that the field expression `fe` resolves to, if any.
 */
cached
TupleField resolveTupleFieldExpr(FieldExpr fe, DerefChain derefChain) {
  CachedStage::ref() and
  exists(int i |
    result =
      getTupleFieldExprLookupType(fe, pragma[only_bind_into](i), derefChain)
          .(StructType)
          .getTypeItem()
          .getTupleField(pragma[only_bind_into](i))
  )
}

private module Input3 implements InputSig3 {
  private import rust as Rust
  private import codeql.rust.dataflow.internal.ModelsAsData

  predicate cacheRevRef() {
    (implicitDerefChainBorrow(_, _, _) implies any())
    or
    (exists(resolveCallTarget(_, _)) implies any())
    or
    (exists(resolveStructFieldExpr(_, _)) implies any())
    or
    (exists(resolveTupleFieldExpr(_, _)) implies any())
    or
    (mayInvokeCallback(_, _) implies any())
  }

  predicate inferTypeForDefaults = M3::inferType/2;

  class UnknownType = T::UnknownType;

  class BoolType extends DataType {
    BoolType() { this.getTypeItem() instanceof Builtins::Bool }
  }

  class AstNode extends Rust::AstNode {
    AstNode getParent() { result = this.getParentNode() }
  }

  AstNode getTypeParameterScope(TypeParameter tp) { result = tp.getScope() }

  final class Expr = ExprImpl;

  abstract private class ExprImpl extends AstNode { }

  private class ExprExpr extends ExprImpl, Rust::Expr { }

  private class ArgListExpr extends ExprImpl, ArgList { }

  class Cast extends Expr, CastExpr {
    TypeMention getType() { result = this.getTypeRepr() }
  }

  class Switch extends Expr, Rust::MatchExpr {
    Expr getExpr() { result = this.getScrutinee() }

    Case getCase(int index) { result = this.getArm(index) }
  }

  class Case extends AstNode, Rust::MatchArm {
    AstNode getAPattern() { result = this.getPat() }

    AstNode getBody() { result = this.getExpr() }
  }

  class ConditionalExpr extends Expr instanceof IfExpr {
    Expr getCondition() { result = super.getCondition() }

    Expr getThen() { result = super.getThen() }

    Expr getElse() { result = super.getElse() }
  }

  class BinaryExpr extends Expr, Rust::BinaryExpr {
    Expr getLeftOperand() { result = super.getLhs() }

    Expr getRightOperand() { result = super.getRhs() }
  }

  class LogicalAndExpr extends BinaryExpr, Rust::LogicalAndExpr { }

  class LogicalOrExpr extends BinaryExpr, Rust::LogicalOrExpr { }

  final class Assignment = AssignmentImpl;

  abstract private class AssignmentImpl extends BinaryExpr { }

  class AssignExpr extends AssignmentImpl, Rust::AssignmentExpr { }

  final class Declaration = DeclarationImpl;

  abstract private class DeclarationImpl extends AstNode {
    abstract TypeMention getDeclaringType();

    abstract TypeMention getType();
  }

  private newtype TVariable =
    TVariableVariable(Rust::Variable v) or
    TConstVariable(Const c) or
    TStaticVariable(Static s)

  class Variable extends TVariable {
    Rust::Variable asLocalVariable() { this = TVariableVariable(result) }

    Const asConst() { this = TConstVariable(result) }

    Static asStatic() { this = TStaticVariable(result) }

    AstNode getDefiningNode() {
      result = this.asLocalVariable().getPat().getName() or
      this.asLocalVariable().isParameter(result.(SelfParam)) or
      result = this.asConst().getName() or
      result = this.asStatic().getName()
    }

    Expr getAnAccess() {
      result = this.asLocalVariable().getAnAccess()
      or
      result = this.asConst().getAnAccess()
      or
      result = this.asStatic().getAnAccess()
    }

    string toString() { result = this.getDefiningNode().toString() }

    Location getLocation() { result = this.getDefiningNode().getLocation() }
  }

  final class VariableDeclaration = VariableDeclarationImpl;

  abstract private class VariableDeclarationImpl extends DeclarationImpl {
    abstract predicate preservesInitializerType();

    abstract AstNode getPattern();

    abstract AstNode getInitializer();

    override TypeMention getDeclaringType() { none() }
  }

  private class LetExprDeclaration extends VariableDeclarationImpl instanceof LetExpr {
    override predicate preservesInitializerType() { super.getPat() instanceof IdentPat }

    override TypeMention getType() { none() }

    override AstNode getPattern() { result = super.getPat() }

    override AstNode getInitializer() { result = super.getScrutinee() }
  }

  private class LetStmtDeclaration extends VariableDeclarationImpl instanceof LetStmt {
    override predicate preservesInitializerType() {
      not super.hasTypeRepr() and
      // Due to "binding modes" the type of the pattern is not necessarily the
      // same as the type of the initializer. However, when the pattern is an
      // identifier pattern, its type is guaranteed to be the same as the type of the
      // initializer.
      super.getPat() instanceof IdentPat
    }

    override TypeMention getType() { result = super.getTypeRepr() }

    override AstNode getPattern() { result = super.getPat() }

    override AstNode getInitializer() { result = LetStmt.super.getInitializer() }
  }

  private class ConstDeclaration extends VariableDeclarationImpl instanceof Const {
    override predicate preservesInitializerType() { none() }

    override TypeMention getType() { result = super.getTypeRepr() }

    override AstNode getPattern() { result = super.getName() }

    override AstNode getInitializer() { result = super.getBody() }
  }

  private class StaticDeclaration extends VariableDeclarationImpl instanceof Static {
    override predicate preservesInitializerType() { none() }

    override TypeMention getType() { result = super.getTypeRepr() }

    override AstNode getPattern() { result = super.getName() }

    override AstNode getInitializer() { result = super.getBody() }
  }

  final class Field = FieldImpl;

  abstract private class FieldImpl extends DeclarationImpl {
    // no case for variants as those can only be destructured using pattern matching
    abstract Struct getStruct();

    override TypeMention getDeclaringType() { result = this.getStruct() }
  }

  private class StructFieldDecl extends FieldImpl instanceof StructField {
    override Struct getStruct() { this = result.getAStructField() }

    override TypeMention getType() { result = StructField.super.getTypeRepr() }
  }

  private class TupleFieldDecl extends FieldImpl instanceof TupleField {
    override Struct getStruct() { this = result.getATupleField() }

    override TypeMention getType() { result = TupleField.super.getTypeRepr() }
  }

  class FieldAccess extends Expr, FieldExpr {
    Expr getReceiver() { result = this.getContainer() }

    Field getField() {
      // mutual recursion; resolving fields requires resolving types and vice versa
      result =
        [
          resolveStructFieldExpr(this, _).(Field),
          resolveTupleFieldExpr(this, _).(Field)
        ]
    }
  }

  Type inferFieldAccessReceiverType(FieldAccess fa, TypePath path) {
    exists(TypePath path0 | result = inferType(fa.getReceiver(), path0) |
      // adjust for implicit deref
      path0.isCons(getRefTypeParameter(_), path)
      or
      not path0.isCons(getRefTypeParameter(_), _) and
      not (result instanceof RefType and path0.isEmpty()) and
      path = path0
    )
  }

  Type inferFieldAccessReceiverTypeContextual(Expr receiver, TypePath path) {
    exists(TypePath path0, Type receiverType |
      result = M3::inferFieldAccessReceiverTypeContextualDefault(_, receiver, path0) and
      receiverType = inferType(receiver) and
      not path0.isEmpty()
    |
      // adjust for implicit deref
      path = TypePath::cons(receiverType.(RefType).getPositionalTypeParameter(0), path0)
      or
      not receiverType instanceof RefType and
      path = path0
    )
  }

  class Return extends Expr, ReturnExpr {
    Expr getExpr() { result = super.getExpr() }
  }

  final class Parameter = ParameterImpl;

  abstract private class ParameterImpl extends VariableDeclarationImpl {
    string getExternalName() { none() } // arguments cannot be passed by name in Rust

    override predicate preservesInitializerType() { none() } // doesn't really matter, since there are no initializers/default values

    override AstNode getInitializer() { none() }
  }

  private class SelfParamParameter extends ParameterImpl, SelfParam {
    override AstNode getPattern() { result = this }

    override TypeMention getType() { result = getSelfParamTypeMention(this) }
  }

  private class ParamParameter extends ParameterImpl, Param {
    override AstNode getPattern() { result = this.getPat() }

    override TypeMention getType() { result = this.getTypeRepr() }
  }

  private class TupleFieldParameter extends ParameterImpl instanceof TupleField {
    override AstNode getPattern() { none() }

    override TypeMention getType() { result = super.getTypeRepr() }
  }

  private class StructFieldParameter extends ParameterImpl instanceof StructField {
    override AstNode getPattern() { none() }

    override TypeMention getType() { result = super.getTypeRepr() }
  }

  final class Callable = CallableImpl;

  class ParameterPosition extends int {
    ParameterPosition() { this = any(FunctionPosition fpos).asPosition() }

    int asPosition() { result = this }

    string toString() { result = this.asPosition().toString() }
  }

  class ArgumentPosition = ParameterPosition;

  predicate parameterMatch(ParameterPosition ppos, ArgumentPosition apos) { ppos = apos }

  abstract private class CallableImpl extends DeclarationImpl {
    abstract TypeParameter getTypeParameter(int pos);

    abstract TypeMention getAdditionalTypeParameterConstraint(TypeParameter tp);

    abstract Parameter getParameter(ParameterPosition i);

    abstract AstNode getBody();
  }

  private class CallableCallable extends CallableImpl instanceof Rust::Callable {
    override TypeMention getDeclaringType() {
      exists(ImplOrTraitItemNode implOrTrait | this = implOrTrait.getAnAssocItem() |
        result = implOrTrait.(Impl).getSelfTy() or
        result = implOrTrait.(Trait)
      )
    }

    override TypeParameter getTypeParameter(int pos) {
      result = TTypeParamTypeParameter(this.(Function).getGenericParamList().getTypeParam(pos))
    }

    override TypeMention getAdditionalTypeParameterConstraint(TypeParameter tp) {
      result =
        tp.(TypeParamTypeParameter).getTypeParam().getAdditionalTypeBound(this, _).getTypeRepr()
    }

    override Parameter getParameter(ParameterPosition i) {
      i = 0 and
      result = super.getSelfParam()
      or
      exists(int pos | result = super.getParam(pos) |
        if this instanceof Method then i = pos + 1 else i = pos
      )
    }

    override TypeMention getType() { result = getReturnTypeMention(this) }

    override AstNode getBody() { result = Rust::Callable.super.getBody() }
  }

  Callable getEnclosingCallable(AstNode node) { result = node.getEnclosingCallable() }

  additional final class Constructor = ConstructorImpl;

  abstract private class ConstructorImpl extends CallableImpl {
    abstract TypeItem getTypeItem();

    override TypeMention getDeclaringType() { result = this.getTypeItem() }

    override TypeMention getAdditionalTypeParameterConstraint(TypeParameter tp) { none() }

    override TypeParameter getTypeParameter(int pos) {
      result = TTypeParamTypeParameter(this.getTypeItem().getGenericParamList().getTypeParam(pos))
    }

    override TypeMention getType() { result = this.getTypeItem() }

    override AstNode getBody() { none() }
  }

  private class StructConstructor extends ConstructorImpl instanceof Struct {
    override TypeItem getTypeItem() { result = this }

    override Parameter getParameter(ParameterPosition i) {
      result = [super.getTupleField(i).(Parameter), super.getNthStructField(i).(Parameter)]
    }
  }

  private class VariantConstructor extends ConstructorImpl instanceof Variant {
    override TypeItem getTypeItem() { result = super.getEnum() }

    override Parameter getParameter(ParameterPosition i) {
      result = [super.getTupleField(i).(Parameter), super.getNthStructField(i).(Parameter)]
    }
  }

  Type getCallableReturnType(Callable c, TypePath path) {
    result = c.(Constructor).getType().getTypeAt(path)
    or
    if c.(Function).isAsync() or c.(ClosureExpr).isAsync()
    then
      path.isEmpty() and
      result = getFutureTraitType()
      or
      exists(TypePath suffix |
        result = getReturnTypeMention(c).getTypeAt(suffix) and
        path = TypePath::cons(getDynFutureOutputTypeParameter(), suffix)
      )
    else result = getReturnTypeMention(c).getTypeAt(path)
  }

  class InvocationResolutionContext = string;

  bindingset[derefChain, borrow]
  private InvocationResolutionContext encodeDerefChainBorrow(
    DerefChain derefChain, BorrowKind borrow
  ) {
    result = derefChain + ";" + borrow
  }

  bindingset[derefChainBorrow]
  private predicate decodeDerefChainBorrow(
    string derefChainBorrow, DerefChain derefChain, BorrowKind borrow
  ) {
    exists(int i |
      i = derefChainBorrow.indexOf(";") and
      derefChain = derefChainBorrow.prefix(i) and
      borrow.toString() = derefChainBorrow.suffix(i + 1)
    )
  }

  private string noDerefChainBorrow() {
    exists(DerefChain derefChain, BorrowKind borrow |
      derefChain.isEmpty() and
      borrow.isNoBorrow() and
      result = encodeDerefChainBorrow(derefChain, borrow)
    )
  }

  class Argument extends Expr {
    string getName() { none() }

    Expr getValue() { result = this }
  }

  final class Invocation = InvocationImpl;

  abstract private class InvocationImpl extends Expr {
    abstract Type getTypeQualifier(TypePath path);

    abstract Type getTypeArgument(int pos, TypePath path);

    abstract Argument getArgument(ArgumentPosition i);

    abstract Callable getTarget(string derefChainBorrow);

    abstract Callable getATargetForTypeQualifierMatching();
  }

  pragma[nomagic]
  private Type getCallExprTypeArgument(CallExpr ce, int pos, TypePath path) {
    exists(Path p |
      p = CallExprImpl::getFunctionPath(ce) and
      result = getPathTypeArgument(p, pos).getTypeAt(path)
    )
  }

  private class AssocFunctionCall extends InvocationImpl instanceof AssocFunctionResolution::AssocFunctionCall
  {
    override Type getTypeQualifier(TypePath path) {
      result = getCallExprTypeQualifier(this, path, _)
    }

    pragma[nomagic]
    override Type getTypeArgument(int pos, TypePath path) {
      result = getCallExprTypeArgument(this, pos, path)
      or
      result =
        this.(MethodCallExpr).getGenericArgList().getTypeArg(pos).(TypeMention).getTypeAt(path)
    }

    override Argument getArgument(ArgumentPosition i) {
      exists(FunctionPosition pos |
        i = pos.asPosition() and
        result = super.getNodeAt(pos)
      )
    }

    pragma[nomagic]
    Type getInferredSelfType(int pos, string derefChainBorrow, TypePath path) {
      exists(FunctionPosition fpos, DerefChain derefChain, BorrowKind borrow |
        result = super.getSelfTypeAt(fpos, derefChain, borrow, path) and
        derefChainBorrow = encodeDerefChainBorrow(derefChain, borrow) and
        super.hasReceiverAtPos(fpos) and
        pos = fpos.asPosition()
      )
    }

    pragma[nomagic]
    Type getInferredNonSelfType(int pos, TypePath path) {
      exists(FunctionPosition fpos |
        not super.hasReceiverAtPos(fpos) and
        result = super.getTypeAt(fpos, path) and
        pos = fpos.asPosition()
      )
    }

    override Callable getTarget(string derefChainBorrow) {
      exists(DerefChain derefChain, BorrowKind borrow |
        derefChainBorrow = encodeDerefChainBorrow(derefChain, borrow) and
        result = super.resolveCallTarget(_, _, derefChain, borrow) // mutual recursion; resolving method calls requires resolving types and vice versa
      )
    }

    override Callable getATargetForTypeQualifierMatching() {
      result = CallExprImpl::getResolvedFunction(this)
    }
  }

  private class NonAssocFunctionCall extends InvocationImpl instanceof NonAssocCallExpr,
    CallExprImpl::CallExprCall
  {
    override Type getTypeQualifier(TypePath path) { none() }

    pragma[nomagic]
    override Type getTypeArgument(int pos, TypePath path) {
      result = getCallExprTypeArgument(this, pos, path)
    }

    override Argument getArgument(ArgumentPosition i) {
      result = NonAssocCallExpr.super.getArgument(i)
    }

    pragma[nomagic]
    private Callable getTarget() { result = super.resolveCallTargetViaPathResolution() }

    override Callable getTarget(string derefChainBorrow) {
      result = this.getTarget() and
      derefChainBorrow = noDerefChainBorrow()
    }

    override Callable getATargetForTypeQualifierMatching() {
      none() // non-assoc function calls cannot have type qualifiers
    }
  }

  abstract private class Construction extends InvocationImpl {
    abstract Constructor getTarget();

    override Callable getTarget(string derefChainBorrow) {
      result = this.getTarget() and
      derefChainBorrow = noDerefChainBorrow()
    }

    override Callable getATargetForTypeQualifierMatching() { result = this.getTarget() }
  }

  private class NonAssocCallConstruction extends Construction instanceof NonAssocCallExpr {
    NonAssocCallConstruction() {
      this instanceof CallExprImpl::TupleStructExpr or
      this instanceof CallExprImpl::TupleVariantExpr
    }

    override Type getTypeQualifier(TypePath path) {
      result = CallExprImpl::getFunctionPath(this).(TypeMention).getTypeAt(path)
    }

    override Type getTypeArgument(int pos, TypePath path) { none() }

    override Argument getArgument(ArgumentPosition i) {
      result = NonAssocCallExpr.super.getArgument(i)
    }

    override Constructor getTarget() { result = super.resolveCallTargetViaPathResolution() }
  }

  abstract private class StructConstruction extends Construction instanceof PathAstNode {
    pragma[nomagic]
    override Constructor getTarget() { result = resolvePath(super.getPath()) }

    override Type getTypeQualifier(TypePath path) {
      result = super.getPath().(TypeMention).getTypeAt(path)
    }

    pragma[nomagic]
    override Type getTypeArgument(int pos, TypePath path) { none() }
  }

  private class StructExprConstruction extends StructConstruction, StructExpr {
    override Argument getArgument(ArgumentPosition i) {
      result =
        this.getFieldExpr(pragma[only_bind_into](this.getNthStructField(i).getName().getText()))
            .getExpr()
    }
  }

  /** A potential nullary struct/variant construction such as `None`. */
  private class PathExprConstruction extends StructConstruction, PathExpr {
    PathExprConstruction() { not exists(CallExpr ce | this = ce.getFunction()) }

    override Argument getArgument(ArgumentPosition i) { none() }
  }

  pragma[nomagic]
  private Type inferNonAssocFunctionCallArgumentType(
    Invocation invocation, ArgumentPosition pos, TypePath path
  ) {
    not invocation instanceof AssocFunctionCall and
    result = inferType(invocation.getArgument(pos), path)
  }

  bindingset[derefChainBorrow]
  Type inferInvocationArgumentType(
    Invocation invocation, string derefChainBorrow, ArgumentPosition pos, TypePath path
  ) {
    result = inferNonAssocFunctionCallArgumentType(invocation, pos, path)
    or
    invocation =
      any(AssocFunctionCall afc |
        result = afc.getInferredSelfType(pos, derefChainBorrow, path)
        or
        result = afc.getInferredNonSelfType(pos, path)
      )
  }

  pragma[nomagic]
  private Type inferInvocationArgumentTypeContextualDefault(
    Invocation invocation, ArgumentPosition pos, Expr arg, DerefChain derefChain, BorrowKind borrow,
    TypePath path
  ) {
    exists(string derefChainBorrow |
      decodeDerefChainBorrow(derefChainBorrow, derefChain, borrow) and
      result =
        M3::inferInvocationArgumentTypeContextualDefault(invocation, derefChainBorrow, pos, path) and
      arg = invocation.getArgument(pos)
    )
  }

  /**
   * Gets the type of `receiver` at `path` after applying `derefChain`, where
   * `receiver` is the `self` argument of a method call.
   *
   * The predicate recursively pops the head of `derefChain` until it becomes
   * empty, at which point the inferred type can be applied back to `receiver`.
   */
  pragma[nomagic]
  private Type inferInvocationSelfArgumentTypeContextual(
    Invocation invocation, Expr receiver, DerefChain derefChain, TypePath path
  ) {
    exists(FunctionPosition pos, BorrowKind borrow, TypePath path0 |
      invocation.(AssocFunctionResolution::AssocFunctionCall).hasReceiverAtPos(pos) and
      result =
        inferInvocationArgumentTypeContextualDefault(invocation, pos.asPosition(), receiver,
          derefChain, borrow, path0)
    |
      borrow.isNoBorrow() and
      path = path0
      or
      // adjust for implicit borrow
      exists(TypePath prefix |
        prefix = TypePath::singleton(borrow.getRefType().getPositionalTypeParameter(0)) and
        path0 = prefix.appendInverse(path)
      )
    )
    or
    // adjust for implicit deref
    exists(
      DerefChain derefChain0, Type t0, TypePath path0, DerefImplItemNode impl, Type selfParamType,
      TypePath selfPath
    |
      t0 = inferInvocationSelfArgumentTypeContextual(invocation, receiver, derefChain0, path0) and
      derefChain0.isCons(impl, derefChain) and
      selfParamType = impl.resolveSelfTypeAt(selfPath)
    |
      result = selfParamType and
      path = selfPath and
      not result instanceof TypeParameter
      or
      exists(TypePath pathToTypeParam, TypePath suffix |
        impl.targetHasTypeParameterAt(pathToTypeParam, selfParamType) and
        path0 = pathToTypeParam.appendInverse(suffix) and
        result = t0 and
        path = selfPath.append(suffix)
      )
    )
  }

  Type inferInvocationArgumentTypeContextual(Argument arg, TypePath path) {
    exists(Invocation invocation, FunctionPosition pos, TypePath path0 |
      result =
        inferInvocationArgumentTypeContextualDefault(invocation, pos.asPosition(), arg, _, _, path0) and
      not invocation.(AssocFunctionResolution::AssocFunctionCall).hasReceiverAtPos(pos)
      or
      pos.asPosition() = 0 and
      result = inferInvocationSelfArgumentTypeContextual(invocation, arg, DerefChain::nil(), path0) and
      not path0.isEmpty()
    |
      if invocation.(AssocFunctionResolution::OperationAssocFunctionCall).implicitBorrowAt(pos, _)
      then
        // adjust for implicit borrow
        path0.isCons(getRefTypeParameter(_), path)
      else path = path0
    )
  }

  Type inferInvocationType(Invocation invocation, TypePath path) {
    exists(TypePath path0 |
      result = M3::inferInvocationTypeDefault(invocation, _, path0) and
      // index expression `x[i]` desugars to `*x.index(i)`, so we must account for
      // the implicit deref
      if invocation instanceof IndexExpr or invocation instanceof DerefExpr
      then path0.isCons(getRefTypeParameter(_), path)
      else path = path0
    )
  }

  Type inferInvocationTypeContextual(Invocation invocation, TypePath path) {
    exists(TypePath path0 |
      result = inferType(invocation, path0) and
      // index expression `x[i]` desugars to `*x.index(i)`, so we must account for
      // the implicit deref
      if invocation instanceof IndexExpr or invocation instanceof DerefExpr
      then path = TypePath::cons(getRefTypeParameter(_), path0)
      else path = path0
    )
  }

  class Closure extends Expr, Callable instanceof Rust::ClosureExpr {
    Expr getDefiningExpr() { result = this }
  }

  class ClosureParameterPseudoType extends T::ClosureParameterPseudoType {
    Parameter getParameter() { result = this.getParam() }
  }

  /**
   * Gets the root type of a closure.
   *
   * We model closures as `dyn Fn` trait object types. A closure might implement
   * only `Fn`, `FnMut`, or `FnOnce`. But since `Fn` is a subtrait of the others,
   * giving closures the type `dyn Fn` works well in practice -- even if not
   * entirely accurate.
   */
  pragma[nomagic]
  private Type closureRootType() {
    result = TDynTraitType(any(FnTrait t)) // always exists because of the mention in `builtins/mentions.rs`
  }

  bindingset[c]
  Type getClosureType(Closure c) {
    result = closureRootType() and
    exists(c)
  }

  /** Gets the path to a closure's `index`th parameter type, where the arity is `arity`. */
  pragma[nomagic]
  private TypePath closureParameterPath(int arity, int index) {
    result =
      TypePath::cons(TDynTraitTypeParameter(_, any(FnTrait t).getTypeParam()),
        TypePath::singleton(getTupleTypeParameter(arity, index)))
  }

  TypePath getClosureParameterTypePath(Parameter p) {
    exists(ClosureExpr ce, int index |
      p = ce.getParam(index) and
      result = closureParameterPath(ce.getNumberOfParams(), index)
    )
  }

  /** Gets the path to a closure's return type. */
  pragma[nomagic]
  private TypePath closureReturnPath() {
    result =
      TypePath::singleton(TDynTraitTypeParameter(any(FnTrait t), any(FnOnceTrait t).getOutputType()))
  }

  bindingset[c]
  TypePath getClosureReturnTypePath(Closure c) {
    result = closureReturnPath() and
    exists(c)
  }

  pragma[nomagic]
  private Type inferClosureArgsType(ClosureExpr ce, TypePath path) {
    path = TypePath::singleton(TDynTraitTypeParameter(_, any(FnTrait t).getTypeParam())) and
    result.(TupleType).getArity() = ce.getNumberOfParams()
  }

  predicate stepLanguageSpecific(AstNode n1, TypePath prefix1, AstNode n2, TypePath prefix2) {
    // When `n2` is `*n1` propagate type information from a raw pointer type
    // parameter at `n1` (all other deref expressions are handled as calls)
    n1 = n2.(DerefExpr).getExpr() and
    prefix1 = TypePath::singleton(getPtrTypeParameter()) and
    prefix2.isEmpty()
    or
    prefix1.isEmpty() and
    (
      prefix2 = TypePath::singleton(getArrayTypeParameter()) and
      (
        n1 = n2.(ArrayListExpr).getAnExpr()
        or
        n2.(ArrayRepeatExpr).getRepeatOperand() = n1
      )
      or
      exists(Struct s |
        n1 = [n2.(RangeExpr).getStart(), n2.(RangeExpr).getEnd()] and
        prefix2 =
          TypePath::singleton(TTypeParamTypeParameter(s.getGenericParamList().getATypeParam())) and
        s = getRangeType(n2)
      )
      or
      n2 =
        any(RefExpr re |
          n1 = re.getExpr() and
          prefix2 = TypePath::singleton(inferRefExprType(re).getPositionalTypeParameter(0))
        )
      or
      exists(BlockExpr be |
        n2 = be and
        n1 = be.getStmtList().getTailExpr() and
        if be.isAsync()
        then prefix2 = TypePath::singleton(getDynFutureOutputTypeParameter())
        else prefix2.isEmpty()
      )
      or
      // Rust closure types like `Fn(A, B) -> C` are syntactic sugar for `Fn<Args = (A, B), Output = C>`,
      // so in calls to a closure, we consider the entire argument list as a single tuple argument.
      exists(CallExprImpl::DynamicCallExpr dce, TupleType tt, int i |
        n1 = dce.getSyntacticPositionalArgument(i) and
        n2 = dce.getArgList() and
        tt.getArity() = dce.getNumberOfSyntacticArguments() and
        prefix2 = TypePath::singleton(tt.getPositionalTypeParameter(i))
      )
      or
      n1 =
        any(IdentPat ip |
          n2 = ip.getName() and
          if ip.isRef()
          then
            exists(boolean isMutable | if ip.isMut() then isMutable = true else isMutable = false |
              prefix2 = TypePath::singleton(getRefTypeParameter(isMutable))
            )
          else prefix2.isEmpty()
        )
      or
      prefix2.isEmpty() and
      (
        n2 = n1.(OrPat).getAPat()
        or
        n2 = n1.(LiteralPat).getLiteral()
        or
        exists(BreakExpr break |
          break.getExpr() = n1 and
          break.getTarget() = n2.(LoopExpr)
        )
        or
        n1 = n2.(MacroExpr).getMacroCall().getMacroCallExpansion() and
        not isPanicMacroCall(n2)
        or
        n1 = n2.(MacroPat).getMacroCall().getMacroCallExpansion()
      )
    )
    or
    n1 =
      any(RefPat rp |
        n2 = rp.getPat() and
        prefix2.isEmpty() and
        exists(boolean isMutable | if rp.isMut() then isMutable = true else isMutable = false |
          prefix1 = TypePath::singleton(getRefTypeParameter(isMutable))
        )
      )
    or
    exists(int i, int arity, TypePath path |
      path = TypePath::singleton(getTupleTypeParameter(arity, i))
    |
      arity = n2.(TupleExpr).getNumberOfFields() and
      n1 = n2.(TupleExpr).getField(i) and
      prefix1.isEmpty() and
      prefix2 = path
      or
      arity = n1.(TuplePat).getTupleArity() and
      n2 = n1.(TuplePat).getField(i) and
      prefix2.isEmpty() and
      prefix1 = path
    )
    or
    exists(TypeParam tp, Enum e |
      n1 = n2.(TryExpr).getExpr() and
      tp = e.getGenericParamList().getGenericParam(0) and
      prefix1 = TypePath::singleton(TTypeParamTypeParameter(tp)) and
      prefix2.isEmpty()
    |
      e instanceof ResultEnum
      or
      e instanceof OptionEnum
    )
  }

  pragma[nomagic]
  private Type inferUnknownType(AstNode n, TypePath path) {
    result = TUnknownType() and
    (
      n.(AssocFunctionResolution::AssocFunctionCall).resolutionDependsOnReturnType(path)
      or
      n.(ArrayListExpr).getNumberOfExprs() = 0 and
      path = TypePath::singleton(getArrayTypeParameter())
    )
  }

  pragma[nomagic]
  Type inferTypeLanguageSpecific(AstNode n, TypePath path) {
    result = inferLiteralType(n, path, false)
    or
    result = inferAwaitExprType(n, path)
    or
    result = inferForLoopExprType(n, path)
    or
    result = inferDeconstructionPatType(n, path)
    or
    result = inferUnknownType(n, path)
  }

  pragma[nomagic]
  Type inferTypeCertainLanguageSpecific(AstNode n, TypePath path) {
    result = inferLiteralType(n, path, true)
    or
    (n instanceof CfgPredExpr or n instanceof CfgPredPat) and
    path.isEmpty() and
    result instanceof BoolType
    or
    result = inferRefPatType(n) and
    path.isEmpty()
    or
    result = inferStructExprType(n, path)
    or
    result = inferStructPatType(n, path)
    or
    result = inferEmptyArrayListExprType(n) and
    path.isEmpty()
    or
    result = inferRangeFullExprType(n) and
    path.isEmpty()
    or
    result = inferTupleRootType(n) and
    path.isEmpty()
    or
    result = inferAsyncUnitBlockExprType(n, path)
    or
    exprHasUnitType(n) and
    path.isEmpty() and
    result instanceof UnitType
    or
    result = inferClosureArgsType(n, path)
  }
}

private module M3 = Make3<Input3>;

predicate inferType = M3::inferType/1;

predicate inferType = M3::inferType/2;

predicate inferTypeCertain = M3::inferTypeCertain/2;

module Consistency = M3::Consistency;

module CachedStage = M3::CachedStage;

private predicate typeTestAstNodeRepr(Input3::AstNode n, string repr) {
  repr = [n.toString(), n.(IdentPat).getName().getText()]
}

module TypeTest implements TestSig {
  private module M = M3::TypeTest<typeTestAstNodeRepr/2>;

  import M

  predicate hasOptionalResult = M::hasOptionalResult/4;
}

/** Provides predicates for debugging the type inference implementation. */
private module Debug {
  Locatable getRelevantLocatable() {
    exists(string filepath, int startline, int startcolumn, int endline, int endcolumn |
      result.getLocation().hasLocationInfo(filepath, startline, startcolumn, endline, endcolumn) and
      filepath.endsWith("/main.rs") and
      startline = 103
    )
  }

  Type debugInferType(AstNode n, TypePath path) {
    n = getRelevantLocatable() and
    result = inferType(n, path)
  }

  Addressable debugResolveCallTarget(InvocationExpr c, boolean dispatch) {
    c = getRelevantLocatable() and
    result = resolveCallTarget(c, dispatch)
  }

  predicate debugConditionSatisfiesConstraint(
    TypeAbstraction abs, TypeMention condition, TypeMention constraint, boolean transitive
  ) {
    abs = getRelevantLocatable() and
    Input2::conditionSatisfiesConstraint(abs, condition, constraint, transitive)
  }

  predicate debugInferShorthandSelfType(ShorthandSelfParameterMention self, TypePath path, Type t) {
    self = getRelevantLocatable() and
    t = self.getTypeAt(path)
  }

  predicate debugTypeMention(TypeMention tm, TypePath path, Type type) {
    tm = getRelevantLocatable() and
    tm.getTypeAt(path) = type
  }

  predicate atLimit = M3::Debug::atLimit/1;

  predicate inferTypeForNodeAtLimit = M3::Debug::inferTypeForNodeAtLimit/2;

  predicate countTypesForNodeAtLimit = M3::Debug::countTypesForNodeAtLimit/2;

  predicate maxTypes = M3::Debug::maxTypes/4;

  predicate maxTypePath = M3::Debug::maxTypePath/4;

  predicate maxTypePaths = M3::Debug::maxTypePaths/4;

  Type debugInferTypeCertain(AstNode n, TypePath path) {
    n = getRelevantLocatable() and
    result = inferTypeCertain(n, path)
  }

  Type debugInferCertainNonUniqueType(AstNode n, TypePath path) {
    n = getRelevantLocatable() and
    Consistency::nonUniqueCertainType(n, path) and
    result = inferTypeCertain(n, path)
  }
}
