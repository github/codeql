//! Deserialization of the per-crate expansion captures written by the rustc driver.
use serde::Deserialize;
use std::collections::BTreeMap;

/// `[file, lo, hi, root]`: byte offsets into the original file text, `root` is 1 when the span
/// has a root syntax context (i.e. it was written in that file rather than produced by a macro).
pub type Sp = (usize, u32, u32, u8);

#[derive(Deserialize)]
pub struct Capture {
    #[serde(rename = "crate")]
    pub krate: String,
    pub types: Vec<String>,
    pub edition: String,
    pub cwd: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub cfg: Vec<(String, Option<String>)>,
    pub files: Vec<String>,
    pub local: Vec<usize>,
    /// Files loaded as modules (the crate root and out-of-line `mod`s), as opposed to e.g.
    /// `include!`d ones.
    #[serde(default)]
    pub mods: Vec<usize>,
    #[serde(default)]
    pub test: bool,
    pub expns: Vec<Expn>,
}

#[derive(Deserialize)]
pub struct Expn {
    pub id: u32,
    pub p: i64,
    pub mk: String,
    /// `macro`, `attribute` or `derive macro` (rustc's `MacroKind` description).
    pub kind: String,
    pub name: String,
    pub ed: String,
    pub call: Option<Sp>,
    pub def: Option<Sp>,
    #[serde(default)]
    pub toks: Option<serde_json::Value>,
    #[serde(default)]
    pub env: Option<(String, Option<String>)>,
    /// For foreign macros defined by other macros' expansions, the generating expansions,
    /// innermost first.
    #[serde(default)]
    pub r#gen: Vec<Gen>,
}

#[derive(Deserialize)]
pub struct Gen {
    pub name: String,
    pub ed: String,
    pub call: Option<Sp>,
    pub def: Option<Sp>,
}

impl Expn {
    pub fn last_segment(&self) -> &str {
        self.name.rsplit("::").next().unwrap_or(&self.name)
    }
    pub fn is_proc(&self) -> bool {
        self.mk.ends_with("-proc-macro")
    }
}

impl Capture {
    pub fn arg_after(&self, flag: &str) -> impl Iterator<Item = &str> {
        self.args
            .windows(2)
            .filter(move |w| w[0] == flag)
            .map(|w| w[1].as_str())
    }
    /// The crate root source file, as passed to rustc.
    pub fn root_file(&self) -> Option<std::path::PathBuf> {
        let root = self.args.iter().skip(1).find(|a| a.ends_with(".rs"))?;
        Some(std::path::Path::new(&self.cwd).join(root))
    }
    pub fn is_sysroot(&self) -> bool {
        self.env
            .get("CARGO_MANIFEST_DIR")
            .is_none_or(|d| d.contains("/lib/rustlib/src/rust/library/"))
    }
}
