/**
 * Provides classes for reasoning about static references to the members of classes and top-levels.
 */
overlay[local?]
module;

private import unified
private import codeql.unified.internal.LocalNameBinding
private import codeql.unified.internal.NameBindingPlugin
private import codeql.unified.internal.mad.LegacyMaD as MaD

cached
private newtype TNameBindingNode =
  TIdentifier(Identifier n) { CachedStage::ref() } or
  TBulkImport(BulkImportingPattern p) or
  TLocalName(LocalName local) or
  TStaticMemberNamespace(ClassLikeDeclaration cls) or
  TInstanceMemberNamespace(ClassLikeDeclaration cls) or
  TTypeParameterNamespace(ClassLikeDeclaration cls) or
  TLocalNamespace(AstNode n) {
    n = any(TopLevel t).getBody() or // Imported names come in scope here
    n instanceof ClassLikeDeclaration
  } or
  TModuleScope(ModuleScopeRepr repr) or
  TFolderScope(Folder folder) or
  TModuleRoot() or
  TTypeSelector(MaD::TypeSelector type) or
  TMemberSelector(MaD::MemberSelector member)

/**
 * A node in a graph, in which name-binding rules are represented as edges between nodes.
 */
class NameBindingNode extends TNameBindingNode {
  predicate isIdentifier(Identifier n) { this = TIdentifier(n) }

  Identifier asIdentifier() { this.isIdentifier(result) }

  predicate isMember(Member m) { this.asIdentifier() = m.getNameNode() }

  predicate isBulkImport(BulkImportingPattern p) { this = TBulkImport(p) }

  predicate isLocalName(LocalName local) { this = TLocalName(local) }

  /** Holds if this represents the set of static members available in the given class. */
  predicate isStaticMemberNamespace(ClassLikeDeclaration cls) { this = TStaticMemberNamespace(cls) }

  /** Holds if this represents the set of instance members available in the given class. */
  predicate isInstanceMemberNamespace(ClassLikeDeclaration cls) {
    this = TInstanceMemberNamespace(cls)
  }

  predicate isInstanceOrStaticMemberNamespace(ClassLikeDeclaration cls) {
    this.isInstanceMemberNamespace(cls) or this.isStaticMemberNamespace(cls)
  }

  /** Holds if this represents the type parameters declared by the given class. */
  predicate isTypeParameterNamespace(ClassLikeDeclaration cls) {
    this = TTypeParameterNamespace(cls)
  }

  /** Holds if this represents the set of members that can be accessed unqualified within the given scope. */
  predicate isLocalNamespace(AstNode n) { this = TLocalNamespace(n) }

  /** Holds if this represents the given module scope. */
  predicate isModuleScopeNode(ModuleScopeRepr repr) { this = TModuleScope(repr) }

  /** Holds if this represents the set of members that can be accessed unqualified within the given folder and subfolders. */
  predicate isFolderScope(Folder folder) { this = TFolderScope(folder) }

  /** Holds if this represents the root namespace in which all named modules are members. */
  predicate isModuleRoot() { this = TModuleRoot() }

  /**
   * Holds if this represents the members of the given type from a model.
   *
   * Static members are members of the meta type, such as `Foo.Type`, whose node also
   * represents references to the type `Foo` itself.
   */
  predicate isTypeSelector(MaD::TypeSelector type) { this = TTypeSelector(type) }

  /**
   * Holds if this represents the static members of the given type from a model, that is, the
   * members of its meta type, or the root namespace itself if `type` is the root.
   */
  predicate isTypeSelectorStaticNamespace(MaD::TypeSelector type) {
    this.isTypeSelector(type.getMetaType())
    or
    type = "" and this.isTypeSelector("")
  }

  /** Holds if this represents the member identified by `member` from a model. */
  predicate isMemberSelector(MaD::MemberSelector member) { this = TMemberSelector(member) }

  /**
   * Gets an AST node wrapped by this name-binding node, if such a node exists.
   *
   * Mainly for debugging purposes.
   */
  AstNode getWrappedAstNode() {
    this.isIdentifier(result)
    or
    this.isBulkImport(result)
    or
    this.isStaticMemberNamespace(result)
    or
    this.isInstanceMemberNamespace(result)
    or
    this.isTypeParameterNamespace(result)
    or
    this.isLocalNamespace(result)
    or
    this.isModuleScopeNode(result)
  }

  string toString() {
    exists(Identifier n | this.isIdentifier(n) and result = "Identifier(" + n + ")")
    or
    exists(BulkImportingPattern p | this.isBulkImport(p) and result = "BulkImport(" + p + ")")
    or
    exists(LocalName local | this.isLocalName(local) and result = "LocalName(" + local + ")")
    or
    exists(ClassLikeDeclaration cls |
      this.isStaticMemberNamespace(cls) and result = "StaticMemberNamespace(" + cls + ")"
    )
    or
    exists(ClassLikeDeclaration cls |
      this.isInstanceMemberNamespace(cls) and result = "InstanceMemberNamespace(" + cls + ")"
    )
    or
    exists(ClassLikeDeclaration cls |
      this.isTypeParameterNamespace(cls) and result = "TypeParameterNamespace(" + cls + ")"
    )
    or
    exists(AstNode n | this.isLocalNamespace(n) and result = "LocalNamespace(" + n + ")")
    or
    exists(ModuleScopeRepr repr |
      this.isModuleScopeNode(repr) and result = "ModuleScope(" + repr + ")"
    )
    or
    exists(Folder folder | this.isFolderScope(folder) and result = "FolderScope(" + folder + ")")
    or
    this.isModuleRoot() and result = "ModuleRoot"
    or
    exists(MaD::TypeSelector type |
      this.isTypeSelector(type) and result = "TypeSelector(" + type + ")"
    )
    or
    exists(MaD::MemberSelector member |
      this.isMemberSelector(member) and result = "MemberSelector(" + member + ")"
    )
  }

