//! A per-crate rust-analyzer database where macro calls are resolved from a rustc expansion
//! capture instead of rust-analyzer name resolution. Expansion itself still goes through
//! `hir_expand` (declarative and built-in macros), while procedural macro outputs are replayed
//! from the captured token streams.
use super::capture::{Capture, Expn, Gen};
use ra_ap_base_db::{
    Crate, CrateDisplayName, CrateGraphBuilder, CrateOrigin, CrateWorkspaceData, EditionedFileId,
    Env, FileSet, SourceDatabase, SourceRoot,
};
use ra_ap_cfg::{CfgExpr, CfgOptions};
use ra_ap_hir::Semantics;
use ra_ap_hir_expand::attrs::{AttrId, collect_item_tree_attrs};
use ra_ap_hir_expand::builtin::{
    BuiltinDeriveExpander, find_builtin_attr, find_builtin_derive, find_builtin_macro,
};
use ra_ap_hir_expand::change::ChangeWithProcMacros;
use ra_ap_hir_expand::eager::expand_eager_macro_input;
use ra_ap_hir_expand::mod_path::ModPath;
use ra_ap_hir_expand::name::Name;
use ra_ap_hir_expand::proc_macro::{
    CustomProcMacroExpander, ProcMacro, ProcMacroExpander, ProcMacroExpansionError, ProcMacroKind,
    ProcMacrosBuilder,
};
use ra_ap_hir_expand::tt;
use ra_ap_hir_expand::{
    AstId, AttrMacroAttrIds, ExpandTo, HirFileId, InFile, MacroCallId, MacroCallKind, MacroDefId,
    MacroDefKind, resolve_span,
};
use ra_ap_ide_db::RootDatabase;
use ra_ap_intern::Symbol;
use ra_ap_paths::{AbsPathBuf, Utf8PathBuf};
use ra_ap_span::{Edition, Span, SyntaxContext, TextRange, TextSize};
use ra_ap_syntax::ast::{self, HasAttrs, HasName};
use ra_ap_syntax::{AstNode, NodeOrToken, SyntaxKind, SyntaxNode, SyntaxToken, T};
use ra_ap_vfs::{FileId, VfsPath};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const FNLIKE: u8 = 0;
const ATTR: u8 = 1;
const DERIVE: u8 = 2;

/// Built-in attributes that rust-analyzer does not expand as attribute macros (derives are
/// handled separately, test attributes are skipped with `cfg(test)`); their outputs are
/// transparent for the purpose of matching nested calls.
fn transparent_builtin_attr(name: &str) -> bool {
    matches!(
        name,
        "derive" | "derive_const" | "test" | "bench" | "test_case"
    ) || find_builtin_attr(&Name::new_root(name)).is_none()
}

fn class(e: &Expn) -> Option<u8> {
    match e.kind.as_str() {
        "macro" => Some(FNLIKE),
        "attribute" => Some(ATTR),
        _ => None,
    }
}

fn edition(s: &str) -> Edition {
    s.parse().unwrap_or(Edition::CURRENT)
}

#[derive(Default)]
pub struct Stats {
    pub matched: AtomicUsize,
    pub synthesized: AtomicUsize,
    pub borrowed: AtomicUsize,
    pub matched_by_name: AtomicUsize,
    pub unmatched_calls: AtomicUsize,
    pub missing_defs: AtomicUsize,
}

#[derive(Default)]
struct State {
    exact: HashMap<(i64, u8, usize, u32), VecDeque<usize>>,
    by_name: HashMap<(i64, u8, String), VecDeque<usize>>,
    /// All calls by class, original position and name, regardless of parent.
    by_pos: HashMap<(u8, usize, u32, String), Vec<usize>>,
    consumed: Vec<bool>,
    call_of: HashMap<MacroCallId, usize>,
    node_cache: HashMap<(HirFileId, TextRange, SyntaxKind), Option<MacroCallId>>,
    defs: HashMap<usize, Option<MacroDefId>>,
    gen_macros: HashMap<(usize, u32), Vec<(String, AstId<ast::Macro>)>>,
    scanned: HashSet<MacroCallId>,
    pseudo_derives: HashMap<(HirFileId, TextRange), MacroCallId>,
    /// Calls that only rust-analyzer's built-in expanders produce (see [`SysMacros`]).
    synthetic: HashSet<MacroCallId>,
    sys_defs: HashMap<String, Option<MacroDefId>>,
    borrowed_defs: HashMap<String, Option<MacroDefId>>,
}

/// Standard library macros that rust-analyzer's built-in expanders call but rustc's do not
/// (e.g. `assert!(c)` becomes `$crate::panic::panic_2021!(..)` rather than a direct
/// `panicking::panic` call), so they have no captured expansion.
const SYS_MACROS: &[&str] = &[
    "panic",
    "panic_2015",
    "panic_2021",
    "unreachable_2015",
    "unreachable_2021",
    "const_format_args",
    "format_args",
];

#[derive(Clone)]
pub struct SysMacro {
    path: String,
    lo: u32,
    hi: u32,
    mk: String,
    ed: String,
}

/// Definition sites of [`SYS_MACROS`], collected from the standard library captures.
#[derive(Default)]
pub struct SysMacros(HashMap<String, SysMacro>);

impl SysMacros {
    pub fn add(&mut self, capture: &Capture) {
        for e in &capture.expns {
            let name = e.last_segment();
            let Some((f, lo, hi, _)) = e.def else {
                continue;
            };
            if !SYS_MACROS.contains(&name)
                || !matches!(e.mk.as_str(), "macro_rules" | "builtin-bang")
            {
                continue;
            }
            let Some(path) = capture
                .files
                .get(f)
                .filter(|p| p.contains("/library/core/src/"))
            else {
                continue;
            };
            self.0.entry(name.to_owned()).or_insert_with(|| SysMacro {
                path: path.clone(),
                lo,
                hi,
                mk: e.mk.clone(),
                ed: e.ed.clone(),
            });
        }
    }
}

pub enum DeriveExpansion {
    Builtin(BuiltinDeriveExpander),
    Call(MacroCallId),
    Missing,
}

pub struct Unit {
    db: Mutex<RootDatabase>,
    pub capture: Capture,
    pub krate: Crate,
    replay_krate: Crate,
    replay_fn: AstId<ast::Fn>,
    pub edition: Edition,
    cfg: CfgOptions,
    paths: HashMap<PathBuf, usize>,
    by_id: HashMap<u32, usize>,
    eff_parent: Vec<i64>,
    children: HashMap<u32, Vec<usize>>,
    /// Function-like calls written in real files, by last path segment.
    by_segment: HashMap<String, Vec<usize>>,
    attr_cands: HashMap<i64, Vec<usize>>,
    derive_attrs: HashMap<i64, Vec<usize>>,
    proc_idx: HashMap<usize, u32>,
    /// [`SysMacros`] with file indices into this unit's files.
    sys: HashMap<String, (usize, SysMacro)>,
    state: Mutex<State>,
    pub stats: Stats,
}

/// Process-wide cache of file contents shared by all units.
#[derive(Default)]
pub struct TextCache(Mutex<HashMap<String, Arc<str>>>);

impl TextCache {
    fn get(&self, path: &str) -> Arc<str> {
        if let Some(t) = self.0.lock().unwrap().get(path) {
            return t.clone();
        }
        let text: Arc<str> = std::fs::read(path)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
            .into();
        self.0.lock().unwrap().insert(path.to_owned(), text.clone());
        text
    }
}

