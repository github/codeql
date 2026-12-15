use std::collections::{BTreeMap, BTreeSet};

use crate::{
    Ast, ContextNodeId, FieldId, Id, IntoFieldIds, KindId, LocationSource, NodeContent, OutputAst,
    OutputId, Range, TranslatorHandle, YeastDisplay, YeastSourceRange, captures::single_id,
    translation_failure,
};

/// Text and optional source location of a leaf in a generated output node.
#[derive(Debug, Default)]
pub struct Leaf {
    pub text: String,
    pub range: Option<Range>,
}

impl From<&str> for Leaf {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

impl From<String> for Leaf {
    fn from(text: String) -> Self {
        Self { text, range: None }
    }
}

/// Insert a generated node into the output arena after evaluating its fields.
pub trait BuildNode: Sized {
    fn build<C>(self, ctx: &mut BuildCtx<'_, C>) -> OutputId;

    fn build_at<C>(self, range: Option<Range>, ctx: &mut BuildCtx<'_, C>) -> OutputId {
        let id = self.build(ctx);
        ctx.set_node_source_range(id, range)
    }

    fn build_locationless<C>(self, ctx: &mut BuildCtx<'_, C>) -> OutputId {
        let id = self.build(ctx);
        ctx.set_node_locationless(id)
    }
}

/// Context for building new AST nodes during a transformation.
///
/// Used by the `tree!` and `trees!` macros. Holds a mutable reference to the
/// output AST and a mutable user-defined context. Rule transforms additionally
/// carry a shared immutable input AST.
///
/// The user context `C` is shared across rules via the framework's driver:
/// outer rules can write to it before recursive translation, and inner rules
/// can read (or further mutate) it during their transforms. The framework
/// snapshots and restores the user context around each rule application, so
/// mutations made by a rule are visible to its descendants (via recursive
/// translation) but not to its parent's siblings.
///
/// `BuildCtx` implements [`Deref`] and [`DerefMut`] targeting `C`, so user
/// context fields are accessible as `ctx.my_field` directly (provided they
/// don't collide with `BuildCtx`'s own fields like `output`, `captures`, etc.).
///
/// The default `C = ()` means rules that don't need any user context don't
/// pay any cost.
///
/// When constructed by the framework (via the rule! macro), `BuildCtx` also
/// carries a [`TranslatorHandle`] that the [`translate`] method delegates
/// to. When constructed by hand (e.g. in tests), the translator is `None`
/// and [`translate`] panics.
pub struct BuildCtx<'a, C: 'a = ()> {
    ast: &'a Ast,
    pub output: &'a mut OutputAst,
    /// Source range of the node matched by the current rule.
    ///
    /// The `rule!` macro applies this range to locally-created result roots
    /// after the transform completes. Nested synthetic nodes derive their
    /// ranges from their children, falling back to an empty range at this
    /// range's start.
    pub source_range: Option<Range>,
    /// User-supplied context, accessible directly via `ctx.field` (via Deref).
    pub user_ctx: &'a mut C,
    /// Optional translator handle, populated when the context is built by
    /// the framework's rule driver. None when the context is built by hand.
    pub(crate) translator: Option<TranslatorHandle<'a, C>>,
    /// Nodes built directly through this context without an explicit source
    /// range in either their content or constructor argument. Recursive
    /// translations use their own context and therefore do not contribute to
    /// this set. Membership checks identify result roots to widen, while
    /// removals exclude nodes that are later assigned an explicit range.
    created_nodes_without_source_range: BTreeSet<OutputId>,
}

impl<'a, C> BuildCtx<'a, C> {
    pub fn new(ast: &'a Ast, output: &'a mut OutputAst, user_ctx: &'a mut C) -> Self {
        Self {
            ast,
            output,
            source_range: None,
            user_ctx,
            translator: None,
            created_nodes_without_source_range: BTreeSet::new(),
        }
    }

    /// Construct a context carrying a matched input source range.
    pub fn with_source_range(
        ast: &'a Ast,
        output: &'a mut OutputAst,
        source_range: Option<Range>,
        user_ctx: &'a mut C,
    ) -> Self {
        Self {
            source_range,
            ..Self::new(ast, output, user_ctx)
        }
    }

    /// Construct a `BuildCtx` carrying a translator handle. Used by the
    /// `rule!` macro to enable [`translate`] inside rule transforms.
    pub fn with_translator(
        ast: &'a Ast,
        output: &'a mut OutputAst,
        source_range: Option<Range>,
        user_ctx: &'a mut C,
        translator: TranslatorHandle<'a, C>,
    ) -> Self {
        Self {
            translator: Some(translator),
            ..Self::with_source_range(ast, output, source_range, user_ctx)
        }
    }

