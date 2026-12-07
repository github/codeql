//! Capture spike: re-implements `resolver_for_lowering_raw` (rustc 1.99.0 passes.rs) so that the
//! `ExtCtxt` gets a proxy `ResolverExpand` wrapping every resolved `SyntaxExtension` with a
//! logger. Records, per invocation: expansion id, kind, input, immediate output (tokens+spans when
//! the expander exposes them, otherwise rustc's transcription text via a scoped trace hook and the
//! parsed AST fragment with node spans), then `ExpnData` ancestry after expansion.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::sync::Arc;

use rustc_ast as ast;
use rustc_ast::tokenstream::{TokenStream, TokenTree};
use rustc_ast_pretty::pprust;
use rustc_data_structures::steal::Steal;
use rustc_data_structures::sync::{DynSend, DynSync, WorkerLocal};
use rustc_expand::base::*;
use rustc_expand::expand::{AstFragment, Invocation};
use rustc_hir::def_id::{CrateNum, DefId, LocalDefId};
use rustc_middle::ty::{self, TyCtxt};
use rustc_resolve::Resolver;
use rustc_span::hygiene::{AstPass, ExpnId, LocalExpnId};
use rustc_span::{ErrorGuaranteed, Ident, Span, Symbol};


/// One recorded invocation. `toks` holds the expander's output token stream (JSON) when the
/// expander exposes it (proc macros); `env` the value of the variable read by `env!`/`option_env!`.
pub struct Rec {
    expn: LocalExpnId,
    mk: &'static str,
    toks: Option<String>,
    env: Option<(String, Option<String>)>,
    /// [`input_hash`] of a function-like invocation's input.
    ih: Option<u64>,
}

/// FNV-1a hash of a token stream's text without whitespace, comments and invisible delimiters,
/// for the extractor to tell apart sibling calls with the same position and name.
fn input_hash(ts: &TokenStream) -> u64 {
    use ast::token::TokenKind as T;
    fn go(h: &mut u64, ts: &TokenStream) {
        let feed = |h: &mut u64, s: &str| {
            for b in s.bytes().filter(|b| !b.is_ascii_whitespace()) {
                *h = (*h ^ b as u64).wrapping_mul(0x100000001b3);
            }
        };
        for tt in ts.iter() {
            match tt {
                TokenTree::Token(t, _) => {
                    if !matches!(t.kind, T::DocComment(..)) {
                        feed(h, &pprust::token_to_string(t));
                    }
                }
                TokenTree::Delimited(_, _, delim, inner) => {
                    let (o, c) = match delim {
                        ast::token::Delimiter::Parenthesis => ("(", ")"),
                        ast::token::Delimiter::Brace => ("{", "}"),
                        ast::token::Delimiter::Bracket => ("[", "]"),
                        ast::token::Delimiter::Invisible(_) => ("", ""),
                    };
                    feed(h, o);
                    go(h, inner);
                    feed(h, c);
                }
            }
        }
    }
    let mut h = 0xcbf29ce484222325;
    go(&mut h, ts);
    h
}