  Location getLocation() {
    exists(Identifier n | this.isIdentifier(n) and result = n.getLocation())
    or
    exists(BulkImportingPattern p | this.isBulkImport(p) and result = p.getLocation())
    or
    exists(LocalName local | this.isLocalName(local) and result = local.getLocation())
    or
    exists(ClassLikeDeclaration cls |
      this.isStaticMemberNamespace(cls) and result = cls.getLocation()
    )
    or
    exists(ClassLikeDeclaration cls |
      this.isInstanceMemberNamespace(cls) and result = cls.getLocation()
    )
    or
    exists(ClassLikeDeclaration cls |
      this.isTypeParameterNamespace(cls) and result = cls.getLocation()
    )
    or
    exists(AstNode n | this.isLocalNamespace(n) and result = n.getLocation())
    or
    exists(ModuleScopeRepr repr | this.isModuleScopeNode(repr) and result = repr.getLocation())
  }
}

Identifier getIdentifierFromRef(AstNode n) {
  result = n.(PotentialLocalNameAccess)
  or
  result = getIdentifierFromRef(n.(GenericTypeExpr).getBase())
  or
  result = n.(MemberAccessExpr).getMemberNameNode()
}

private Identifier getImportBindingIdentifier(ImportDeclaration imprt) {
  result = imprt.getPattern().(Identifier)
  or
  result = imprt.getPattern().(NamedPattern).getNameNode()
}

/** Holds if `binding` is only visible in its local scope. */
pragma[nomagic]
private predicate isPrivateToLocalScope(AstNode binding) {
  exists(Stmt member |
    bindingContext(binding, _, member) and
    (
      member = any(ClassLikeDeclaration cls).getAMember() or
      member = any(TopLevel t).getBody().getAStmt()
    ) and
    (binding instanceof NameBinding or binding instanceof BulkImportingPattern) and
    any(NameBindingPlugin p).isPrivateToLocalScope(member, binding)
  )
}

NameBindingNode getNodeFromRef(AstNode n) {
  result.isIdentifier(getIdentifierFromRef(n))
  or
  result.isBulkImport(n)
}

NameBindingNode getModuleNodeFromFile(File f) {
  exists(ModuleScopeRepr mod |
    mod.getAnIncludedFile() = f and
    result.isModuleScopeNode(mod)
  )
}

/** Gets the name-binding node associated with the given uncertain scope node. */
private NameBindingNode getNodeFromUncertainScope(AstNode n) { result.isLocalNamespace(n) }

predicate readStep(NameBindingNode node1, string name, NameBindingNode node2) {
  exists(MemberAccessExpr expr |
    node1 = getNodeFromRef(expr.getBase()) and
    name = expr.getMemberName() and
    node2 = getNodeFromRef(expr)
  )
  or
  exists(PotentialLocalNameAccess access |
    not access.isBindingSite() and
    name = access.getName() and
    node1 = getNodeFromUncertainScope(LocalNameBindingOutput::getAnUncertainScope(access, name)) and
    node2.isIdentifier(access)
  )
  or
  // A self-reference in the RHS of an alias in an extension may refer to a generic
  // parameter of the extended type.
  exists(
    LocalNameBindingOutput::ImplicitLocal local, ClassLikeDeclaration ext, NamespaceNode target
  |
    node2.isLocalName(local) and
    ext.getAMember() = getRhsAlias(local) and
    target.ref() = getNodeFromRef(ext.getExtensionTarget()) and
    node1 = target.toTypeParameterNamespace() and
    name = local.getName()
  )
  or
  exists(Identifier expr |
    isImportPrefix(expr) and
    node1.isModuleRoot() and
    name = expr.getValue() and
    node2 = getNodeFromRef(expr)
  )
}

predicate storeStep(NameBindingNode node1, string name, NameBindingNode node2) {
  exists(ClassLikeDeclaration cls, Member member, NameBinding nameDecl |
    member = cls.getAMember() and
    not isPrivateToLocalScope(nameDecl) and
    nameDecl.getDeclaration() = member and
    node1.isIdentifier(nameDecl) and
    name = nameDecl.getName()
  |
    isInstanceMember(member) and
    node2.isInstanceMemberNamespace(cls)
    or
    isStaticMember(member) and
    node2.isStaticMemberNamespace(cls)
  )
  or
  exists(ClassLikeDeclaration cls, NameBinding nameDecl |
    nameDecl = cls.getATypeParameter().getNameNode() and
    node1.isIdentifier(nameDecl) and
    name = nameDecl.getName() and
    node2.isTypeParameterNamespace(cls)
  )
  or
  exists(TopLevel top, Stmt stmt, NameBinding nameDecl |
    stmt = top.getBody().getAStmt() and
    not isPrivateToLocalScope(nameDecl) and
    nameDecl.getDeclaration() = stmt and
    node1.isIdentifier(nameDecl) and
    name = nameDecl.getName() and
    node2 = getModuleNodeFromFile(top.getFile())
  )
  or
  exists(ModuleScopeRepr mod |
    node1.isModuleScopeNode(mod) and
    mod.hasImportableName(name) and
    node2.isModuleRoot()
  )
  or
  FolderHeuristic::storeStep(node1, name, node2)
  or
  // A nested type is a static member of its enclosing type, and a reference to it is a value
  // of its meta type
  exists(MaD::TypeSelector type, MaD::TypeSelector nested |
    nested = type.append(name) and
    not nested.isMetaType() and
    node1.isTypeSelectorStaticNamespace(nested)
  |
    node2.isTypeSelectorStaticNamespace(type)
    or
    // If the enclosing type is also declared in the database, expose the nested type in the
    // static namespace of the declaration as well
    exists(ClassLikeDeclaration cls |
      isDeclarationOfTypeSelector(cls, type) and
      node2.isStaticMemberNamespace(cls)
    )
  )
  or
  exists(MaD::MemberSelector member |
    node1.isMemberSelector(member) and
    name = member.getName()
  |
    node2.isTypeSelector(member.getTypeString())
    or
    // If the type is also declared in the database, such as a builtin type, expose the
    // members from the model in the namespaces of the declaration as well
    exists(MaD::TypeSelector type, ClassLikeDeclaration cls |
      isDeclarationOfTypeSelector(cls, type)
    |
      member.getTypeString() = type and
      node2.isInstanceMemberNamespace(cls)
      or
      member.getTypeString() = type.getMetaType() and
      node2.isStaticMemberNamespace(cls)
    )
  )
}