impl Unit {
    pub fn new(mut capture: Capture, texts: &TextCache, sys: &SysMacros) -> anyhow::Result<Unit> {
        let edition = edition(&capture.edition);
        let root = capture
            .root_file()
            .ok_or_else(|| anyhow::anyhow!("no crate root in capture"))?;
        let root = root.to_string_lossy().into_owned();
        let root_idx = match capture.files.iter().position(|f| *f == root) {
            Some(i) => i,
            None => {
                capture.files.push(root);
                capture.files.len() - 1
            }
        };
        let sys = sys
            .0
            .iter()
            .map(|(name, m)| {
                let idx = match capture.files.iter().position(|f| *f == m.path) {
                    Some(i) => i,
                    None => {
                        capture.files.push(m.path.clone());
                        capture.files.len() - 1
                    }
                };
                (name.clone(), (idx, m.clone()))
            })
            .collect();
        let mut change = ChangeWithProcMacros::default();
        let mut file_set = FileSet::default();
        let mut paths = HashMap::new();
        for (i, path) in capture.files.iter().enumerate() {
            let id = FileId::from_raw(i as u32);
            let text = if path.starts_with('/') {
                texts.get(path).to_string()
            } else {
                String::new()
            };
            change.change_file(id, Some(text));
            let vpath = if path.starts_with('/') {
                // extraction looks files up by canonical path, e.g. `#[path = "../x.rs"]`
                paths.insert(super::canonical(Path::new(path)), i);
                paths.insert(PathBuf::from(path), i);
                VfsPath::new_real_path(path.clone())
            } else {
                VfsPath::new_virtual_path(format!("/__codeql_virtual__/{i}"))
            };
            file_set.insert(id, vpath);
        }
        let replay_file = FileId::from_raw(capture.files.len() as u32);
        change.change_file(replay_file, Some("fn __replay() {}".to_owned()));
        file_set.insert(
            replay_file,
            VfsPath::new_virtual_path("/__codeql_replay__.rs".to_owned()),
        );
        change.set_roots(vec![SourceRoot::new_local(file_set)]);

        let mut cfg = CfgOptions::default();
        for (k, v) in &capture.cfg {
            match v {
                None => cfg.insert_atom(Symbol::intern(k)),
                Some(v) => cfg.insert_key_value(Symbol::intern(k), Symbol::intern(v)),
            }
        }
        let mut env = Env::default();
        for (k, v) in &capture.env {
            env.insert(k.clone(), v.clone());
        }
        for e in &capture.expns {
            if let Some((k, Some(v))) = &e.env {
                env.insert(k.clone(), v.clone());
            }
        }
        let cwd = triomphe::Arc::new(AbsPathBuf::assert(Utf8PathBuf::from(capture.cwd.clone())));
        let ws = triomphe::Arc::new(CrateWorkspaceData {
            target: Err("no target data".to_owned().into()),
            toolchain: None,
        });
        let mut graph = CrateGraphBuilder::default();
        let unit_builder = graph.add_crate_root(
            FileId::from_raw(root_idx as u32),
            edition,
            Some(CrateDisplayName::from_canonical_name(&capture.krate)),
            capture.env.get("CARGO_PKG_VERSION").cloned(),
            cfg.clone(),
            None,
            env,
            CrateOrigin::Local {
                repo: None,
                name: Some(Symbol::intern(&capture.krate)),
            },
            vec![],
            false,
            cwd.clone(),
            ws.clone(),
        );
        let replay_builder = graph.add_crate_root(
            replay_file,
            edition,
            Some(CrateDisplayName::from_canonical_name("__codeql_replay")),
            None,
            CfgOptions::default(),
            None,
            Env::default(),
            CrateOrigin::Local {
                repo: None,
                name: None,
            },
            vec![],
            true,
            cwd,
            ws,
        );
        change.set_crate_graph(graph);

        let file_count = capture.files.len();
        let mut proc_idx = HashMap::new();
        let mut proc_macros = Vec::new();
        for (j, e) in capture.expns.iter_mut().enumerate() {
            if !e.is_proc() {
                continue;
            }
            let Some(toks) = e.toks.take() else { continue };
            let k = proc_macros.len() as u32;
            proc_idx.insert(j, k);
            proc_macros.push(ProcMacro {
                name: Symbol::intern(&format!("{k:08}")),
                kind: proc_kind(&e.mk),
                expander: Arc::new(Replay {
                    toks,
                    file_count,
                    edition,
                }),
                disabled: false,
            });
        }
        let mut builder = ProcMacrosBuilder::default();
        builder.insert(replay_builder, Ok(proc_macros));
        change.set_proc_macros(builder);
        let mut db = RootDatabase::new(None);
        change.apply(&mut db);
        let _ = unit_builder;
        let crates = ra_ap_base_db::all_crates(&db);
        let find = |file: FileId| {
            crates
                .iter()
                .copied()
                .find(|k| k.data(&db).root_file_id == file)
                .ok_or_else(|| anyhow::anyhow!("crate not found in replay database"))
        };
        let krate = find(FileId::from_raw(root_idx as u32))?;
        let replay_krate = find(replay_file)?;
        let replay_efid = EditionedFileId::new(&db, replay_file, edition);
        let replay_fn = {
            let tree = replay_efid.parse(&db).tree();
            let f = tree
                .syntax()
                .descendants()
                .find_map(ast::Fn::cast)
                .ok_or_else(|| anyhow::anyhow!("no replay fn"))?;
            let hir = HirFileId::from(replay_efid);
            InFile::new(hir, hir.ast_id_map(&db).ast_id(&f))
        };

        let by_id: HashMap<u32, usize> = capture
            .expns
            .iter()
            .enumerate()
            .map(|(j, e)| (e.id, j))
            .collect();
        let transparent =
            |e: &Expn| e.mk == "builtin-attr" && transparent_builtin_attr(e.last_segment());
        // Calls in a file loaded by a macro-generated `mod foo;` or by `include!` have that macro
        // as their rustc parent, while rust-analyzer sees them at file level: so is any call whose
        // file is not part of any ancestor's call or definition.
        let file_level = |e: &Expn| {
            let Some((f, ..)) = e.call else {
                return false;
            };
            let mut p = e.p;
            let mut guard = 0;
            while p > 0
                && let Some(&k) = by_id.get(&(p as u32))
                && guard < 256
            {
                let a = &capture.expns[k];
                if a.call.is_some_and(|c| c.0 == f) || a.def.is_some_and(|d| d.0 == f) {
                    return false;
                }
                p = a.p;
                guard += 1;
            }
            e.p > 0
        };
        let eff_parent: Vec<i64> = capture
            .expns
            .iter()
            .map(|e| {
                if file_level(e) {
                    return 0;
                }
                let mut p = e.p;
                let mut guard = 0;
                while p > 0
                    && let Some(&k) = by_id.get(&(p as u32))
                    && transparent(&capture.expns[k])
                    && guard < 64
                {
                    p = capture.expns[k].p;
                    guard += 1;
                }
                p
            })
            .collect();
        let mut order: Vec<usize> = (0..capture.expns.len()).collect();
        order.sort_by_key(|&j| capture.expns[j].id);
        let mut state = State {
            consumed: vec![false; capture.expns.len()],
            ..Default::default()
        };
        let mut children: HashMap<u32, Vec<usize>> = HashMap::new();
        let mut by_segment: HashMap<String, Vec<usize>> = HashMap::new();
        let mut attr_cands: HashMap<i64, Vec<usize>> = HashMap::new();
        let mut derive_attrs: HashMap<i64, Vec<usize>> = HashMap::new();
        for &j in &order {
            let e = &capture.expns[j];
            if e.p > 0 {
                children.entry(e.p as u32).or_default().push(j);
            }
            let parent = eff_parent[j];
            match class(e) {
                Some(FNLIKE) => {
                    if let Some((f, lo, _, _)) = e.call {
                        state
                            .exact
                            .entry((parent, FNLIKE, f, lo))
                            .or_default()
                            .push_back(j);
                        state
                            .by_pos
                            .entry((FNLIKE, f, lo, e.last_segment().to_owned()))
                            .or_default()
                            .push(j);
                        if capture.files[f].starts_with('/') {
                            by_segment
                                .entry(e.last_segment().to_owned())
                                .or_default()
                                .push(j);
                        }
                    }
                    state
                        .by_name
                        .entry((parent, FNLIKE, e.last_segment().to_owned()))
                        .or_default()
                        .push_back(j);
                }
                Some(ATTR) => {
                    if e.mk == "builtin-attr"
                        && matches!(e.last_segment(), "derive" | "derive_const")
                    {
                        derive_attrs.entry(parent).or_default().push(j);
                    } else if !transparent(e) {
                        attr_cands.entry(parent).or_default().push(j);
                    }
                }
                _ => {}
            }
        }
        Ok(Unit {
            db: Mutex::new(db),
            krate,
            replay_krate,
            replay_fn,
            edition,
            cfg,
            paths,
            by_id,
            eff_parent,
            children,
            by_segment,
            attr_cands,
            derive_attrs,
            proc_idx,
            sys,
            state: Mutex::new(state),
            stats: Stats::default(),
            capture,
        })
    }