thread_local! {
    static LOG: RefCell<Vec<Rec>> = const { RefCell::new(Vec::new()) };
    static SM: RefCell<Option<&'static rustc_span::source_map::SourceMap>> = const { RefCell::new(None) };
    static FILES: RefCell<(Vec<String>, std::collections::HashMap<String, usize>)> = RefCell::new(Default::default());
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => { let _ = write!(o, "\\u{:04x}", c as u32); }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn file_name(sf: &rustc_span::SourceFile) -> String {
    match &sf.name {
        rustc_span::FileName::Real(r) => match r.local_path() {
            Some(p) if p.is_absolute() => p.to_string_lossy().into_owned(),
            Some(p) => std::env::current_dir().unwrap_or_default().join(p).to_string_lossy().into_owned(),
            None => format!("{:?}", r.path(rustc_span::RemapPathScopeComponents::MACRO)).trim_matches('"').to_owned(),
        },
        other => format!("<{other:?}>"),
    }
}

fn file_idx(sf: &rustc_span::SourceFile) -> usize {
    let name = file_name(sf);
    FILES.with(|f| {
        let mut f = f.borrow_mut();
        if let Some(&i) = f.1.get(&name) {
            return i;
        }
        let i = f.0.len();
        f.0.push(name.clone());
        f.1.insert(name, i);
        i
    })
}

/// `[file, lo, hi, root]` with byte offsets into the original (un-normalized) file text.
fn sp(s: Span) -> String {
    SM.with(|sm| {
        let Some(sm) = *sm.borrow() else { return "null".into() };
        let d = s.data();
        if s.is_dummy() {
            return "null".into();
        }
        let sf = sm.lookup_byte_offset(d.lo).sf;
        let lo = sf.original_relative_byte_pos(d.lo).0;
        let hi = if d.hi >= d.lo && d.hi <= sf.end_position() { sf.original_relative_byte_pos(d.hi).0 } else { lo };
        let r = d.ctxt.is_root() as u8;
        format!("[{},{lo},{hi},{r}]", file_idx(&sf))
    })
}

/// Token stream as JSON: `["I",text,span]` ident, `["L",text,span]` literal, `["P",ch,joint,span]`
/// punct (multi-char operators split into joint chars), `["O",delim,span]`/`["C",delim,span]`.
fn toks(ts: &TokenStream) -> String {
    use ast::token::TokenKind as T;
    let mut out = String::from("[");
    fn go(out: &mut String, ts: &TokenStream) {
        for tt in ts.iter() {
            match tt {
                TokenTree::Token(t, spacing) => {
                    // like proc macros see them, metavariable-substituted identifiers keep their
                    // original span rather than the metavariable's
                    let s = match &t.kind {
                        T::NtIdent(ident, _) | T::NtLifetime(ident, _) => sp(ident.span),
                        _ => sp(t.span),
                    };
                    match &t.kind {
                        T::Ident(..) | T::NtIdent(..) => {
                            let _ = write!(out, "[\"I\",{},{s}],", esc(&pprust::token_to_string(t)));
                        }
                        T::Lifetime(..) | T::NtLifetime(..) => {
                            let text = pprust::token_to_string(t);
                            let _ = write!(out, "[\"P\",\"'\",1,{s}],[\"I\",{},{s}],", esc(text.trim_start_matches('\'')));
                        }
                        T::Literal(..) => {
                            let _ = write!(out, "[\"L\",{},{s}],", esc(&pprust::token_to_string(t)));
                        }
                        T::DocComment(..) => {
                            let _ = write!(out, "[\"D\",{},{s}],", esc(&pprust::token_to_string(t)));
                        }
                        _ => {
                            let text = pprust::token_to_string(t);
                            let n = text.chars().count();
                            // like rustc's proc-macro server, give each char of a glued
                            // operator its own byte when the span covers exactly the text
                            let split = n > 1 && (t.span.hi() - t.span.lo()).0 as usize == text.len();
                            for (i, c) in text.chars().enumerate() {
                                let joint = i + 1 < n || !matches!(spacing, ast::tokenstream::Spacing::Alone);
                                let cs = if split {
                                    let lo = t.span.lo() + rustc_span::BytePos(i as u32);
                                    sp(t.span.with_lo(lo).with_hi(lo + rustc_span::BytePos(1)))
                                } else {
                                    s.clone()
                                };
                                let _ = write!(out, "[\"P\",{},{},{cs}],", esc(&c.to_string()), joint as u8);
                            }
                        }
                    }
                }
                TokenTree::Delimited(dsp, _, delim, inner) => {
                    let (o, c) = match delim {
                        ast::token::Delimiter::Parenthesis => ("(", ")"),
                        ast::token::Delimiter::Brace => ("{", "}"),
                        ast::token::Delimiter::Bracket => ("[", "]"),
                        ast::token::Delimiter::Invisible(_) => ("", ""),
                    };
                    let _ = write!(out, "[\"O\",\"{o}\",{}],", sp(dsp.open));
                    go(out, inner);
                    let _ = write!(out, "[\"C\",\"{c}\",{}],", sp(dsp.close));
                }
            }
        }
    }
    go(&mut out, ts);
    if out.ends_with(',') {
        out.pop();
    }
    out.push(']');
    out
}

fn push(expn: LocalExpnId, mk: &'static str, toks: Option<String>) {
    LOG.with(|l| l.borrow_mut().push(Rec { expn, mk, toks, env: None, ih: None }));
}

// ---- expander wrappers ----

struct WBang(Arc<dyn BangProcMacro + DynSync + DynSend>);
impl BangProcMacro for WBang {
    fn expand<'cx>(
        &self,
        ecx: &'cx mut ExtCtxt<'_>,
        span: Span,
        ts: TokenStream,
    ) -> Result<TokenStream, ErrorGuaranteed> {
        let ih = input_hash(&ts);
        let r = self.0.expand(ecx, span, ts);
        let toks = r.as_ref().ok().map(toks);
        if std::env::var_os("EXPN_DEBUG").is_some() {
            eprintln!("WBang {} {:?} ok={} toks={:?}", ecx.ecfg.crate_name, ecx.current_expansion.id, r.is_ok(), toks.as_ref().map(|t| t.len()));
        }
        LOG.with(|l| l.borrow_mut().push(Rec { expn: ecx.current_expansion.id, mk: "bang-proc-macro", toks, env: None, ih: Some(ih) }));
        r
    }
}