    /// Create a node and record it as constructed by this rule invocation.
    pub fn create_node_with_range(
        &mut self,
        kind: KindId,
        content: NodeContent,
        fields: BTreeMap<FieldId, Vec<OutputId>>,
        is_named: bool,
        source_range: Option<Range>,
    ) -> OutputId {
        let has_explicit_source_range =
            source_range.is_some() || matches!(&content, NodeContent::Range(_));
        let id = self
            .output
            .create_node_with_range(kind, content, fields, is_named, source_range);
        if self
            .output
            .get_node(id)
            .is_some_and(|node| node.source_range().is_none())
            && let Some(source_range) = self.source_range
        {
            self.output
                .extend_source_range(id, source_range.empty_at_start());
        }
        if !has_explicit_source_range {
            self.created_nodes_without_source_range.insert(id);
        }
        id
    }

    /// Create a named token and record it as constructed by this rule invocation.
    pub fn create_named_token_with_range(
        &mut self,
        kind: &'static str,
        content: String,
        source_range: Option<Range>,
    ) -> OutputId {
        let has_explicit_source_range = source_range.is_some();
        let source_range =
            source_range.or_else(|| self.source_range.map(|range| range.empty_at_start()));
        let id = self
            .output
            .create_named_token_with_range(kind, content, source_range);
        if !has_explicit_source_range {
            self.created_nodes_without_source_range.insert(id);
        }
        id
    }

    /// Finish the current rule invocation by applying the matched source range
    /// to locally-created result roots.
    #[doc(hidden)]
    pub fn finish_rule(self, results: Vec<OutputId>) -> Vec<OutputId> {
        if let Some(source_range) = self.source_range {
            for &id in &results {
                if self.created_nodes_without_source_range.contains(&id) {
                    self.output.extend_source_range(id, source_range);
                }
            }
        }
        results
    }

    /// Assign an explicit source range to a newly-built result root.
    #[doc(hidden)]
    pub fn set_node_source_range(
        &mut self,
        node: OutputId,
        source_range: Option<Range>,
    ) -> OutputId {
        if let Some(source_range) = source_range {
            self.output.set_source_range(node, source_range);
            self.created_nodes_without_source_range.remove(&node);
        }
        node
    }

    /// Explicitly make a newly-built node locationless.
    #[doc(hidden)]
    pub fn set_node_locationless(&mut self, node: OutputId) -> OutputId {
        self.output.clear_source_range(node);
        self.created_nodes_without_source_range.remove(&node);
        node
    }

    /// Return the immutable input AST. Available inside rule transforms.
    pub fn ast(&self) -> &'a Ast {
        self.ast
    }

    pub fn source_text<I: ContextNodeId>(&self, id: I) -> String {
        id.source_text(self)
    }

    /// Copy the text and location of an interpolation into a leaf payload.
    pub fn leaf(&self, value: impl YeastDisplay + YeastSourceRange) -> Leaf {
        Leaf {
            text: value.yeast_to_string(self),
            range: value.yeast_source_range(self),
        }
    }

    /// Construct a typed output token, copying the spelling and range of `value`.
    pub fn token<N: BuildNode>(
        &mut self,
        kind: impl FnOnce(Leaf) -> N,
        value: impl YeastDisplay + YeastSourceRange,
    ) -> OutputId {
        kind(self.leaf(value)).build(self)
    }

    /// Return the source range of a parsed or synthetic node.
    pub fn source_range<I: ContextNodeId>(&self, id: I) -> Option<Range> {
        id.source_range(self)
    }

    #[doc(hidden)]
    pub fn location_source_range<S: LocationSource>(&self, source: S) -> Option<Range> {
        source.location_range(self)
    }

    /// Return an empty range between two non-overlapping nodes.
    pub fn empty_source_range_between(&self, left: OutputId, right: OutputId) -> Option<Range> {
        let left = self.source_range(left)?;
        let right = self.source_range(right)?;
        (left.end_byte <= right.start_byte).then(|| left.empty_at_end())
    }

    /// Create a named AST node with the given kind and fields.
    pub fn node(&mut self, kind: &str, fields: Vec<(&str, Vec<OutputId>)>) -> OutputId {
        let kind_id = self
            .output
            .id_for_node_kind(kind)
            .unwrap_or_else(|| panic!("build: node kind '{kind}' not found"));
        let mut field_map: BTreeMap<FieldId, Vec<OutputId>> = BTreeMap::new();
        for (name, ids) in fields {
            let field_id = self
                .output
                .field_id_for_name(name)
                .unwrap_or_else(|| panic!("build: field '{name}' not found"));
            field_map.entry(field_id).or_default().extend(ids);
        }
        self.create_node_with_range(
            kind_id,
            NodeContent::DynamicString(String::new()),
            field_map,
            true,
            None,
        )
    }

    /// Create a leaf whose value is inherited from the current rule's match.
    #[doc(hidden)]
    pub fn inherited_literal(&mut self, kind: &'static str) -> OutputId {
        let leaf = self.inherited_leaf();
        self.create_named_token_with_range(kind, leaf.text, leaf.range)
    }

