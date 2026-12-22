use crate::{Ast, Id, OutputId, Range, Shape};
use std::ops::{Deref, DerefMut};
use std::panic;

pub trait Translation: Clone + Default {
    type Input: Shape<Id = Id>;
    type Output: Shape<Id = OutputId>;

    fn translate(ctx: &mut BuildCtx<'_, Self>, id: Id) -> Vec<OutputId>;

    fn range(ast: &Ast<Self::Input>, id: Id) -> Option<Range> {
        ast[id].source_range()
    }
}

pub fn run<C: Translation>(ast: Ast<C::Input>) -> Result<Ast<C::Output>, String> {
    let mut output = Ast::default();
    let root = ast.get_root();
    let mut ctx = BuildCtx::<C> {
        ast: &ast,
        output: &mut output,
        source_range: None,
        matched: root,
        local: Vec::new(),
        context: C::default(),
    };
    let root = panic::catch_unwind(panic::AssertUnwindSafe(|| ctx.translate_one(root))).map_err(
        |payload| {
            payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "translation failed".to_owned())
        },
    )?;
    output.root = Some(root);
    output.source = ast.source;
    Ok(output)
}

#[derive(Default)]
pub struct Leaf {
    pub text: String,
    pub range: Option<Range>,
}

impl From<String> for Leaf {
    fn from(text: String) -> Self {
        Self { text, range: None }
    }
}

impl From<&str> for Leaf {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

pub trait BuildNode: Sized {
    type Output: Shape<Id = OutputId>;
    fn into_node(self) -> (Self::Output, Option<Range>);

    fn build<C: Translation<Output = Self::Output>>(self, ctx: &mut BuildCtx<'_, C>) -> OutputId {
        self.build_at(None, ctx)
    }

    fn build_at<C: Translation<Output = Self::Output>>(
        self,
        range: Option<Range>,
        ctx: &mut BuildCtx<'_, C>,
    ) -> OutputId {
        let (data, leaf_range) = self.into_node();
        let explicit = range.or(leaf_range);
        let range = explicit.or_else(|| {
            let mut range = None;
            data.fields(|_, ids| {
                for &id in ids {
                    if let Some(child) = ctx.output[id].range {
                        range = Some(range.map_or(child, |r| child.union(r)));
                    }
                }
            });
            range.or_else(|| ctx.source_range.map(Range::empty_at_start))
        });
        let id = ctx.output.push(data, range, None);
        if explicit.is_none() {
            ctx.local.push(id);
        }
        id
    }
}

pub trait ContextNodeId: Copy {
    fn range<C: Translation>(self, ctx: &BuildCtx<'_, C>) -> Option<Range>;
}

impl ContextNodeId for Id {
    fn range<C: Translation>(self, ctx: &BuildCtx<'_, C>) -> Option<Range> {
        ctx.ast[self].range
    }
}

impl ContextNodeId for OutputId {
    fn range<C: Translation>(self, ctx: &BuildCtx<'_, C>) -> Option<Range> {
        ctx.output[self].range
    }
}

pub trait LeafValue {
    fn leaf<C: Translation>(self, ctx: &BuildCtx<'_, C>) -> Leaf;
}

impl<T: Into<Leaf>> LeafValue for T {
    fn leaf<C: Translation>(self, _: &BuildCtx<'_, C>) -> Leaf {
        self.into()
    }
}

impl LeafValue for Id {
    fn leaf<C: Translation>(self, ctx: &BuildCtx<'_, C>) -> Leaf {
        Leaf {
            text: ctx.source_text(self),
            range: ctx.source_range(self),
        }
    }
}

pub struct BuildCtx<'a, C: Translation> {
    ast: &'a Ast<C::Input>,
    output: &'a mut Ast<C::Output>,
    pub source_range: Option<Range>,
    matched: Id,
    local: Vec<OutputId>,
    context: C,
}

impl<C: Translation> Deref for BuildCtx<'_, C> {
    type Target = C;
    fn deref(&self) -> &C {
        &self.context
    }
}

impl<C: Translation> DerefMut for BuildCtx<'_, C> {
    fn deref_mut(&mut self) -> &mut C {
        &mut self.context
    }
}