struct WAttr(Arc<dyn AttrProcMacro + DynSync + DynSend>);
impl AttrProcMacro for WAttr {
    fn expand<'cx>(
        &self,
        ecx: &'cx mut ExtCtxt<'_>,
        span: Span,
        a: TokenStream,
        b: TokenStream,
    ) -> Result<TokenStream, ErrorGuaranteed> {
        self.expand_with_safety(ecx, ast::Safety::Default, span, a, b)
    }
    fn expand_with_safety<'cx>(
        &self,
        ecx: &'cx mut ExtCtxt<'_>,
        safety: ast::Safety,
        span: Span,
        a: TokenStream,
        b: TokenStream,
    ) -> Result<TokenStream, ErrorGuaranteed> {
        let r = self.0.expand_with_safety(ecx, safety, span, a, b);
        push(ecx.current_expansion.id, "attr-proc-macro", r.as_ref().ok().map(toks));
        r
    }
}

struct WMulti(Arc<dyn MultiItemModifier + DynSync + DynSend>, &'static str);
impl MultiItemModifier for WMulti {
    fn expand(
        &self,
        ecx: &mut ExtCtxt<'_>,
        span: Span,
        meta: &ast::MetaItem,
        item: Annotatable,
        is_const: bool,
    ) -> ExpandResult<Vec<Annotatable>, Annotatable> {
        let r = self.0.expand(ecx, span, meta, item, is_const);
        if let ExpandResult::Ready(_) = &r {
            push(ecx.current_expansion.id, self.1, None);
        }
        r
    }
}

/// Derive proc macros: `rustc_metadata` builds `SyntaxExtensionKind::Derive` from
/// `rustc_expand::proc_macro::DeriveProcMacro { client }` (the only other producer is the
/// zero-sized error-recovery dummy). Its `expand` parses the output immediately, so re-run the
/// same client exactly once through the public `BangProcMacro` (identical `run1` bridge call) to
/// observe the tokens, then parse them as `DeriveProcMacro::expand` does.
struct WDerive(Arc<dyn MultiItemModifier + DynSync + DynSend>);
impl MultiItemModifier for WDerive {
    fn expand(
        &self,
        ecx: &mut ExtCtxt<'_>,
        span: Span,
        meta: &ast::MetaItem,
        item: Annotatable,
        is_const: bool,
    ) -> ExpandResult<Vec<Annotatable>, Annotatable> {
        use rustc_expand::proc_macro::{BangProcMacro as Bpm, DeriveProcMacro};
        if std::mem::size_of_val(&*self.0) != std::mem::size_of::<DeriveProcMacro>() {
            return self.0.expand(ecx, span, meta, item, is_const);
        }
        // SAFETY: see above; size check excludes the dummy expander.
        let client = unsafe { (*(Arc::as_ptr(&self.0) as *const DeriveProcMacro)).client };
        let is_stmt = matches!(item, Annotatable::Stmt(..));
        let input = item.to_tokens();
        let Ok(output) = rustc_expand::base::BangProcMacro::expand(&Bpm { client }, ecx, span, input) else {
            return ExpandResult::Ready(vec![]);
        };
        push(ecx.current_expansion.id, "derive-proc-macro", Some(toks(&output)));
        let mut parser = rustc_parse::parser::Parser::new(&ecx.sess.psess, output, Some("proc-macro derive"));
        let mut items = vec![];
        loop {
            match parser.parse_item(
                rustc_parse::parser::ForceCollect::No,
                if is_stmt { rustc_parse::parser::AllowConstBlockItems::No } else { rustc_parse::parser::AllowConstBlockItems::Yes },
            ) {
                Ok(None) => break,
                Ok(Some(item)) => {
                    if is_stmt {
                        items.push(Annotatable::Stmt(Box::new(ecx.stmt_item(span, item))));
                    } else {
                        items.push(Annotatable::Item(item));
                    }
                }
                Err(err) => {
                    err.emit();
                    break;
                }
            }
        }
        ExpandResult::Ready(items)
    }
}

struct WTT(Arc<dyn TTMacroExpander + DynSync + DynSend>, &'static str, Option<Symbol>);
impl TTMacroExpander for WTT {
    fn expand<'cx, 'a: 'cx>(
        &'a self,
        ecx: &'cx mut ExtCtxt<'_>,
        span: Span,
        input: TokenStream,
    ) -> MacroExpanderResult<'cx> {
        let expn = ecx.current_expansion.id;
        let mut env = None;
        if self.2 == Some(rustc_span::sym::env) || self.2 == Some(rustc_span::sym::option_env) {
            // record what `env!`/`option_env!` read so the extractor can reproduce it
            if let Some(TokenTree::Token(t, _)) = input.iter().next()
                && let ast::token::TokenKind::Literal(lit) = t.kind
                && let Ok(ast::LitKind::Str(s, _)) = ast::LitKind::from_token_lit(lit)
            {
                let k = s.as_str().to_owned();
                let v = std::env::var(&k).ok();
                env = Some((k, v));
            }
        }
        LOG.with(|l| l.borrow_mut().push(Rec { expn, mk: self.1, toks: None, env, ih: Some(input_hash(&input)) }));
        self.0.expand(ecx, span, input)
    }
}