/**
 * Gets the qualified name of `cls` based on its syntactic nesting, provided that `cls` is not an
 * extension and is only nested in other non-extension declarations.
 *
 * Unlike `getQualifiedName()`, this does not depend on name binding.
 */
private string getSyntacticQualifiedName(ClassLikeDeclaration cls) {
  not exists(cls.getExtensionTarget()) and
  (
    not cls = any(ClassLikeDeclaration parent).getAMember() and
    result = cls.getName()
    or
    exists(ClassLikeDeclaration parent | cls = parent.getAMember() |
      result = getSyntacticQualifiedName(parent) + "." + cls.getName()
    )
  )
}

/** Holds if `cls` is a declaration of the type named by `type` in a model. */
pragma[nomagic]
private predicate isDeclarationOfTypeSelector(ClassLikeDeclaration cls, MaD::TypeSelector type) {
  getSyntacticQualifiedName(cls) = type
}

predicate valueStep(NameBindingNode node1, NameBindingNode node2) {
  // A self-reference in the RHS of a member alias may refer to a generic parameter of its class.
  exists(LocalNameBindingOutput::ImplicitLocal local, TypeAliasDeclaration alias, TypeParameter tp |
    node2.isLocalName(local) and
    alias = getRhsAlias(local) and
    tp = any(ClassLikeDeclaration cls | alias = cls.getAMember()).getATypeParameter() and
    tp.getName() = alias.getName() and
    node1.isIdentifier(tp.getNameNode())
  )
  or
  exists(PotentialLocalNameAccess access |
    access.isBindingSite() and
    node1.isIdentifier(access) and
    node2.isLocalName(access.getLocalName())
    or
    not access.isBindingSite() and
    node1.isLocalName(access.getLocalName()) and
    node2.isIdentifier(access)
  )
  or
  exists(ClassLikeDeclaration cls |
    node1.isStaticMemberNamespace(cls) and
    node2.isIdentifier(cls.getNameNode())
  )
  or
  exists(ClassLikeDeclaration cls |
    node1.isStaticMemberNamespace(cls) and
    node2.isLocalNamespace(cls)
  )
  or
  exists(TopLevel top |
    node1 = getModuleNodeFromFile(top.getFile()) and
    node2.isLocalNamespace(top.getBody()) // implicitly import own module
  )
  or
  exists(ImportDeclaration imprt |
    node1 = getNodeFromRef(imprt.getImportedExpr()) and
    node2 = getNodeFromRef(getImportBindingIdentifier(imprt))
  )
  or
  exists(BulkImportingPattern p, AstNode scope, AstNode declaration |
    bindingContext(p, scope, declaration) and
    node1 = getNodeFromRef(p)
  |
    node2 = getNodeFromUncertainScope(scope)
    or
    // Bulk re-exporting declarations
    exists(TopLevel top |
      declaration = top.getBody().getAStmt() and
      not isPrivateToLocalScope(p) and
      node2 = getModuleNodeFromFile(top.getFile())
    )
  )
  or
  exists(NamedPattern p |
    node1 = getNodeFromRef(p.getNameNode()) and
    node2 = getNodeFromRef(p.getSubPattern())
  )
  or
  // Extensions have unqualified access to the members and type parameters of the type they extend.
  exists(ClassLikeDeclaration extension | node2.isLocalNamespace(extension) |
    node1 = getNodeFromRef(extension.getExtensionTarget())
    or
    exists(NamespaceNode target |
      target.ref() = getNodeFromRef(extension.getExtensionTarget()) and
      node1 = target.toTypeParameterNamespace()
    )
  )
  or
  FolderHeuristic::valueStep(node1, node2)
  or
  exists(ClassLikeDeclaration cls, LocalNameBindingOutput::ImplicitLocal self |
    node1.isIdentifier(cls.getNameNode()) and
    node2.isLocalName(self) and
    self.hasNameAndScope(any(NameBindingPlugin p).getStaticSelfName(cls), cls)
  )
  or
  exists(TopLevel top |
    node1.isTypeSelector("") and
    node2.isLocalNamespace(top.getBody())
  )
}