    /// A database handle for one worker thread.
    pub fn db(&self) -> RootDatabase {
        self.db.lock().unwrap().clone()
    }

    pub fn file_id(&self, db: &RootDatabase, path: &Path) -> Option<EditionedFileId> {
        let idx = *self.paths.get(path)?;
        Some(EditionedFileId::new(
            db,
            FileId::from_raw(idx as u32),
            self.edition,
        ))
    }

    /// Local source files of this crate, as compiled by rustc.
    pub fn local_files(&self) -> impl Iterator<Item = &str> {
        self.capture
            .local
            .iter()
            .filter_map(|&i| self.capture.files.get(i))
            .map(String::as_str)
            .filter(|f| f.starts_with('/'))
    }

    pub fn cfg_excludes(&self, cfg: &CfgExpr) -> bool {
        self.cfg.check(cfg) == Some(false)
    }

    pub fn unconsumed(&self) -> usize {
        let state = self.state.lock().unwrap();
        state
            .consumed
            .iter()
            .enumerate()
            .filter(|&(j, c)| !c && class(&self.capture.expns[j]).is_some())
            .count()
    }

    fn abs_pos(&self, db: &RootDatabase, file: HirFileId, offset: TextSize) -> (usize, u32) {
        match file {
            HirFileId::FileId(f) => (f.file_id(db).index() as usize, offset.into()),
            HirFileId::MacroFile(_) => {
                let span = file.span_map(db).span_for_range(TextRange::empty(offset));
                let range = resolve_span(db, span);
                (
                    range.file_id.file_id(db).index() as usize,
                    range.range.start().into(),
                )
            }
        }
    }

    fn ctxt(&self, db: &RootDatabase, file: HirFileId, range: TextRange) -> SyntaxContext {
        file.span_map(db).span_for_range(range).ctx
    }

    fn depth(&self, db: &RootDatabase, file: HirFileId) -> u32 {
        match file {
            HirFileId::FileId(_) => 0,
            HirFileId::MacroFile(m) => m.loc(db).macro_depth + 1,
        }
    }

    /// The captured expansion id that `file` was expanded from (0 for the crate's own files).
    fn parent_of(&self, file: HirFileId) -> Option<i64> {
        match file {
            HirFileId::FileId(_) => Some(0),
            HirFileId::MacroFile(m) => {
                let state = self.state.lock().unwrap();
                match state.call_of.get(&m) {
                    Some(&j) => Some(self.capture.expns[j].id as i64),
                    None => state.synthetic.contains(&m).then_some(-1),
                }
            }
        }
    }

    /// `ih` disambiguates sibling calls sharing a call position (e.g. a `macro_rules` emitting
    /// the same call repeatedly), which rust-analyzer may resolve in any order.
    fn take(
        &self,
        parent: i64,
        class: u8,
        pos: (usize, u32),
        name: &str,
        ih: Option<u64>,
    ) -> Option<usize> {
        let mut guard = self.state.lock().unwrap();
        let state = &mut *guard;
        let consumed = &mut state.consumed;
        if let Some(ih) = ih
            && let Some(q) = state.exact.get_mut(&(parent, class, pos.0, pos.1))
            && q.len() > 1
            && let Some(k) = q
                .iter()
                .position(|&j| !consumed[j] && self.capture.expns[j].ih == Some(ih))
        {
            let j = q.remove(k).unwrap();
            consumed[j] = true;
            self.stats.matched.fetch_add(1, Ordering::Relaxed);
            return Some(j);
        }
        let mut pop = |q: Option<&mut VecDeque<usize>>| {
            let q = q?;
            while let Some(j) = q.pop_front() {
                if !consumed[j] {
                    consumed[j] = true;
                    return Some(j);
                }
            }
            None
        };
        if let Some(j) = pop(state.exact.get_mut(&(parent, class, pos.0, pos.1))) {
            self.stats.matched.fetch_add(1, Ordering::Relaxed);
            return Some(j);
        }
        // the same call seen from another file: rust-analyzer can view `include!`d code both
        // as a macro file and as a real file
        if let Some(js) = state.by_pos.get(&(class, pos.0, pos.1, name.to_owned())) {
            let j = js.iter().copied().find(|&j| !consumed[j]).unwrap_or(js[0]);
            consumed[j] = true;
            self.stats.matched.fetch_add(1, Ordering::Relaxed);
            return Some(j);
        }
        // a top-level capture anchored at another source position belongs to that call (e.g. this
        // one is cfg-disabled and was never expanded by rustc)
        let foreign = |j: usize| {
            parent == 0
                && self.capture.expns[j]
                    .call
                    .is_some_and(|(f, lo, ..)| (f, lo) != pos)
        };
        let q = state.by_name.get_mut(&(parent, class, name.to_owned()))?;
        q.retain(|&j| !consumed[j]);
        let k = q.iter().position(|&j| !foreign(j))?;
        let j = q.remove(k).unwrap();
        consumed[j] = true;
        self.stats.matched_by_name.fetch_add(1, Ordering::Relaxed);
        Some(j)
    }

    fn unmatched(&self, parent: i64, class: u8, pos: (usize, u32), name: &str) {
        self.stats.unmatched_calls.fetch_add(1, Ordering::Relaxed);
        if std::env::var_os("CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER_DEBUG").is_some() {
            tracing::warn!(
                "unmatched {} {name}! class {class} parent {parent} at {}:{}",
                self.capture.krate,
                self.capture.files.get(pos.0).map_or("?", String::as_str),
                pos.1
            );
        }
    }

    /// The definition of a call produced only by a rust-analyzer built-in expander: its parent
    /// is a captured built-in expansion or another such call.
    fn synthetic_def(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        parent: i64,
        name: &str,
    ) -> Option<MacroDefId> {
        let from_builtin = parent == -1
            || self
                .by_id
                .get(&(parent as u32))
                .is_some_and(|&k| self.capture.expns[k].mk == "builtin-bang");
        if parent == 0 || !from_builtin {
            return None;
        }
        self.sys_def(sema, name)
    }

    /// The definition of a call rustc never expanded (e.g. `#[cfg]`-disabled), which
    /// rust-analyzer still expands: borrowed from captured calls written with the same path, if
    /// these agree on one definition, or else for a plain name the last `macro_rules!` of that
    /// name before the call in its source file.
    fn borrowed_def(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        path: &ast::Path,
        name: &str,
        pos: (usize, u32),
    ) -> Option<MacroDefId> {
        let text: String = path
            .syntax()
            .text()
            .to_string()
            .split_whitespace()
            .collect();
        self.captured_def(sema, &text, name).or_else(|| {
            (text == name && self.capture.files.get(pos.0)?.starts_with('/'))
                .then(|| self.textual_def(sema, pos, name))
                .flatten()
        })
    }