fn wrap(ext: &SyntaxExtension) -> SyntaxExtensionKind {
    use SyntaxExtensionKind as K;
    let name = ext.builtin_name;
    match &ext.kind {
        K::Bang(e) => K::Bang(Arc::new(WBang(e.clone()))),
        K::LegacyBang(e) => K::LegacyBang(Arc::new(WTT(e.clone(), "builtin-bang", name))),
        K::MacroRules(e) if e.kinds().contains(rustc_hir::def::MacroKinds::BANG) => {
            K::LegacyBang(Arc::new(WTT(e.clone(), "macro_rules", name)))
        }
        K::Attr(e) => K::Attr(Arc::new(WAttr(e.clone()))),
        K::LegacyAttr(e) => K::LegacyAttr(Arc::new(WMulti(e.clone(), "builtin-attr"))),
        K::Derive(e) => K::Derive(Arc::new(WDerive(e.clone()))),
        K::LegacyDerive(e) => K::LegacyDerive(Arc::new(WMulti(e.clone(), "builtin-derive"))),
        K::MacroRules(e) => K::MacroRules(e.clone()),
        K::NonMacroAttr => K::NonMacroAttr,
        K::GlobDelegation(e) => K::GlobDelegation(e.clone()),
    }
}

fn rewrap(ext: &SyntaxExtension) -> Arc<SyntaxExtension> {
    Arc::new(SyntaxExtension {
        kind: wrap(ext),
        span: ext.span,
        allow_internal_unstable: ext.allow_internal_unstable.clone(),
        stability: ext.stability,
        deprecation: ext.deprecation.clone(),
        helper_attrs: ext.helper_attrs.clone(),
        edition: ext.edition,
        builtin_name: ext.builtin_name,
        allow_internal_unsafe: ext.allow_internal_unsafe,
        local_inner_macros: ext.local_inner_macros,
        collapse_debuginfo: ext.collapse_debuginfo,
        diagnostic_opaque: ext.diagnostic_opaque,
    })
}