private predicate isImportPrefix(Expr e) {
  e = any(ImportDeclaration impr).getImportedExpr()
  or
  exists(MemberAccessExpr member |
    isImportPrefix(member) and
    e = member.getBase()
  )
}

predicate inheritanceStep(NameBindingNode supertype, NameBindingNode subtype) {
  exists(ClassLikeDeclaration cls, BaseType base |
    base = cls.getABaseType() and
    supertype = getNodeFromRef(base.getType()) and
    subtype.isStaticMemberNamespace(cls)
  )
}

predicate extensionStep(NameBindingNode extension, NameBindingNode targetClass) {
  exists(ClassLikeDeclaration cls |
    targetClass = getNodeFromRef(cls.getExtensionTarget()) and
    extension.isStaticMemberNamespace(cls)
  )
}

signature module TrackInputSig {
  /** Holds if the forward-flow of `node` should be tracked. */
  predicate shouldTrack(NameBindingNode node);

  default NameBindingNode getMember(NamespaceNode namespace, string name) {
    result = namespace.getMember(name)
  }

  default predicate additionalValueStep(NameBindingNode node1, NameBindingNode node2) { none() }
}

/** Creates a module for tracking flow through the name-binding graph. */
module Track<TrackInputSig Input> {
  private import Input

  /** Gets a name-binding node to which `node` can flow. */
  NameBindingNode track(NameBindingNode node) {
    shouldTrack(node) and
    result = node
    or
    exists(NameBindingNode prev | prev = track(node) | valueStepEx(prev, result))
  }

  pragma[nomagic]
  private predicate derivedStoreReadStep0(
    NamespaceNode namespace, string name, NameBindingNode node2
  ) {
    readStep(namespace.ref(), name, node2)
  }

  /**
   * Holds if `node1 -> node2` is derived by combining a store and a read step, with zero or more value steps and inheritance steps in-between.
   */
  pragma[nomagic]
  private predicate derivedStoreReadStep(NameBindingNode node1, NameBindingNode node2) {
    exists(NamespaceNode namespace, string name |
      node1 = getMember(namespace, name) and // getMember() combines a store step with subsequent inheritance steps
      derivedStoreReadStep0(namespace, name, node2) and
      node1 != node2
    )
  }

  /** Holds if there is an effective value step `node1 -> node2`. */
  pragma[inline]
  private predicate valueStepEx(NameBindingNode node1, NameBindingNode node2) {
    valueStep(node1, node2)
    or
    derivedStoreReadStep(node1, node2)
    or
    additionalValueStep(node1, node2)
  }
}

/** Holds if the member represented by `node` can be inherited. */
pragma[nomagic]
private predicate isInheritableMemberNode(NameBindingNode node) {
  exists(NameBinding decl |
    node.isIdentifier(decl) and
    isInheritableMember(decl.getDeclaration())
  )
  or
  // Members from a model are inherited if the model applies to subtypes
  exists(MaD::MemberSelector member |
    node.isMemberSelector(member) and
    member.getSubtypesFlag() = true
  )
  or
  // Nested types from a model are inherited
  node.isTypeSelector(_)
}

/** A name-binding node that can have members. */
class NamespaceNode extends NameBindingNode {
  cached
  NamespaceNode() {
    CachedStage::ref() and
    storeStep(_, _, this)
    or
    inheritanceStep(_, this)
    or
    this.isInstanceMemberNamespace(_)
    or
    this.isStaticMemberNamespace(_)
    or
    this.isTypeSelector(_)
  }

  /** Gets a name-binding node that may refer to this namespace. */
  cached
  NameBindingNode ref() { CachedStage::ref() and result = TrackNamespace::track(this) }

  /** Gets an own (non-inherited) member of this namespace of the given name. */
  NameBindingNode getOwnMember(string name, ShadowingKeyOpt shadowingKey) {
    storeStep(result, name, this) and
    shadowingKey = getShadowingKey(result)
  }

  /** Gets an own (non-inherited) member of this namespace of the given name. */
  NameBindingNode getOwnMember(string name) { result = this.getOwnMember(name, _) }

  /** If this is the static namespace for a class or model type, gets the corresponding instance namespace. */
  NamespaceNode toInstanceNamespace() {
    exists(ClassLikeDeclaration cls |
      this.isStaticMemberNamespace(cls) and
      result.isInstanceMemberNamespace(cls)
    )
    or
    exists(MaD::TypeSelector type |
      this.isTypeSelectorStaticNamespace(type) and
      result.isTypeSelector(type)
    )
  }

  /** If this is the instance namespace for a class or model type, gets the corresponding static namespace. */
  NamespaceNode toStaticNamespace() { result.toInstanceNamespace() = this }

  /** If this is the static namespace for a class, gets its type-parameter namespace. */
  NamespaceNode toTypeParameterNamespace() {
    exists(ClassLikeDeclaration cls |
      this.isStaticMemberNamespace(cls) and
      result.isTypeParameterNamespace(cls)
    )
  }

  private NamespaceNode getAnExtension1() { extensionStep(result, this.ref()) }

  /** Gets a namespace that is an extension (i.e. containing extension methods) of this node. */
  NamespaceNode getAnExtension() {
    result = this.getAnExtension1()
    or
    // `extensionStep` connects the static namespaces of classes.
    // Add the corresponding extension relation between the instance namespaces.
    result = this.toStaticNamespace().getAnExtension1().toInstanceNamespace()
  }

  private NamespaceNode getAnInheritanceParent1() { inheritanceStep(result.ref(), this) }