    fn textual_def(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        (f, offset): (usize, u32),
        name: &str,
    ) -> Option<MacroDefId> {
        let db = sema.db;
        let efid = EditionedFileId::new(db, FileId::from_raw(f as u32), self.edition);
        let tree = efid.parse(db).tree();
        let mac = tree
            .syntax()
            .descendants()
            .filter_map(ast::MacroRules::cast)
            .filter(|m| {
                m.name().is_some_and(|n| n.text() == name)
                    && u32::from(m.syntax().text_range().end()) <= offset
            })
            .last()?;
        let hir = HirFileId::from(efid);
        let mac = ast::Macro::from(mac);
        self.def_from(
            sema,
            InFile::new(hir, hir.ast_id_map(db).ast_id(&mac)),
            "macro_rules",
            self.edition,
        )
    }

    fn captured_def(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        text: &str,
        name: &str,
    ) -> Option<MacroDefId> {
        if let Some(d) = self.state.lock().unwrap().borrowed_defs.get(text) {
            return *d;
        }
        let db = sema.db;
        let mut def = None;
        for &j in self.by_segment.get(name).into_iter().flatten().take(64) {
            let Some((f, lo, hi, _)) = self.capture.expns[j].call else {
                continue;
            };
            let file_text = db.file_text(FileId::from_raw(f as u32)).text(db);
            let Some(call) = file_text.get(lo as usize..hi as usize) else {
                continue;
            };
            let Some((call_path, _)) = call.split_once('!') else {
                continue;
            };
            if call_path.split_whitespace().collect::<String>() != *text {
                continue;
            }
            match (def, self.def_for(sema, j)) {
                (_, None) => {}
                (None, Some(d)) => def = Some(d),
                (Some(a), Some(b)) if a == b => {}
                _ => {
                    def = None;
                    break;
                }
            }
        }
        self.state
            .lock()
            .unwrap()
            .borrowed_defs
            .insert(text.to_owned(), def);
        def
    }

    fn sys_def(&self, sema: &Semantics<'_, RootDatabase>, name: &str) -> Option<MacroDefId> {
        if let Some(d) = self.state.lock().unwrap().sys_defs.get(name) {
            return *d;
        }
        let def = self
            .sys
            .get(name)
            .and_then(|(f, m)| self.make_def(sema, *f, m.lo, m.hi, name, &m.mk, edition(&m.ed)));
        self.state
            .lock()
            .unwrap()
            .sys_defs
            .insert(name.to_owned(), def);
        def
    }

    fn mark_consumed(&self, j: usize) {
        let mut state = self.state.lock().unwrap();
        state.consumed[j] = true;
    }

    fn record(&self, id: MacroCallId, j: usize) {
        self.state.lock().unwrap().call_of.insert(id, j);
    }

    fn cached(&self, key: &(HirFileId, TextRange, SyntaxKind)) -> Option<Option<MacroCallId>> {
        self.state.lock().unwrap().node_cache.get(key).copied()
    }

    fn cache(
        &self,
        key: (HirFileId, TextRange, SyntaxKind),
        value: Option<MacroCallId>,
    ) -> Option<MacroCallId> {
        self.state.lock().unwrap().node_cache.insert(key, value);
        value
    }

    // ---- definitions ----

    fn def_for(&self, sema: &Semantics<'_, RootDatabase>, j: usize) -> Option<MacroDefId> {
        if let Some(d) = self.state.lock().unwrap().defs.get(&j) {
            return *d;
        }
        let def = self.compute_def(sema, j);
        // a failed lookup may succeed once more expansions are known, so only cache successes
        if def.is_some() {
            self.state.lock().unwrap().defs.insert(j, def);
        } else {
            self.stats.missing_defs.fetch_add(1, Ordering::Relaxed);
            if std::env::var_os("CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER_DEBUG").is_some() {
                let e = &self.capture.expns[j];
                let file = |s: Option<(usize, u32, u32, u8)>| {
                    s.map(|(f, lo, ..)| {
                        let name = self.capture.files.get(f).map_or("?", String::as_str);
                        format!("{name}:{lo}")
                    })
                };
                tracing::warn!(
                    "missing def {} {}! ({}) call {:?} def {:?}",
                    self.capture.krate,
                    e.last_segment(),
                    e.mk,
                    file(e.call),
                    file(e.def),
                );
            }
        }
        def
    }

    fn compute_def(&self, sema: &Semantics<'_, RootDatabase>, j: usize) -> Option<MacroDefId> {
        let e = &self.capture.expns[j];
        let ed = edition(&e.ed);
        if e.is_proc() {
            let k = *self.proc_idx.get(&j)?;
            return Some(MacroDefId {
                krate: self.replay_krate,
                edition: ed,
                kind: MacroDefKind::ProcMacro(
                    self.replay_fn,
                    CustomProcMacroExpander::new(k),
                    proc_kind(&e.mk),
                ),
                local_inner: false,
                allow_internal_unsafe: false,
            });
        }
        let (f, lo, hi, _) = e.def?;
        if !e.r#gen.is_empty() {
            let mac = self.replay_gen(sema, &e.r#gen, e.last_segment(), (f, lo))?;
            return self.def_from(sema, mac, &e.mk, ed);
        }
        self.make_def(sema, f, lo, hi, e.last_segment(), &e.mk, ed)
    }

    /// Expands `mcall` with `def`, returning the expansion file.
    fn expand_gen(
        &self,
        db: &RootDatabase,
        file: HirFileId,
        mcall: &ast::MacroCall,
        def: MacroDefId,
    ) -> HirFileId {
        let ast_id = InFile::new(file, file.ast_id_map(db).ast_id(mcall));
        let range = mcall
            .path()
            .map_or(mcall.syntax().text_range(), |p| p.syntax().text_range());
        let id = def.make_call(
            db,
            self.krate,
            MacroCallKind::FnLike {
                ast_id,
                expand_to: ExpandTo::from_call_site(mcall),
                eager: None,
            },
            self.ctxt(db, file, range),
            self.depth(db, file),
        );
        HirFileId::MacroFile(id)
    }

    /// Like [`Self::generated_macro`], also looking into the expansions of calls in `file` to
    /// macros of the source file `tree` (e.g. a generator forwarding to itself).
    #[allow(clippy::too_many_arguments)]
    fn generated_macro_deep(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        tree: &ast::SourceFile,
        hir: HirFileId,
        file: HirFileId,
        name: &str,
        at: (usize, u32),
        ed: Edition,
        depth: u32,
    ) -> Option<AstId<ast::Macro>> {
        let db = sema.db;
        if let Some(mac) = self.generated_macro(db, file, name, Some(at)) {
            return Some(mac);
        }
        if depth == 0 {
            return None;
        }
        let calls: Vec<_> = file
            .parse_or_expand(db)
            .descendants()
            .filter_map(ast::MacroCall::cast)
            .collect();
        calls.iter().find_map(|mcall| {
            let cname = mcall.path()?.segment()?.name_ref()?.text().to_string();
            let cdef = tree
                .syntax()
                .descendants()
                .filter_map(ast::Macro::cast)
                .filter(|m| m.name().is_some_and(|n| n.text() == cname))
                .last()?;
            let cdef = self.def_from(
                sema,
                InFile::new(hir, hir.ast_id_map(db).ast_id(&cdef)),
                "macro_rules",
                ed,
            )?;
            let inner = self.expand_gen(db, file, mcall, cdef);
            self.generated_macro_deep(sema, tree, hir, inner, name, at, ed, depth - 1)
        })
    }