impl<'a, C: Translation> BuildCtx<'a, C> {
    pub fn ast(&self) -> &'a Ast<C::Input> {
        self.ast
    }
    pub fn output(&self, id: OutputId) -> &C::Output {
        &self.output[id].data
    }
    pub fn source_text(&self, id: Id) -> String {
        self.ast.source_text(id)
    }
    pub fn source_range(&self, id: impl ContextNodeId) -> Option<Range> {
        id.range(self)
    }

    pub fn empty_source_range_between(&self, left: OutputId, right: OutputId) -> Option<Range> {
        let left = self.source_range(left)?;
        let right = self.source_range(right)?;
        (left.end_byte <= right.start_byte).then(|| left.empty_at_end())
    }

    pub fn set_node_source_range(&mut self, id: OutputId, range: Option<Range>) -> OutputId {
        if range.is_some() {
            self.output.nodes[id.0].range = range;
            self.local.retain(|&node| node != id);
        }
        id
    }

    pub fn leaf(&self, value: impl LeafValue) -> Leaf {
        value.leaf(self)
    }
    pub fn inherited_leaf(&self) -> Leaf {
        self.source_text(self.matched).into()
    }

    pub fn token<N: BuildNode<Output = C::Output>>(
        &mut self,
        kind: impl FnOnce(Leaf) -> N,
        value: impl LeafValue,
    ) -> OutputId {
        kind(self.leaf(value)).build(self)
    }

    pub fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = self.context.clone();
        let result = f(self);
        self.context = saved;
        result
    }

    pub fn translate(&mut self, value: impl Translatable) -> Vec<OutputId> {
        let mut result = Vec::new();
        value.extend(self, &mut result);
        result
    }

    pub fn translate_one(&mut self, value: impl Translatable) -> OutputId {
        let ids = self.translate(value);
        let [only] = ids[..] else {
            fail(ids.len(), "one")
        };
        only
    }

    pub fn translate_optional(&mut self, value: impl Translatable) -> Option<OutputId> {
        match self.translate(value)[..] {
            [] => None,
            [only] => Some(only),
            ref many => fail(many.len(), "at most one"),
        }
    }
}

fn fail(count: usize, expected: &str) -> ! {
    panic::resume_unwind(Box::new(format!(
        "expected {expected} translated node, got {count}"
    )))
}

/// Flatten the results of translating a node, optional node or collection.
pub trait Translatable {
    fn extend<C: Translation>(self, ctx: &mut BuildCtx<'_, C>, result: &mut Vec<OutputId>);
}

impl Translatable for Id {
    fn extend<C: Translation>(self, ctx: &mut BuildCtx<'_, C>, result: &mut Vec<OutputId>) {
        let mut child = BuildCtx::<C> {
            ast: ctx.ast,
            output: ctx.output,
            source_range: C::range(ctx.ast, self),
            matched: self,
            context: ctx.context.clone(),
            local: Vec::new(),
        };
        let roots = C::translate(&mut child, self);
        // Only widen locally constructed roots, never a forwarded child or
        // a node with an explicit location.
        if let Some(range) = child.source_range {
            for &id in &roots {
                if child.local.contains(&id) {
                    let loc = &mut child.output.nodes[id.0].range;
                    *loc = Some(loc.map_or(range, |r| r.union(range)));
                }
            }
        }
        result.extend(roots);
    }
}

impl<I: IntoIterator<Item: std::borrow::Borrow<Id>>> Translatable for I {
    fn extend<C: Translation>(self, ctx: &mut BuildCtx<'_, C>, result: &mut Vec<OutputId>) {
        use std::borrow::Borrow;
        for id in self {
            (*id.borrow()).extend(ctx, result);
        }
    }
}