  /** Gets a namespace from which this namespace inherits directly. */
  NamespaceNode getAnInheritanceParent() {
    result = this.getAnInheritanceParent1()
    or
    // `inheritanceStep` connects the static namespaces of classes.
    // Add the corresponding inheritance relation between the instance namespaces.
    result = this.toStaticNamespace().getAnInheritanceParent1().toInstanceNamespace()
  }

  /** Gets a namespace that directly inherits from this one. */
  NamespaceNode getAnInheritanceChild() { result.getAnInheritanceParent() = this }

  pragma[nomagic]
  private predicate hasOwnMemberWithShadowingKey(string name, string shadowingKey) {
    exists(this.getOwnMember(name, any(ShadowingKeyOpt opt | opt.asSome() = shadowingKey)))
  }

  /**
   * Gets the namespace whose extensions include this one, or this namespace itself if it
   * is extended.
   */
  private NamespaceNode getExtensionGroupRoot() {
    this = result.getAnExtension()
    or
    exists(this.getAnExtension()) and
    result = this
  }

  /**
   * Gets a namespace whose own members belong to the same type as this namespace, that is,
   * the extended namespace or one of its extensions.
   */
  private NamespaceNode getAnExtensionGroupMember() {
    exists(NamespaceNode root | root = this.getExtensionGroupRoot() |
      result = root or result = root.getAnExtension()
    )
  }

  /**
   * Gets a potential member of this namespace of the given name.
   *
   * Unlike `getMember`, this predicate does not filter away invalid members.
   */
  pragma[nomagic]
  NameBindingNode getMemberFull(string name, ShadowingKeyOpt shadowingKey) {
    result = this.getOwnMember(name) and
    shadowingKey = getShadowingKey(result)
    or
    result = this.getAnExtensionGroupMember().getMemberFull(name, shadowingKey)
    or
    not this.hasOwnMemberWithShadowingKey(name, shadowingKey.asSome()) and
    result = this.getAnInheritanceParent().getMemberFull(name, shadowingKey) and
    isInheritableMemberNode(result)
  }

  /**
   * Holds if the type of this namespace declares a member `name` with the given shadowing key,
   * either directly or in one of its extensions.
   */
  pragma[nomagic]
  private predicate hasGroupMemberWithShadowingKey(string name, string shadowingKey) {
    this.hasOwnMemberWithShadowingKey(name, shadowingKey)
    or
    this.getAnExtensionGroupMember().hasOwnMemberWithShadowingKey(name, shadowingKey)
  }

  private NameBindingNode getMember(string name, ShadowingKeyOpt shadowingKey) {
    CachedStage::ref() and
    not exists(Member m | result.isMember(m) | isInvalidMember(this, m)) and
    (
      result = this.getOwnMember(name) and
      shadowingKey = getShadowingKey(result)
      or
      result = this.getAnExtensionGroupMember().getMember(name, shadowingKey)
      or
      // Members declared in the type or any of its extensions shadow inherited members,
      // regardless of which declaration introduced the inheritance.
      exists(NamespaceNode parent |
        parent = this.getAnInheritanceParent() and
        not this.hasGroupMemberWithShadowingKey(name, shadowingKey.asSome()) and
        result = parent.getMember(name, shadowingKey) and
        isInheritableMemberNode(result)
      )
    )
  }

  /** Gets a member of this namespace of the given name. */
  cached
  NameBindingNode getMember(string name) { result = this.getMember(name, _) }
}

private predicate typeAliasValueStep(NameBindingNode node1, NameBindingNode node2) {
  exists(TypeAliasDeclaration decl |
    node1 = getNodeFromRef(decl.getType()) and
    node2.isIdentifier(decl.getNameNode())
  )
}

private module TrackNamespaceInput implements TrackInputSig {
  predicate shouldTrack(NameBindingNode node) { node instanceof NamespaceNode }

  NameBindingNode getMember(NamespaceNode namespace, string name) {
    result = namespace.getMemberFull(name, _)
  }

  predicate additionalValueStep(NameBindingNode node1, NameBindingNode node2) {
    typeAliasValueStep(node1, node2)
  }
}

private module TrackNamespace = Track<TrackNamespaceInput>;

bindingset[node1, node2]
pragma[inline_late]
private predicate sameName(Identifier node1, Identifier node2) {
  node1.getValue() = node2.getValue()
}

/**
 * Holds if `decl` is a trivial local alias for an imported name.
 *
 * Declaration-tracking usually stops at type-aliases, but trivial aliases
 * will be passed through.
 */
pragma[nomagic]
predicate isTrivialNameAlias(NameBinding decl) {
  exists(ImportDeclaration imprt |
    decl = getImportBindingIdentifier(imprt) and
    sameName(decl, getIdentifierFromRef(imprt.getImportedExpr()))
  )
}

private module TrackNameBindingInput implements TrackInputSig {
  predicate shouldTrack(NameBindingNode node) {
    exists(NameBinding decl |
      node.isIdentifier(decl) and
      not isTrivialNameAlias(decl)
    )
    or
    node.isTypeSelector(_)
    or
    node.isMemberSelector(_)
  }
}

private module TrackNameBinding = Track<TrackNameBindingInput>;

private module TrackTypeSelectorThroughAliasesInput implements TrackInputSig {
  predicate shouldTrack(NameBindingNode node) { node.isTypeSelector(_) }

  predicate additionalValueStep(NameBindingNode node1, NameBindingNode node2) {
    typeAliasValueStep(node1, node2)
  }
}