    fn generated_macro(
        &self,
        db: &RootDatabase,
        file: HirFileId,
        name: &str,
        at: Option<(usize, u32)>,
    ) -> Option<AstId<ast::Macro>> {
        // several definitions can be generated under different `cfg`s: prefer the one at the
        // captured definition site
        let cands: Vec<_> = file
            .parse_or_expand(db)
            .descendants()
            .filter_map(ast::Macro::cast)
            .filter(|m| m.name().is_some_and(|n| n.text() == name))
            .collect();
        let mac = cands
            .iter()
            .find(|m| {
                at.is_some()
                    && macro_keyword(m).map(|kw| self.abs_pos(db, file, kw.text_range().start()))
                        == at
            })
            .or(cands.last())?;
        Some(InFile::new(file, file.ast_id_map(db).ast_id(mac)))
    }

    /// Re-expands the chain of calls that generated a foreign macro definition.
    fn replay_gen(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        chain: &[Gen],
        name: &str,
        at: (usize, u32),
    ) -> Option<AstId<ast::Macro>> {
        let db = sema.db;
        let mut file: Option<HirFileId> = None;
        for g in chain.iter().rev() {
            let (cf, clo, _, _) = g.call?;
            let (df, dlo, dhi, _) = g.def?;
            let ed = edition(&g.ed);
            let at_call = |f: HirFileId, m: &ast::MacroCall| {
                m.path().is_some_and(|p| {
                    self.abs_pos(db, f, p.syntax().text_range().start()) == (cf, clo)
                })
            };
            let (hir, mcall) = match file {
                None => {
                    let hir =
                        HirFileId::from(EditionedFileId::new(db, FileId::from_raw(cf as u32), ed));
                    (hir, hir.parse_or_expand(db))
                }
                Some(f) => (f, f.parse_or_expand(db)),
            };
            let mcall = mcall
                .descendants()
                .filter_map(ast::MacroCall::cast)
                .find(|m| at_call(hir, m))?;
            let gname = g.name.rsplit("::").next()?;
            let def = self.make_def(sema, df, dlo, dhi, gname, "macro_rules", ed)?;
            file = Some(self.expand_gen(db, hir, &mcall, def));
        }
        self.generated_macro(db, file?, name, Some(at))
    }

    #[allow(clippy::too_many_arguments)]
    fn make_def(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        f: usize,
        lo: u32,
        hi: u32,
        name: &str,
        mk: &str,
        ed: Edition,
    ) -> Option<MacroDefId> {
        let mac = self.find_macro(sema, f, lo, hi, name, ed)?;
        self.def_from(sema, mac, mk, ed)
    }

    fn def_from(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        mac: AstId<ast::Macro>,
        mk: &str,
        ed: Edition,
    ) -> Option<MacroDefId> {
        let db = sema.db;
        let node = mac.to_node(db);
        let builtin_name = builtin_name(&node);
        let kind = match mk {
            "builtin-bang" => match find_builtin_macro(&Name::new_root(&builtin_name?)) {
                Some(found) => found.either(
                    |x| MacroDefKind::BuiltIn(mac, x),
                    |x| MacroDefKind::BuiltInEager(mac, x),
                ),
                None => MacroDefKind::UnimplementedBuiltIn(mac),
            },
            "builtin-attr" => {
                MacroDefKind::BuiltInAttr(mac, find_builtin_attr(&Name::new_root(&builtin_name?))?)
            }
            "builtin-derive" => MacroDefKind::BuiltInDerive(
                mac,
                find_builtin_derive(&Name::new_root(&builtin_name?))?,
            ),
            _ => {
                let styles = mac.decl_macro_expander(db, self.krate).mac.rule_styles();
                MacroDefKind::Declarative(mac, styles)
            }
        };
        let local_inner = node.attrs().any(|a| {
            let text = a.syntax().text().to_string();
            text.contains("macro_export") && text.contains("local_inner_macros")
        });
        Some(MacroDefId {
            krate: self.krate,
            edition: ed,
            kind,
            local_inner,
            allow_internal_unsafe: false,
        })
    }

    /// Finds the macro definition whose definition span is `[lo, hi)` in capture file `f`. Macros
    /// generated by other macros are looked up among the expansions produced so far.
    fn find_macro(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        f: usize,
        lo: u32,
        hi: u32,
        name: &str,
        ed: Edition,
    ) -> Option<AstId<ast::Macro>> {
        let db = sema.db;
        if f < self.capture.files.len() {
            let efid = EditionedFileId::new(db, FileId::from_raw(f as u32), ed);
            let tree = efid.parse(db).tree();
            let len: u32 = tree.syntax().text_range().end().into();
            if hi <= len && lo <= hi {
                let range = TextRange::new(lo.into(), hi.into());
                let elem = tree.syntax().covering_element(range);
                let start = match elem {
                    NodeOrToken::Node(n) => Some(n),
                    NodeOrToken::Token(t) => t.parent(),
                };
                let hir = HirFileId::from(efid);
                if let Some(mac) = start
                    .iter()
                    .flat_map(|n| n.ancestors())
                    .find_map(ast::Macro::cast)
                    // definitions from other crates span up to the name, local ones the whole item
                    && (macro_name_end(&mac) == Some(hi)
                        || u32::from(mac.syntax().text_range().end()) == hi)
                {
                    return Some(InFile::new(hir, hir.ast_id_map(db).ast_id(&mac)));
                }
                // a definition written in the arguments of a call to a macro of the same file
                if let Some(mcall) = start
                    .iter()
                    .flat_map(|n| n.ancestors())
                    .find_map(ast::MacroCall::cast)
                    && let Some(cname) = mcall
                        .path()
                        .and_then(|p| p.segment()?.name_ref())
                        .map(|n| n.text().to_string())
                    && let Some(cdef) = tree
                        .syntax()
                        .descendants()
                        .filter_map(ast::Macro::cast)
                        .filter(|m| {
                            m.name().is_some_and(|n| n.text() == cname)
                                && m.syntax().text_range().end()
                                    <= mcall.syntax().text_range().start()
                        })
                        .last()
                    && let Some(cdef) = self.def_from(
                        sema,
                        InFile::new(hir, hir.ast_id_map(db).ast_id(&cdef)),
                        "macro_rules",
                        ed,
                    )
                {
                    let file = self.expand_gen(db, hir, &mcall, cdef);
                    if let Some(mac) =
                        self.generated_macro_deep(sema, &tree, hir, file, name, (f, lo), ed, 4)
                    {
                        return Some(mac);
                    }
                }
            }
        }
        self.scan_generated_macros(db);
        let state = self.state.lock().unwrap();
        let pick = |v: &Vec<(String, AstId<ast::Macro>)>| {
            v.iter().rev().find(|(n, _)| n == name).map(|(_, id)| *id)
        };
        let found = state
            .gen_macros
            .get(&(f, lo))
            .and_then(pick)
            .or_else(|| state.gen_macros.values().find_map(pick));
        if found.is_none()
            && std::env::var_os("CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER_DEBUG").is_some()
        {
            let keys: Vec<_> = state
                .gen_macros
                .iter()
                .filter(|(_, v)| v.iter().any(|(n, _)| n == name))
                .map(|(k, _)| *k)
                .collect();
            tracing::warn!(
                "find_macro {name} at {f}:{lo}..{hi} failed; generated with that name at {keys:?}; {} calls scanned",
                state.scanned.len()
            );
        }
        found
    }