    /// Inherit the matched node's spelling, but use the default result location.
    pub fn inherited_leaf(&self) -> Leaf {
        let source = self
            .translator
            .as_ref()
            .expect("inherited leaf content requires a rule match")
            .matched_root();
        let node = self
            .ast
            .get_node(source)
            .expect("rule source node must exist");
        let stored = node.opt_string_content();
        let has_children = node.fields.values().any(|children| !children.is_empty());
        let content = match stored {
            Some(value) if !value.is_empty() || !has_children => value,
            _ => self.ast.source_text(source),
        };
        content.into()
    }

    /// Create a leaf node with a fixed string content.
    pub fn literal(&mut self, kind: &'static str, value: &str) -> OutputId {
        self.create_named_token_with_range(kind, value.to_string(), None)
    }

    /// Create a leaf node with fixed content and an optional source range.
    pub fn literal_with_source_range(
        &mut self,
        kind: &'static str,
        value: &str,
        source_range: Option<Range>,
    ) -> OutputId {
        self.create_named_token_with_range(kind, value.to_string(), source_range)
    }

    /// Create a literal with an empty range at another node's start.
    pub fn literal_at_start_of<I: ContextNodeId>(
        &mut self,
        kind: &'static str,
        value: &str,
        source: I,
    ) -> OutputId {
        let source_range = self.source_range(source).map(Range::empty_at_start);
        self.literal_with_source_range(kind, value, source_range)
    }
}

impl<C: Clone> BuildCtx<'_, C> {
    #[doc(hidden)]
    pub fn extend_field_ids<V: IntoFieldIds<C>>(&mut self, value: V, out: &mut Vec<OutputId>) {
        value.extend_into(self, out);
    }

    #[doc(hidden)]
    pub fn translate_into(&mut self, id: Id, out: &mut Vec<OutputId>) {
        let translator = self
            .translator
            .expect("input ID requires an active translator");
        out.extend(translator.translate(self.ast, self.output, self.user_ctx, id));
    }

    /// Translate a single value or a sequence, preserving result order.
    pub fn translate(&mut self, value: impl crate::Translatable<C>) -> Vec<OutputId> {
        let mut out = Vec::new();
        value.extend_into(self, &mut out);
        out
    }

    /// Recursively translate `id`, requiring exactly one resulting node.
    pub fn translate_one(&mut self, value: impl crate::Translatable<C>) -> OutputId {
        let translated = self.translate(value);
        single_id(&translated).unwrap_or_else(|| {
            translation_failure(format!(
                "expected translation to produce one node, got {}",
                translated.len()
            ))
        })
    }

    /// Translate the contents of an optional output field, rejecting multiple results.
    pub fn translate_optional(&mut self, value: impl crate::Translatable<C>) -> Option<OutputId> {
        match self.translate(value).as_slice() {
            [] => None,
            [only] => Some(*only),
            many => translation_failure(format!(
                "expected translation to produce at most one node, got {}",
                many.len()
            )),
        }
    }

    /// Run `f` with a temporary child [`BuildCtx`] whose `user_ctx` is
    /// a fresh clone of the current one, sharing everything else
    /// (`ast`, `captures`, source ranges, `translator`) by re-borrow.
    /// Nodes constructed through the child remain part of the current rule
    /// invocation. Any mutations `f` makes to the child's `user_ctx`
    /// are discarded when it returns — no restore needed, because the
    /// mutations only ever happened on a local clone.
    ///
    /// Use for the rare rule that needs to translate a subtree under a
    /// modified context *and then continue using its own (unmodified)
    /// context afterwards*. For rules where the modified translation
    /// is the last use of `ctx`, mutate `ctx` in place — the framework
    /// invokes each rule with a private clone of the user context, so
    /// mutations are discarded on rule exit anyway.
    ///
    /// Example: an outer rule that translates one child subtree with a
    /// reset context, then continues with the outer context intact:
    ///
    /// ```ignore
    /// let val = ctx.scoped(|ctx| {
    ///     ctx.reset();
    ///     ctx.translate(val)
    /// });
    /// // `ctx` here is untouched by the reset inside the closure.
    /// let other = ctx.translate(other_id);
    /// ```
    pub fn scoped<F, R>(&mut self, f: F) -> R
    where
        F: for<'b> FnOnce(&mut BuildCtx<'b, C>) -> R,
    {
        let mut child_user_ctx = self.user_ctx.clone();
        let mut child = BuildCtx {
            ast: self.ast,
            output: &mut *self.output,
            source_range: self.source_range,
            user_ctx: &mut child_user_ctx,
            translator: self.translator,
            created_nodes_without_source_range: BTreeSet::new(),
        };
        let result = f(&mut child);
        let created_nodes_without_source_range =
            std::mem::take(&mut child.created_nodes_without_source_range);
        drop(child);
        self.created_nodes_without_source_range
            .extend(created_nodes_without_source_range);
        result
        // child_user_ctx dropped; the outer `self` is unaffected.
    }
}

impl<C> std::ops::Deref for BuildCtx<'_, C> {
    type Target = C;
    fn deref(&self) -> &C {
        &*self.user_ctx
    }
}

impl<C> std::ops::DerefMut for BuildCtx<'_, C> {
    fn deref_mut(&mut self) -> &mut C {
        &mut *self.user_ctx
    }
}