// ---- proxy resolver ----

struct Proxy<'a, 'ra, 'tcx>(&'a mut Resolver<'ra, 'tcx>);

impl ResolverExpand for Proxy<'_, '_, '_> {
    fn next_node_id(&mut self) -> ast::NodeId {
        self.0.next_node_id()
    }
    fn invocation_parent(&self, id: LocalExpnId) -> LocalDefId {
        self.0.invocation_parent(id)
    }
    fn resolve_dollar_crates(&self) {
        self.0.resolve_dollar_crates()
    }
    fn visit_ast_fragment_with_placeholders(&mut self, expn_id: LocalExpnId, fragment: &AstFragment) {
        self.0.visit_ast_fragment_with_placeholders(expn_id, fragment)
    }
    fn register_builtin_macro(&mut self, name: Symbol, ext: SyntaxExtensionKind) {
        self.0.register_builtin_macro(name, ext)
    }
    fn expansion_for_ast_pass(
        &mut self,
        call_site: Span,
        pass: AstPass,
        features: &[Symbol],
        parent_module_id: Option<ast::NodeId>,
    ) -> LocalExpnId {
        self.0.expansion_for_ast_pass(call_site, pass, features, parent_module_id)
    }
    fn resolve_imports(&mut self) {
        self.0.resolve_imports()
    }
    fn resolve_macro_invocation(
        &mut self,
        invoc: &Invocation,
        eager_expansion_root: LocalExpnId,
        force: bool,
    ) -> Result<Arc<SyntaxExtension>, Indeterminate> {
        self.0.resolve_macro_invocation(invoc, eager_expansion_root, force).map(|e| rewrap(&e))
    }
    fn record_macro_rule_usage(&mut self, mac_id: ast::NodeId, rule_index: usize) {
        self.0.record_macro_rule_usage(mac_id, rule_index)
    }
    fn check_unused_macros(&mut self) {
        self.0.check_unused_macros()
    }
    fn has_derive_copy(&self, expn_id: LocalExpnId) -> bool {
        self.0.has_derive_copy(expn_id)
    }
    fn has_derive_ord(&self, expn_id: LocalExpnId) -> bool {
        self.0.has_derive_ord(expn_id)
    }
    fn resolve_derives(
        &mut self,
        expn_id: LocalExpnId,
        force: bool,
        derive_paths: &dyn Fn() -> Vec<DeriveResolution>,
    ) -> Result<(), Indeterminate> {
        self.0.resolve_derives(expn_id, force, derive_paths)
    }
    fn take_derive_resolutions(&mut self, expn_id: LocalExpnId) -> Option<Vec<DeriveResolution>> {
        self.0.take_derive_resolutions(expn_id).map(|v| {
            v.into_iter()
                .map(|mut d| {
                    d.exts = d.exts.map(|e| rewrap(&e));
                    d
                })
                .collect()
        })
    }
    fn cfg_accessible(&mut self, expn_id: LocalExpnId, path: &ast::Path) -> Result<bool, Indeterminate> {
        self.0.cfg_accessible(expn_id, path)
    }
    fn macro_accessible(&mut self, expn_id: LocalExpnId, path: &ast::Path) -> Result<bool, Indeterminate> {
        self.0.macro_accessible(expn_id, path)
    }
    fn get_proc_macro_quoted_span(&self, krate: CrateNum, id: usize) -> Span {
        self.0.get_proc_macro_quoted_span(krate, id)
    }
    fn declare_proc_macro(&mut self, id: ast::NodeId) {
        self.0.declare_proc_macro(id)
    }
    fn append_stripped_cfg_item(&mut self, parent_node: ast::NodeId, ident: Ident, cfg: rustc_ast::attr::data_structures::CfgEntry, cfg_span: Span) {
        self.0.append_stripped_cfg_item(parent_node, ident, cfg, cfg_span)
    }
    fn registered_attr_tools(&self) -> &rustc_middle::ty::RegisteredTools {
        self.0.registered_attr_tools()
    }
    fn registered_lint_tools(&self) -> &rustc_middle::ty::RegisteredTools {
        self.0.registered_lint_tools()
    }
    fn register_glob_delegation(&mut self, invoc_id: LocalExpnId) {
        self.0.register_glob_delegation(invoc_id)
    }
    fn glob_delegation_suffixes(
        &self,
        trait_def_id: DefId,
        impl_def_id: LocalDefId,
        star_span: Span,
    ) -> Result<Vec<(Ident, Option<Ident>)>, Indeterminate> {
        self.0.glob_delegation_suffixes(trait_def_id, impl_def_id, star_span)
    }
    fn insert_impl_trait_name(&mut self, id: ast::NodeId, name: Symbol) {
        self.0.insert_impl_trait_name(id, name)
    }
    fn mark_scope_with_compile_error(&mut self, parent_node: ast::NodeId) {
        self.0.mark_scope_with_compile_error(parent_node)
    }
}