    fn scan_generated_macros(&self, db: &RootDatabase) {
        let pending: Vec<MacroCallId> = {
            let state = self.state.lock().unwrap();
            state
                .call_of
                .keys()
                .filter(|id| !state.scanned.contains(id))
                .copied()
                .collect()
        };
        let mut found = Vec::new();
        for id in &pending {
            let file = HirFileId::MacroFile(*id);
            let root = file.parse_or_expand(db);
            for mac in root.descendants().filter_map(ast::Macro::cast) {
                let Some(name) = mac.name() else { continue };
                let Some(kw) = macro_keyword(&mac) else {
                    continue;
                };
                let pos = self.abs_pos(db, file, kw.text_range().start());
                let ast_id = InFile::new(file, file.ast_id_map(db).ast_id(&mac));
                found.push((pos, name.text().to_string(), ast_id));
            }
        }
        let mut state = self.state.lock().unwrap();
        state.scanned.extend(pending);
        for (pos, name, id) in found {
            state.gen_macros.entry(pos).or_default().push((name, id));
        }
    }

    // ---- calls ----

    pub fn resolve_macro_call(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        mcall: &ast::MacroCall,
    ) -> Option<MacroCallId> {
        let db = sema.db;
        let file = sema.hir_file_for(mcall.syntax());
        let key = (file, mcall.syntax().text_range(), mcall.syntax().kind());
        if let Some(v) = self.cached(&key) {
            return v;
        }
        let result = (|| {
            let path = mcall.path()?;
            let parent = self.parent_of(file)?;
            let path_range = path.syntax().text_range();
            let mut pos = self.abs_pos(db, file, path_range.start());
            if path
                .syntax()
                .first_token()
                .is_some_and(|t| t.text() == "$crate")
            {
                // rustc's call span starts at the `$`, rust-analyzer's `$crate` at the `crate`
                pos.1 = pos.1.saturating_sub(1);
            }
            let name = path.segment()?.name_ref()?.text().to_string();
            let ih = mcall.token_tree().map(|tt| super::capture::input_hash(&tt));
            let (j, def) = match self.take(parent, FNLIKE, pos, &name, ih) {
                Some(j) => (Some(j), self.def_for(sema, j)?),
                None => match self.synthetic_def(sema, parent, &name) {
                    Some(def) => {
                        self.stats.synthesized.fetch_add(1, Ordering::Relaxed);
                        (None, def)
                    }
                    None => match self.borrowed_def(sema, &path, &name, pos) {
                        Some(def) => {
                            self.stats.borrowed.fetch_add(1, Ordering::Relaxed);
                            (None, def)
                        }
                        None => {
                            self.unmatched(parent, FNLIKE, pos, &name);
                            return None;
                        }
                    },
                },
            };
            let ast_id = InFile::new(file, file.ast_id_map(db).ast_id(mcall));
            let ctxt = self.ctxt(db, file, path_range);
            let depth = self.depth(db, file);
            let id = if matches!(def.kind, MacroDefKind::BuiltInEager(..)) {
                if let Some(j) = j {
                    self.consume_descendants(j);
                }
                let resolver = |path: &ModPath| match j {
                    Some(j) => self.resolve_eager_path(sema, j, path),
                    None => self.sys_def(sema, path.segments().last()?.as_str()),
                };
                expand_eager_macro_input(
                    db,
                    self.krate,
                    mcall,
                    ast_id,
                    def,
                    ctxt,
                    depth,
                    128,
                    &resolver,
                    &mut |_, _| {},
                )
                .value?
            } else {
                def.make_call(
                    db,
                    self.krate,
                    MacroCallKind::FnLike {
                        ast_id,
                        expand_to: ExpandTo::from_call_site(mcall),
                        eager: None,
                    },
                    ctxt,
                    depth,
                )
            };
            match j {
                Some(j) => self.record(id, j),
                None => {
                    self.state.lock().unwrap().synthetic.insert(id);
                }
            }
            Some(id)
        })();
        self.cache(key, result)
    }

    fn consume_descendants(&self, j: usize) {
        let mut stack = vec![self.capture.expns[j].id];
        while let Some(id) = stack.pop() {
            for &c in self.children.get(&id).into_iter().flatten() {
                self.mark_consumed(c);
                stack.push(self.capture.expns[c].id);
            }
        }
    }

    fn resolve_eager_path(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        j: usize,
        path: &ModPath,
    ) -> Option<MacroDefId> {
        let name = path.segments().last()?.as_str().to_owned();
        let mut stack = vec![self.capture.expns[j].id];
        while let Some(id) = stack.pop() {
            for &c in self.children.get(&id).into_iter().flatten() {
                if self.capture.expns[c].last_segment() == name {
                    return self.def_for(sema, c);
                }
                stack.push(self.capture.expns[c].id);
            }
        }
        let c = self
            .capture
            .expns
            .iter()
            .position(|e| class(e) == Some(FNLIKE) && e.last_segment() == name)?;
        self.def_for(sema, c)
    }

    /// The position of `node` in absolute original-file coordinates, plus the position of its
    /// last token (used to test whether a captured call span falls inside it).
    fn abs_extent(
        &self,
        db: &RootDatabase,
        file: HirFileId,
        node: &SyntaxNode,
    ) -> ((usize, u32), (usize, u32)) {
        let start = self.abs_pos(db, file, node.text_range().start());
        let last = node
            .last_token()
            .map_or(node.text_range().start(), |t| t.text_range().start());
        let end = self.abs_pos(db, file, last);
        (start, end)
    }

    pub fn resolve_attr_call(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        item: &ast::Item,
    ) -> Option<MacroCallId> {
        let db = sema.db;
        let file = sema.hir_file_for(item.syntax());
        let key = (file, item.syntax().text_range(), item.syntax().kind());
        if let Some(v) = self.cached(&key) {
            return v;
        }
        let result = (|| {
            let parent = self.parent_of(file)?;
            let cands = self.attr_cands.get(&parent)?;
            let by_pos = ast::attrs_including_inner(item).find_map(|attr| {
                let ((f, lo), (_, hi)) = self.abs_extent(db, file, attr.syntax());
                let state = self.state.lock().unwrap();
                cands
                    .iter()
                    .copied()
                    .find(|&j| {
                        !state.consumed[j]
                            && self.capture.expns[j]
                                .call
                                .is_some_and(|(cf, clo, _, _)| cf == f && lo <= clo && clo <= hi)
                    })
                    .map(|j| (attr, j))
            });
            // an attribute produced by a proc macro has no source position of its own, while
            // rustc records it at the producing call site: match it by name within its parent
            let by_name = || {
                (parent != 0).then_some(())?;
                ast::attrs_including_inner(item).find_map(|attr| {
                    let name = attr.path()?.segment()?.name_ref()?;
                    let state = self.state.lock().unwrap();
                    cands
                        .iter()
                        .copied()
                        .find(|&j| {
                            !state.consumed[j]
                                && self.capture.expns[j].last_segment() == name.text()
                        })
                        .map(|j| (attr, j))
                })
            };
            let (attr, j) = by_pos.or_else(by_name)?;
            let e = &self.capture.expns[j];
            let name = e.last_segment();
            let mut index = 0u32;
            let mut found = None;
            collect_item_tree_attrs(
                item,
                || &self.cfg,
                |meta, top_attr| {
                    if top_attr.syntax().text_range() == attr.syntax().text_range()
                        && meta
                            .path()
                            .and_then(|p| p.segment())
                            .and_then(|s| s.name_ref())
                            .is_some_and(|n| n.text() == name)
                    {
                        found = Some((index, meta));
                        return ControlFlow::Break(());
                    }
                    index += 1;
                    ControlFlow::Continue(())
                },
            );
            let (index, meta) = found?;
            self.mark_consumed(j);
            self.stats.matched.fetch_add(1, Ordering::Relaxed);
            let def = self.def_for(sema, j)?;
            let attr_id = AttrId::from_item_tree_index(index);
            let ast_id = InFile::new(file, file.ast_id_map(db).ast_id(item));
            let ctxt = meta.path().map_or_else(
                || self.ctxt(db, file, meta.syntax().text_range()),
                |p| self.ctxt(db, file, p.syntax().text_range()),
            );
            let id = def.make_call(
                db,
                self.krate,
                MacroCallKind::Attr {
                    ast_id,
                    attr_args: None,
                    censored_attr_ids: AttrMacroAttrIds::from_one(attr_id),
                },
                ctxt,
                self.depth(db, file),
            );
            self.record(id, j);
            Some(id)
        })();
        self.cache(key, result)
    }