private module TrackTypeSelectorThroughAliases = Track<TrackTypeSelectorThroughAliasesInput>;

/** Gets a name-binding node that may refer to the given declaration. */
private NameBindingNode trackNameBinding(NameBinding decl) {
  exists(NameBindingNode start |
    start.isIdentifier(decl) and
    result = TrackNameBinding::track(start)
  )
}

/**
 * Gets a name-binding node that may refer to the given type from a model.
 *
 * A reference to a type is a value of its meta type, so this tracks the node of the meta type.
 */
NameBindingNode trackTypeSelector(MaD::TypeSelector type) {
  exists(NameBindingNode start |
    start.isTypeSelectorStaticNamespace(type) and
    result = TrackNameBinding::track(start)
  )
}

/** Gets a name-binding node that may refer to the given member from a model. */
NameBindingNode trackMemberSelector(MaD::MemberSelector member) {
  exists(NameBindingNode start |
    start.isMemberSelector(member) and
    result = TrackNameBinding::track(start)
  )
}

/** Gets a name-binding node that may refer to the given model type through type aliases. */
NameBindingNode trackTypeSelectorThroughAliases(MaD::TypeSelector type) {
  exists(NameBindingNode start |
    start.isTypeSelectorStaticNamespace(type) and
    result = TrackTypeSelectorThroughAliases::track(start)
  )
}

/** Holds if `node` should be included in the debug view. */
private signature predicate relevantNodeSig(AstNode node);

module DebugGraph<relevantNodeSig/1 relevantNode> {
  private predicate relevantNameBindingNode(NameBindingNode node) {
    relevantNode(node.getWrappedAstNode())
    or
    // Also consider LocalName to be relevant if any of its accesses are relevant
    exists(LocalName name |
      node.isLocalName(name) and
      relevantNode(any(PotentialLocalNameAccess ac | ac.getLocalName() = name))
    )
    or
    // Always include module root
    node.isModuleRoot()
  }

  query predicate nodes(NameBindingNode node, string key, string value) {
    relevantNameBindingNode(node) and
    key = "semmle.label" and
    value = node.toString()
  }

  query predicate edges(NameBindingNode node1, NameBindingNode node2, string key, string value) {
    key = "semmle.label" and
    relevantNameBindingNode(node1) and
    relevantNameBindingNode(node2) and
    (
      valueStep(node1, node2) and value = ""
      or
      exists(string name |
        readStep(node1, name, node2) and
        value = "read(" + name + ")"
        or
        storeStep(node1, name, node2) and
        value = "store(" + name + ")"
      )
      or
      inheritanceStep(node1, node2) and
      value = "inheritedBy"
      or
      extensionStep(node1, node2) and
      value = "extensionOf"
    )
  }
}

/**
 * Implements a folder-based heuristic for linking up top-level names
 * between files that are not included in any module scope.
 */
private module FolderHeuristic {
  private predicate topLevelNameDef(File file, string name, NameBindingNode node) {
    exists(TopLevel top, Stmt stmt, NameBinding nameDecl |
      top.getFile() = file and
      stmt = top.getBody().getAStmt() and
      not isPrivateToLocalScope(nameDecl) and
      nameDecl.getDeclaration() = stmt and
      name = nameDecl.getName() and
      node.isIdentifier(nameDecl)
    )
  }

  private predicate uniqueTopLevelName(File file, string name) {
    file = unique(File f | topLevelNameDef(f, name, _))
  }

  /**
   * Holds if `file` has one of the definitions of the given ambiguous name.
   *
   * A name is considered "ambiguous" if there is more than one file exporting it.
   */
  private predicate ambiguousTopLevelName(File file, string name) {
    topLevelNameDef(file, name, _) and
    not uniqueTopLevelName(file, name)
  }

  /** Holds if `folder` contains one or more definitions of the given ambiguous name */
  private predicate containsDef(Folder folder, string name) {
    exists(File f |
      ambiguousTopLevelName(f, name) and
      folder = f.getParentContainer+()
    )
  }

  /**
   * Holds if `folder` has two or more subfolders containing a definition of `name`.
   */
  private predicate hasConflictingDefs(Folder folder, string name) {
    // Check for "two or more" using `exists(X) and not exists(unique(X))`
    containsDef(folder.getAFolder(), name) and
    not exists(unique(Folder child | child = folder.getAFolder() and containsDef(child, name)))
  }

  /**
   * Holds if `folder` is an outermost folder containing exactly one definition of `name`.
   *
   * This means `folder` should act as the scope of that definition.
   */
  private predicate isOutermostNonConflictingScope(Folder folder, string name) {
    containsDef(folder, name) and
    hasConflictingDefs(folder.getParentContainer(), name) and
    not hasConflictingDefs(folder, name)
  }

  /**
   * Gets the scope into which a definition of `name` appearing in `folder` should target.
   */
  private Folder getOutermostNonConflictingScope(Folder folder, string name) {
    isOutermostNonConflictingScope(folder, name) and
    result = folder
    or
    result = getOutermostNonConflictingScope(folder.getParentContainer(), name) and
    containsDef(folder, name) // Prune to the subfolder actually containing the definition
  }

  predicate storeStep(NameBindingNode node1, string name, NameBindingNode node2) {
    exists(File file | topLevelNameDef(file, name, node1) |
      node2.isFolderScope(getOutermostNonConflictingScope(file.getParentContainer(), name))
      or
      uniqueTopLevelName(file, name) and
      node2.isFolderScope(any(Folder f | f.getRelativePath() = ""))
    )
  }