// ---- replacement for rustc_interface::passes::{resolver_for_lowering_raw, configure_and_expand} ----

pub fn resolver_for_lowering_raw<'tcx>(
    tcx: TyCtxt<'tcx>,
    (): (),
) -> (&'tcx Steal<ty::ResolverAstLowering<'tcx>>, &'tcx Steal<ast::Crate>, &'tcx ty::ResolverGlobalCtxt) {
    let arenas = WorkerLocal::new(|_| Resolver::arenas());
    let _ = tcx.registered_attr_tools(());
    let _ = tcx.registered_lint_tools(());
    let (krate, pre_configured_attrs) = tcx.crate_for_resolver(()).steal();
    let mut resolver =
        Resolver::new(tcx, &pre_configured_attrs, krate.spans.inner_span, krate.spans.inject_use_span, &arenas);
    let krate = configure_and_expand(krate, &pre_configured_attrs, &mut resolver);
    tcx.untracked().freeze_cstore();
    let rustc_resolve::ResolverOutputs { global_ctxt, ast_lowering } = resolver.into_outputs();
    (tcx.arena.alloc(Steal::new(ast_lowering)), tcx.arena.alloc(Steal::new(krate)), tcx.arena.alloc(global_ctxt))
}

fn configure_and_expand(
    mut krate: ast::Crate,
    pre_configured_attrs: &[ast::Attribute],
    resolver: &mut Resolver<'_, '_>,
) -> ast::Crate {
    let tcx = resolver.tcx();
    let sess = tcx.sess;
    let features = tcx.features();
    let crate_name = tcx.crate_name(rustc_hir::def_id::LOCAL_CRATE);
    // SAFETY: the source map outlives every use in this compilation session.
    SM.with(|sm| *sm.borrow_mut() = Some(unsafe { &*(sess.source_map() as *const _) }));
    rustc_builtin_macros::register_builtin_macros(resolver);
    let num_standard_library_imports = rustc_builtin_macros::standard_library_imports::inject(
        &mut krate,
        pre_configured_attrs,
        resolver,
        sess,
        features,
    );
    krate = {
        let cfg = rustc_expand::expand::ExpansionConfig {
            crate_name,
            features,
            recursion_limit: pre_configured_attrs
                .iter()
                .find(|a| a.has_name(rustc_span::sym::recursion_limit))
                .and_then(|a| a.value_str())
                .and_then(|v| v.as_str().parse().ok())
                .map_or(rustc_data_structures::Limit(128), rustc_data_structures::Limit),
            trace_mac: sess.opts.unstable_opts.trace_macros,
            should_test: sess.is_test_crate(),
            span_debug: sess.opts.unstable_opts.span_debug,
            proc_macro_backtrace: sess.opts.unstable_opts.proc_macro_backtrace,
        };
        let mut proxy = Proxy(resolver);
        let mut ecx = ExtCtxt::new(sess, cfg, &mut proxy, None);
        ecx.num_standard_library_imports = num_standard_library_imports;
        let krate = ecx.monotonic_expander().expand_crate(krate);
        dump(tcx, &krate);
        if std::env::var_os("EXPN_CAPTURE_ONLY").is_some() {
            // fresh capture-only process: nothing after expansion is needed
            std::process::exit(0);
        }
        if ecx.nb_macro_errors > 0 {
            sess.dcx().abort_if_errors();
        }
        sess.psess.buffered_lints.with_lock(|b| b.append(&mut ecx.buffered_early_lint));
        ecx.check_unused_macros();
        if ecx.reduced_recursion_limit.is_some() {
            sess.dcx().abort_if_errors();
            unreachable!();
        }
        krate
    };
    rustc_builtin_macros::test_harness::inject(&mut krate, sess, features, resolver);
    let has_proc_macro_decls = rustc_ast_passes::ast_validation::check_crate(
        sess,
        features,
        &krate,
        tcx.is_sdylib_interface_build(),
        resolver.lint_buffer(),
    );
    let is_proc_macro_crate = tcx.crate_types().contains(&rustc_session::config::CrateType::ProcMacro);
    rustc_builtin_macros::proc_macro_harness::inject(
        &mut krate,
        sess,
        features,
        resolver,
        is_proc_macro_crate,
        has_proc_macro_decls,
        sess.is_test_crate(),
        sess.dcx(),
    );
    resolver.resolve_crate(&krate);
    rustc_metadata::creader::CStore::from_tcx(tcx).report_session_incompatibilities(tcx, &krate);
    krate
}