    /// Resolves the derives of a top-level `#[derive(...)]` or `#[derive_const(...)]` meta of `adt`, in order. Returns
    /// `None` if `meta` is not a derive attribute expanded by rustc.
    pub fn resolve_derives(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        adt: &ast::Adt,
        meta: &ast::Meta,
    ) -> Option<Vec<DeriveExpansion>> {
        let db = sema.db;
        let path = meta.path()?;
        let name = path.segment()?.name_ref()?;
        if !matches!(&*name.text(), "derive" | "derive_const") {
            return None;
        }
        let file = sema.hir_file_for(adt.syntax());
        let parent = self.parent_of(file)?;
        let ((f, lo), _) = self.abs_extent(db, file, meta.syntax());
        let paths = derive_paths(meta);
        let first = paths
            .first()
            .map(|t| self.abs_pos(db, file, t.text_range().start()));
        // the derived item's own macro calls are children too
        let derives_of = |j: usize| -> Vec<usize> {
            self.children
                .get(&self.capture.expns[j].id)
                .into_iter()
                .flatten()
                .copied()
                .filter(|&c| self.capture.expns[c].kind == "derive macro")
                .collect()
        };
        let d = {
            let state = self.state.lock().unwrap();
            let all = self.derive_attrs.get(&parent)?;
            // an exact position match may be resolved again (e.g. by later semantic queries)
            let exact = all.iter().copied().find(|&j| {
                self.capture.expns[j]
                    .call
                    .is_some_and(|(cf, clo, chi, _)| cf == f && clo <= lo && lo <= chi)
            });
            let cands: Vec<usize> = all
                .iter()
                .copied()
                .filter(|&j| !state.consumed[j])
                .collect();
            // the attribute span may come from a different macro than the meta tokens (e.g.
            // `$(#$attr)*` forwarding), so fall back to the derive paths, then uniqueness
            exact
                .or_else(|| {
                    cands.iter().copied().find(|&j| {
                        derives_of(j).iter().any(|&c| {
                            self.capture.expns[c]
                                .call
                                .is_some_and(|(cf, clo, _, _)| Some((cf, clo)) == first)
                        })
                    })
                })
                .or_else(|| (cands.len() == 1).then(|| cands[0]))?
        };
        self.mark_consumed(d);
        let derives = derives_of(d);
        let item: ast::Item = adt.clone().into();
        let mut out = Vec::new();
        for (i, start) in paths.iter().enumerate() {
            let pos = self.abs_pos(db, file, start.text_range().start());
            let c = derives
                .iter()
                .copied()
                .find(|&c| {
                    self.capture.expns[c]
                        .call
                        .is_some_and(|(cf, clo, _, _)| (cf, clo) == pos)
                })
                .or_else(|| (derives.len() == paths.len()).then(|| derives[i]));
            let Some(c) = c else {
                self.unmatched(parent, DERIVE, pos, &start.to_string());
                out.push(DeriveExpansion::Missing);
                continue;
            };
            self.mark_consumed(c);
            self.stats.matched.fetch_add(1, Ordering::Relaxed);
            let e = &self.capture.expns[c];
            if e.mk == "builtin-derive" {
                out.push(
                    find_builtin_derive(&Name::new_root(e.last_segment()))
                        .map_or(DeriveExpansion::Missing, DeriveExpansion::Builtin),
                );
                continue;
            }
            let call = (|| {
                let def = self.def_for(sema, c)?;
                let pseudo = self.pseudo_derive_call(sema, file, &item, meta, d)?;
                let loc = pseudo.loc(db);
                let MacroCallKind::Attr {
                    censored_attr_ids, ..
                } = &loc.kind
                else {
                    return None;
                };
                let ast_id = InFile::new(file, file.ast_id_map(db).ast_id(adt));
                let ctxt = self.ctxt(db, file, start.text_range());
                Some(def.make_call(
                    db,
                    self.krate,
                    MacroCallKind::Derive {
                        ast_id,
                        derive_attr_index: censored_attr_ids.invoc_attr(),
                        derive_index: i as u32,
                        derive_macro_id: pseudo,
                    },
                    ctxt,
                    self.depth(db, file),
                ))
            })();
            match call {
                Some(id) => {
                    self.record(id, c);
                    out.push(DeriveExpansion::Call(id));
                }
                None => out.push(DeriveExpansion::Missing),
            }
        }
        Some(out)
    }

    fn pseudo_derive_call(
        &self,
        sema: &Semantics<'_, RootDatabase>,
        file: HirFileId,
        item: &ast::Item,
        meta: &ast::Meta,
        d: usize,
    ) -> Option<MacroCallId> {
        let db = sema.db;
        let key = (file, meta.syntax().text_range());
        if let Some(id) = self.state.lock().unwrap().pseudo_derives.get(&key) {
            return Some(*id);
        }
        let mut index = 0u32;
        let mut found = None;
        collect_item_tree_attrs(
            item,
            || &self.cfg,
            |m, _| {
                if m.syntax().text_range() == meta.syntax().text_range() {
                    found = Some(index);
                    return ControlFlow::Break(());
                }
                index += 1;
                ControlFlow::Continue(())
            },
        );
        let attr_id = AttrId::from_item_tree_index(found?);
        let def = self.def_for(sema, d)?;
        let ctxt = self.ctxt(db, file, meta.syntax().text_range());
        let id = def.make_call(
            db,
            self.krate,
            MacroCallKind::Attr {
                ast_id: InFile::new(file, file.ast_id_map(db).ast_id(item)),
                attr_args: None,
                censored_attr_ids: AttrMacroAttrIds::from_one(attr_id),
            },
            ctxt,
            self.depth(db, file),
        );
        self.state.lock().unwrap().pseudo_derives.insert(key, id);
        Some(id)
    }

    pub fn expansion_name(&self, id: MacroCallId) -> Option<String> {
        let state = self.state.lock().unwrap();
        state
            .call_of
            .get(&id)
            .map(|&j| self.capture.expns[j].name.clone())
    }

    pub fn by_id(&self, id: u32) -> Option<&Expn> {
        self.by_id.get(&id).map(|&j| &self.capture.expns[j])
    }

    pub fn eff_parent(&self, j: usize) -> i64 {
        self.eff_parent[j]
    }
}

fn proc_kind(mk: &str) -> ProcMacroKind {
    match mk {
        "bang-proc-macro" => ProcMacroKind::Bang,
        "attr-proc-macro" => ProcMacroKind::Attr,
        _ => ProcMacroKind::CustomDerive,
    }
}

fn macro_keyword(mac: &ast::Macro) -> Option<SyntaxToken> {
    mac.syntax()
        .children_with_tokens()
        .filter_map(NodeOrToken::into_token)
        .find(|t| matches!(t.kind(), T![macro_rules] | T![macro]) || t.text() == "macro_rules")
}

fn macro_name_end(mac: &ast::Macro) -> Option<u32> {
    let name = match mac {
        ast::Macro::MacroRules(m) => m.name(),
        ast::Macro::MacroDef(m) => m.name(),
    }?;
    Some(name.syntax().text_range().end().into())
}