  predicate valueStep(NameBindingNode node1, NameBindingNode node2) {
    exists(TopLevel top |
      node1.isFolderScope(top.getFile().getParentContainer()) and
      node2.isLocalNamespace(top.getBody()) and
      not top.getFile() = any(ModuleScopeRepr r).getAnIncludedFile()
    )
    or
    exists(Folder folder |
      node1.isFolderScope(folder.getParentContainer()) and
      node2.isFolderScope(folder)
    )
  }
}

/**
 * Gets the non-extension class-like declaration extended by the extension `ext`.
 *
 * Consider using `ClassLikeElement` instead of this predicate.
 */
cached
ClassLikeDeclaration getExtendedDeclaration(ClassLikeDeclaration ext) {
  CachedStage::ref() and
  not exists(result.getExtensionTarget()) and
  exists(NamespaceNode ns |
    ns.isStaticMemberNamespace(result) and
    ns.getAnExtension().isStaticMemberNamespace(ext)
  )
}

/**
 * Gets the class in whose namespace unqualified member accesses in `scope` should be resolved:
 * the extended declaration if `scope` is a resolvable extension, otherwise `scope` itself.
 */
private ClassLikeDeclaration getMemberLookupClass(ClassLikeDeclaration scope) {
  result = getExtendedDeclaration(scope)
  or
  not exists(getExtendedDeclaration(scope)) and
  result = scope
}

/**
 * A name-binding node that can be the target of an unqualified member access, that is,
 * a member declaration, or a type or member from a model.
 */
final class MemberTargetNode extends NameBindingNode {
  MemberTargetNode() {
    this.asIdentifier() instanceof NameBinding
    or
    this.isTypeSelector(_)
    or
    this.isMemberSelector(_)
  }
}

/**
 * Gets a namespace in which unqualified member accesses in `scope` should be looked up.
 *
 * `instanceAccess` indicates whether this is the namespace of instance members or static members.
 */
private NamespaceNode getMemberLookupNamespace(ClassLikeDeclaration scope, boolean instanceAccess) {
  exists(ClassLikeDeclaration cls | cls = getMemberLookupClass(scope) |
    instanceAccess = true and
    result.isInstanceMemberNamespace(cls)
    or
    instanceAccess = false and
    result.isStaticMemberNamespace(cls)
  )
  or
  // An extension of a type that is only known from a model
  exists(MaD::TypeSelector type |
    not exists(getExtendedDeclaration(scope)) and
    trackTypeSelectorThroughAliases(type) = getNodeFromRef(scope.getExtensionTarget())
  |
    instanceAccess = true and
    result.isTypeSelector(type)
    or
    instanceAccess = false and
    result.isTypeSelectorStaticNamespace(type)
  )
}

/**
 * Holds if `access` may resolve to `target` through the enclosing `accessingClass`.
 *
 * `instanceAccess` indicates whether this member should be accessed as an instance of `accessingClass`
 * or as a static member.
 */
private predicate unqualifiedMemberAccessCand(
  PotentialLocalNameAccess access, boolean instanceAccess, MemberTargetNode target,
  ClassLikeDeclaration accessingClass
) {
  not access instanceof NameBinding and
  (
    // Resolved by local scoping
    exists(LocalName local, NameBinding binding |
      target.isIdentifier(binding) and
      binding.getLocalName() = local and
      access.getLocalName() = local and
      binding.getDeclaration() = accessingClass.getAMember()
    |
      instanceAccess = true and
      isInstanceMember(binding.getDeclaration())
      or
      instanceAccess = false and
      isStaticMember(binding.getDeclaration())
    )
    or
    // Resolved in an uncertain scope
    exists(string name, ClassLikeDeclaration scope |
      name = access.getName() and
      scope = LocalNameBindingOutput::getAnUncertainScope(access, name) and
      accessingClass = getMemberLookupClass(scope) and
      getMemberLookupNamespace(scope, instanceAccess).getMember(name) = target
    )
  )
}

private int unqualifiedMemberAccessDepth(PotentialLocalNameAccess access) {
  result = max(AstNode scope | unqualifiedMemberAccessCand(access, _, _, scope) | scope.getDepth())
}

/**
 * Holds if `access` is an unqualified access to `target`.
 *
 * `accessingClass` is the enclosing class in which the member was found, and
 * `instanceAccess` indicates if it is an instance member or static member.
 */
cached
predicate unqualifiedMemberAccess(
  PotentialLocalNameAccess access, boolean instanceAccess, MemberTargetNode target,
  ClassLikeDeclaration accessingClass
) {
  CachedStage::ref() and
  unqualifiedMemberAccessCand(pragma[only_bind_into](access), instanceAccess, target,
    pragma[only_bind_into](accessingClass)) and
  accessingClass.getDepth() = unqualifiedMemberAccessDepth(access)
}

module Public {
  /**
   * An expression that accesses a named member, either with an explicit base (`MemberAccessExpr`)
   * or with an implicit base (`UnqualifiedMemberAccess`).
   */
  abstract private class MemberAccessImpl extends Expr {
    /** Gets the name of the member being accessed. */
    abstract string getMemberName();
  }

  final class MemberAccess = MemberAccessImpl;

  private class MemberAccessExprImpl extends MemberAccessImpl instanceof MemberAccessExpr {
    override string getMemberName() { result = MemberAccessExpr.super.getMemberName() }
  }

  /**
   * A name node appearing in an unqualified position, referring to a member of an enclosing class.
   */
  class UnqualifiedMemberAccess extends Identifier, MemberAccessImpl {
    private boolean instanceAccess;
    private ClassLikeDeclaration accessingClass;