struct Mods<'a>(&'a rustc_span::source_map::SourceMap, Vec<usize>);

impl<'ast> rustc_ast::visit::Visitor<'ast> for Mods<'_> {
    fn visit_item(&mut self, item: &'ast ast::Item) {
        if let ast::ItemKind::Mod(_, _, ast::ModKind::Loaded(_, ast::Inline::No { .. }, spans)) = &item.kind {
            let sf = self.0.lookup_source_file(spans.inner_span.lo());
            self.1.push(file_idx(&sf));
        }
        rustc_ast::visit::walk_item(self, item);
    }
}

fn dump(tcx: TyCtxt<'_>, krate: &ast::Crate) {
    let Some(dir) = std::env::var_os("EXPN_CAPTURE") else { return };
    let recs = LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
    let sess = tcx.sess;
    let local = |e: ExpnId| if e.krate == rustc_span::def_id::LOCAL_CRATE { e.local_id.as_u32() as i64 } else { -1 };
    // expansions without a wrapped expander (e.g. tool attributes such as `#[rustfmt::skip]`,
    // which rustc expands as `NonMacroAttr`) are not recorded: skip them in parent chains
    let recorded: std::collections::HashSet<u32> = recs.iter().map(|r| r.expn.as_u32()).collect();
    let parent = |mut e: ExpnId| {
        while e != ExpnId::root()
            && e.krate == rustc_span::def_id::LOCAL_CRATE
            && !recorded.contains(&e.local_id.as_u32())
        {
            e = e.expn_data().parent;
        }
        local(e)
    };
    let mut ex = String::new();
    for r in &recs {
        let id: ExpnId = r.expn.to_expn_id();
        let d = id.expn_data();
        let (kind, name) = match d.kind {
            rustc_span::hygiene::ExpnKind::Macro(k, n) => (k.descr_expected(), n.to_string()),
            _ => ("other", String::new()),
        };
        let _ = write!(
            ex,
            "{{\"id\":{},\"p\":{},\"mk\":\"{}\",\"kind\":\"{kind}\",\"name\":{},\"ed\":\"{}\",\"call\":{},\"cx\":{},\"def\":{}",
            r.expn.as_u32(),
            parent(d.parent),
            r.mk,
            esc(&name),
            d.edition,
            sp(d.call_site),
            local(d.call_site.ctxt().outer_expn()),
            sp(d.def_site),
        );
        // foreign macros whose definition was produced by other macros' expansions: the chain
        // of generating expansions, innermost first
        if d.macro_def_id.is_some_and(|did| !did.is_local()) {
            let mut g = d.def_site.ctxt().outer_expn();
            let mut chain = Vec::new();
            while g != ExpnId::root() && chain.len() < 16 {
                let gd = g.expn_data();
                let (gk, gn) = match gd.kind {
                    rustc_span::hygiene::ExpnKind::Macro(k, n) => (k.descr_expected(), n.to_string()),
                    _ => ("other", String::new()),
                };
                chain.push(format!(
                    "{{\"kind\":\"{gk}\",\"name\":{},\"ed\":\"{}\",\"call\":{},\"def\":{}}}",
                    esc(&gn),
                    gd.edition,
                    sp(gd.call_site),
                    sp(gd.def_site)
                ));
                g = gd.parent;
            }
            if !chain.is_empty() {
                let _ = write!(ex, ",\"gen\":[{}]", chain.join(","));
            }
        }
        if let Some(h) = r.ih {
            let _ = write!(ex, ",\"ih\":\"{h:016x}\"");
        }
        if let Some(t) = &r.toks {
            let _ = write!(ex, ",\"toks\":{t}");
        }
        if let Some((k, v)) = &r.env {
            let _ = write!(ex, ",\"env\":[{},{}]", esc(k), v.as_deref().map_or("null".into(), esc));
        }
        ex.push_str("},\n");
    }
    if ex.ends_with(",\n") {
        ex.truncate(ex.len() - 2);
    }
    // local (non-imported) source files of this crate
    let sm = sess.source_map();
    let mut local_files = Vec::new();
    for sf in sm.files().iter() {
        if !sf.is_imported() && matches!(sf.name, rustc_span::FileName::Real(_)) {
            local_files.push(file_idx(sf));
        }
    }
    // files loaded as (out-of-line) modules, as opposed to e.g. `include!`d ones
    let mut mods = Mods(sm, vec![file_idx(&sm.lookup_source_file(krate.spans.inner_span.lo()))]);
    rustc_ast::visit::walk_crate(&mut mods, krate);
    let mods = mods.1;
    let files = FILES.with(|f| std::mem::take(&mut f.borrow_mut().0));
    let cfg = sess
        .config
        .iter()
        .map(|(k, v)| format!("[{},{}]", esc(k.as_str()), v.map_or("null".into(), |v| esc(v.as_str()))))
        .collect::<Vec<_>>()
        .join(",");
    let args: Vec<String> = std::env::args().collect();
    let envs = ["CARGO_PKG_NAME", "CARGO_PKG_VERSION", "CARGO_MANIFEST_DIR", "CARGO_MANIFEST_PATH", "CARGO_CRATE_NAME", "CARGO_BIN_NAME", "OUT_DIR", "CARGO_PRIMARY_PACKAGE"]
        .iter()
        .filter_map(|k| std::env::var(k).ok().map(|v| format!("{}:{}", esc(k), esc(&v))))
        .collect::<Vec<_>>()
        .join(",");
    let crate_name = tcx.crate_name(rustc_hir::def_id::LOCAL_CRATE).to_string();
    // original crate types (capture sessions add `--test`)
    let types = args.windows(2).filter(|w| w[0] == "--crate-type").map(|w| esc(&w[1])).collect::<Vec<_>>().join(",");
    let out = format!(
        "{{\"v\":2,\"crate\":{},\"types\":[{types}],\"edition\":\"{}\",\"test\":{},\"cwd\":{},\"args\":[{}],\"env\":{{{envs}}},\"cfg\":[{cfg}],\"files\":[{}],\"local\":{:?},\"mods\":{:?},\"expns\":[\n{ex}\n]}}\n",
        esc(&crate_name),
        sess.edition(),
        sess.is_test_crate(),
        esc(&std::env::current_dir().unwrap_or_default().to_string_lossy()),
        args.iter().map(|a| esc(a)).collect::<Vec<_>>().join(","),
        files.iter().map(|f| esc(f)).collect::<Vec<_>>().join(","),
        local_files,
        mods,
    );
    let dir = std::path::Path::new(&dir);
    let base = format!("{crate_name}-{}", std::process::id());
    let tmp = dir.join(format!(".{base}.tmp"));
    if std::fs::write(&tmp, out).is_ok() {
        let _ = std::fs::rename(&tmp, dir.join(format!("{base}.json")));
    }
}