/// The name a `#[rustc_builtin_macro]` definition is registered under.
fn builtin_name(mac: &ast::Macro) -> Option<String> {
    let default = mac.name().map(|n| n.text().to_string());
    for attr in mac.attrs() {
        let Some(meta) = attr.meta() else { continue };
        if meta
            .path()
            .is_none_or(|p| p.syntax().text() != "rustc_builtin_macro")
        {
            continue;
        }
        if let ast::Meta::KeyValueMeta(kv) = &meta
            && let Some(ast::Expr::Literal(lit)) = kv.expr()
        {
            return Some(lit.syntax().text().to_string().trim_matches('"').to_owned());
        }
        if let ast::Meta::TokenTreeMeta(tt) = &meta
            && let Some(ident) = tt.token_tree().and_then(|t| {
                t.syntax()
                    .children_with_tokens()
                    .filter_map(NodeOrToken::into_token)
                    .find(|t| t.kind() == SyntaxKind::IDENT)
            })
        {
            return Some(ident.text().to_owned());
        }
    }
    default
}

/// First token of each comma-separated path in a `derive(...)` meta.
fn derive_paths(meta: &ast::Meta) -> Vec<SyntaxToken> {
    let ast::Meta::TokenTreeMeta(meta) = meta else {
        return vec![];
    };
    let Some(tt) = meta.token_tree() else {
        return vec![];
    };
    let mut out = Vec::new();
    let mut expect_start = true;
    for elem in tt.syntax().children_with_tokens() {
        let NodeOrToken::Token(t) = elem else {
            continue;
        };
        match t.kind() {
            T!['('] | T![')'] => continue,
            T![,] => expect_start = true,
            k if k.is_trivia() => continue,
            _ if expect_start => {
                out.push(t);
                expect_start = false;
            }
            _ => {}
        }
    }
    out
}

/// Replays a captured procedural macro output token stream.
struct Replay {
    toks: serde_json::Value,
    file_count: usize,
    edition: Edition,
}

impl std::fmt::Debug for Replay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Replay")
    }
}

impl Replay {
    fn span<'a>(
        &self,
        db: &'a dyn SourceDatabase,
        sp: &serde_json::Value,
        call_site: Span,
        maps: &mut HashMap<usize, Option<(u32, &'a ra_ap_span::RealSpanMap)>>,
        input: &HashMap<(ra_ap_span::SpanAnchor, TextRange), Span>,
    ) -> Span {
        let Some(a) = sp.as_array() else {
            return call_site;
        };
        let get = |i: usize| a.get(i).and_then(serde_json::Value::as_u64);
        let (Some(f), Some(lo), Some(hi), Some(root)) = (get(0), get(1), get(2), get(3)) else {
            return call_site;
        };
        let f = f as usize;
        if f >= self.file_count {
            return call_site;
        }
        let entry = maps.entry(f).or_insert_with(|| {
            let efid = EditionedFileId::new(db, FileId::from_raw(f as u32), self.edition);
            let len = db.file_text(efid.file_id(db)).text(db).len() as u32;
            match HirFileId::from(efid).span_map(db) {
                ra_ap_hir_expand::span_map::SpanMap::RealSpanMap(m) => Some((len, m)),
                _ => None,
            }
        });
        match entry {
            Some((len, map)) if hi as u32 <= *len && lo <= hi => {
                let span =
                    map.span_for_range(TextRange::new((lo as u32).into(), (hi as u32).into()));
                // a token the proc macro took from its input keeps the input token's span (and
                // hygiene), like with rust-analyzer's proc-macro server; a macro-produced token
                // only matches a macro-produced input token, ruling out e.g. call-site spans
                match input.get(&(span.anchor, span.range)) {
                    Some(s) if root == 1 || !s.ctx.is_root() => *s,
                    _ if root == 1 => span,
                    _ => call_site,
                }
            }
            _ => call_site,
        }
    }
}

impl ProcMacroExpander for Replay {
    fn expand(
        &self,
        db: &dyn SourceDatabase,
        subtree: &tt::TopSubtree,
        attrs: Option<&tt::TopSubtree>,
        _env: &Env,
        _def_site: Span,
        call_site: Span,
        _mixed_site: Span,
        _current_dir: String,
    ) -> Result<tt::TopSubtree, ProcMacroExpansionError> {
        let mut maps = HashMap::new();
        let mut input = HashMap::new();
        for t in std::iter::once(subtree)
            .chain(attrs)
            .flat_map(|t| t.token_trees().iter_flat_tokens())
        {
            let spans = match &t {
                tt::TokenTree::Leaf(l) => [Some(*l.span()), None],
                tt::TokenTree::Subtree(s) => [Some(s.delimiter.open), Some(s.delimiter.close)],
            };
            for s in spans.into_iter().flatten() {
                input.entry((s.anchor, s.range)).or_insert(s);
            }
        }
        let mut b = tt::TopSubtreeBuilder::new(tt::Delimiter::invisible_spanned(call_site));
        let mut depth = 0usize;
        for tok in self.toks.as_array().into_iter().flatten() {
            let Some(a) = tok.as_array() else { continue };
            let tag = a.first().and_then(|v| v.as_str()).unwrap_or("");
            let text = a.get(1).and_then(|v| v.as_str()).unwrap_or("");
            let span = |maps: &mut _, i: usize| {
                self.span(
                    db,
                    a.get(i).unwrap_or(&serde_json::Value::Null),
                    call_site,
                    maps,
                    &input,
                )
            };
            match tag {
                "I" => b.push(tt::Leaf::Ident(tt::Ident::new(text, span(&mut maps, 2)))),
                "L" => b.push(tt::Leaf::Literal(tt::token_to_literal(
                    text,
                    span(&mut maps, 2),
                ))),
                "P" => {
                    let joint = a.get(2).and_then(|v| v.as_u64()) == Some(1);
                    if let Some(c) = text.chars().next() {
                        b.push(tt::Leaf::Punct(tt::Punct {
                            char: c,
                            spacing: if joint {
                                tt::Spacing::Joint
                            } else {
                                tt::Spacing::Alone
                            },
                            span: span(&mut maps, 3),
                        }));
                    }
                }
                "D" => {
                    let s = span(&mut maps, 2);
                    let inner = text.starts_with("//!") || text.starts_with("/*!");
                    let body = text
                        .strip_prefix("///")
                        .or_else(|| text.strip_prefix("//!"))
                        .or_else(|| {
                            text.strip_prefix("/**")
                                .or_else(|| text.strip_prefix("/*!"))
                                .and_then(|t| t.strip_suffix("*/"))
                        })
                        .unwrap_or(text);
                    let punct = |c| {
                        tt::Leaf::Punct(tt::Punct {
                            char: c,
                            spacing: tt::Spacing::Alone,
                            span: s,
                        })
                    };
                    b.push(punct('#'));
                    if inner {
                        b.push(punct('!'));
                    }
                    b.open(tt::DelimiterKind::Bracket, s);
                    b.push(tt::Leaf::Ident(tt::Ident::new("doc", s)));
                    b.push(punct('='));
                    b.push(tt::Leaf::Literal(tt::token_to_literal(
                        &format!("{body:?}"),
                        s,
                    )));
                    b.close(s);
                }
                "O" => {
                    let kind = match text {
                        "(" => tt::DelimiterKind::Parenthesis,
                        "{" => tt::DelimiterKind::Brace,
                        "[" => tt::DelimiterKind::Bracket,
                        _ => tt::DelimiterKind::Invisible,
                    };
                    b.open(kind, span(&mut maps, 2));
                    depth += 1;
                }
                "C" if depth > 0 => {
                    b.close(span(&mut maps, 2));
                    depth -= 1;
                }
                _ => {}
            }
        }
        while depth > 0 {
            b.close(call_site);
            depth -= 1;
        }
        Ok(b.build())
    }

    fn eq_dyn(&self, other: &dyn ProcMacroExpander) -> bool {
        (other as &dyn std::any::Any)
            .downcast_ref::<Replay>()
            .is_some_and(|o| std::ptr::eq(self, o))
    }
}