    UnqualifiedMemberAccess() { unqualifiedMemberAccess(this, instanceAccess, _, accessingClass) }

    /** Gets the name binding of the member being accessed, if it is declared in the database. */
    NameBinding getTarget() { getUnqualifiedMemberAccessTarget(this).isIdentifier(result) }

    /** Gets the enclosing class whose (possibly inherited) member is being accessed. */
    ClassLikeDeclaration getAccessingClass() { result = accessingClass }

    /** Holds if this is an instance access on the accessing class. */
    predicate isInstanceAccess() { instanceAccess = true }

    /** Gets the local variable implicitly referenced as the base of this access. */
    cached
    LocalVariable getImplicitQualifierVariable() {
      ResolveImplicitReceiverAccess::access(this, result)
    }

    /** Gets the simple name of this identifier, that is, the name of the member being accessed. */
    override string getMemberName() { result = this.getValue() }
  }
}

/**
 * Gets the name-binding node of the member accessed by the unqualified member access `access`,
 * which is either a member declaration, or a type or member from a model.
 */
MemberTargetNode getUnqualifiedMemberAccessTarget(UnqualifiedMemberAccess access) {
  unqualifiedMemberAccess(access, _, result, _)
}

/** Gets the declaration being accessed by identifier `i`, as determined by static name binding. */
cached
NameBinding getStaticBindingTargetFromIdentifier(Identifier i) {
  CachedStage::ref() and
  // For unqualified accesses, use the shadowing-aware lookup
  result = i.(UnqualifiedMemberAccess).getTarget()
  or
  // For others, just follow the name binding graph
  not i instanceof UnqualifiedMemberAccess and
  trackNameBinding(result).asIdentifier() = i
}

/**
 * Gets the declaration being accessed by `access`, as determined by static name binding.
 *
 * Unlike `getStaticBindingTargetFromIdentifier`, this works with any AST node that contains
 * a reference to an identifier, for example `x.foo` and `foo<Int>` resolve to whatever the
 * identifiers `foo` resolve to.
 */
NameBinding getStaticBindingTargetFromRef(AstNode access) {
  result = getStaticBindingTargetFromIdentifier(getIdentifierFromRef(access))
}

/**
 * Gets the type being accessed by `access`, if any.
 */
Identifier getTypeFromRef(AstNode access) {
  result = getStaticBindingTargetFromRef(access) and
  (
    result = any(ClassLikeDeclaration c).getNameNode()
    or
    result = any(TypeAliasDeclaration t).getNameNode()
    or
    result = any(TypeParameter t).getNameNode()
    or
    result = any(AssociatedTypeDeclaration t).getNameNode()
  )
}

/** Holds if `access` is a reference to a type. */
predicate isTypeRef(AstNode access) {
  exists(getTypeFromRef(access))
  or
  not exists(getStaticBindingTargetFromRef(access)) and
  trackTypeSelector(_) = getNodeFromRef(access)
}

/**
 * Gets the alias-expanded type being accessed by `access`, if any.
 */
Identifier getExpandedTypeFromRef(AstNode access) {
  result = getTypeFromRef(access) and
  not result = any(TypeAliasDeclaration t).getNameNode()
  or
  exists(TypeAliasDeclaration t, Identifier rhs |
    t.getNameNode() = getTypeFromRef(access) and
    rhs = getExpandedTypeFromRef(t.getType())
  |
    not rhs = t.getATypeParameter().getNameNode() and
    result = rhs
    or
    exists(int pos |
      rhs = t.getTypeParameter(pos).getNameNode() and
      result = getExpandedTypeFromRef(access.(GenericTypeExpr).getTypeArgument(pos))
    )
  )
}

/**
 * Gets the name of the implicit receiver parameter in scope at `callable` (possibly declared by an outer callable).
 *
 * Note that we only propagate the name, not the LocalVariable, since capture-declarations and Swift's `guard let self` statements
 * may re-introduce a new binding for `self`, which becomes the one referenced by subsequent unqualified member accesses.
 */
private string getEnclosingReceiverParameterName(Callable callable) {
  result = any(NameBindingPlugin p).getImplicitReceiverParameterName(callable)
  or
  not exists(any(NameBindingPlugin p).getImplicitReceiverParameterName(callable)) and
  result = getEnclosingReceiverParameterName(callable.getEnclosingCallable())
}

/** Holds if `access` contains a reference to the implicit receiver parameter `name`. */
private predicate implicitReceiverAccess(AstNode access, string name) {
  name = getEnclosingReceiverParameterName(access.(UnqualifiedMemberAccess).getEnclosingCallable())
}

private module ResolveImplicitReceiverAccess =
  LocalNameBindingOutput::ResolveAccesses<implicitReceiverAccess/2>;

cached
private module CachedStage {
  /** Reference to the cached stage of this module. */
  cached
  predicate ref() { any() }

  /** Reverse references to the predicates that reference `ref()`. */
  cached
  predicate revRef() {
    any()
    or
    (exists(NameBindingNode n) implies any())
    or
    (exists(any(NamespaceNode n).getMember(_)) implies any())
    or
    (unqualifiedMemberAccess(_, _, _, _) implies any())
    or
    (exists(any(UnqualifiedMemberAccess u).getImplicitQualifierVariable()) implies any())
    or
    (exists(getStaticBindingTargetFromIdentifier(_)) implies any())
    or
    (exists(getExtendedDeclaration(_)) implies any())
  }
}
