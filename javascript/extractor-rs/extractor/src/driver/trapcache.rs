//! The TRAP cache: TRAP output of earlier extractions, keyed by the extracted text, its file type
//! and the extractor configuration.
//!
//! Port of `com.semmle.js.extractor.trapcache` (`ITrapCache`, `DefaultTrapCache`,
//! `CachingTrapWriter`). The cache holds the location-independent part of a file's TRAP (from
//! label `#20000` on); it is appended to the location-dependent prelude that is written afresh
//! each time.
//!
//! The cache files are zstd-compressed `.trap.zst` files in a namespace of their own
//! ([`CACHE_VERSION`]), so a cache shared with the Java extractor (gzip-compressed `.trap.gz`
//! files, deviation D2) is neither read nor trimmed.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use codeql_js_trap::{PathTransformer, TrapWriter};
use sha1::{Digest, Sha1};

use super::config::{ConfigError, Env};
use super::java;
use super::output::Output;

/// The version that keys the cache entries. Java uses `Main.EXTRACTOR_VERSION`; the Rust
/// extractor writes zstd and keys with its own configuration text, so it gets a namespace of its
/// own.
///
/// The configuration part of the key is [`ExtractorConfig::cache_key`], and the key does not cover
/// the extractor's code: bump this by hand whenever the TRAP produced for some input changes, so
/// that stale entries are not reused.
///
/// [`ExtractorConfig::cache_key`]: crate::extract::config::ExtractorConfig::cache_key
pub const CACHE_VERSION: &str = "rust-zstd-3/2026-12-02";

/// The extension of cache files.
const EXTENSION: &str = ".trap.zst";

/// A TRAP cache directory. Port of `DefaultTrapCache`.
#[derive(Debug)]
pub struct TrapCache {
    dir: PathBuf,
    writeable: bool,
    /// For the read-only externs cache of the distribution: whether a failed lookup has been
    /// reported (Java warns once).
    warn_on_miss: Option<AtomicBool>,
    tmp_counter: AtomicU64,
}

impl TrapCache {
    /// The cache configured by the `trap.cache.{dir,bound,write}` extractor options, or `None`
    /// (Java's `DummyTrapCache`). Port of `ITrapCache#fromExtractorOptions`.
    pub fn from_options(env: &Env) -> Result<Option<TrapCache>, ConfigError> {
        let option = |name: &str| {
            env.get_non_empty(&format!(
                "CODEQL_EXTRACTOR_JAVASCRIPT_OPTION_TRAP_CACHE_{name}"
            ))
        };
        let Some(dir) = option("DIR") else {
            return Ok(None);
        };
        let bound = match option("BOUND") {
            None => None,
            Some(bound) => Some(as_file_size(&bound).ok_or_else(|| {
                ConfigError::User(format!("Invalid TRAP cache size bound: {bound}"))
            })?),
        };
        let writeable = option("WRITE").is_none_or(|w| w.eq_ignore_ascii_case("TRUE"));
        TrapCache::new(&dir, bound, writeable)
            .map(Some)
            .map_err(ConfigError::Uncaught)
    }

    /// The read-only cache for the bundled externs that a distribution may ship in
    /// `<dist>/.cache/trap-cache/javascript`, or `None` after warning that there is none.
    ///
    /// Port of the externs cache set-up in `AutoBuild#extractExterns`.
    pub fn for_externs(dist: &Path, out: &dyn Output) -> Result<Option<TrapCache>, String> {
        let dir = dist.join(".cache").join("trap-cache").join("javascript");
        if !dir.is_dir() {
            out.err("No externs trap cache found");
            return Ok(None);
        }
        let mut cache = TrapCache::new(&dir.to_string_lossy(), None, false)?;
        cache.warn_on_miss = Some(AtomicBool::new(false));
        Ok(Some(cache))
    }

    /// Opens (creating) the cache directory `dir` and trims it to its size bounds: `bound` (a
    /// high water mark; the low water mark is 40% of it), or else the bounds in the directory's
    /// `size.bounds` file, if any. The error is the message of Java's `ResourceError`.
    pub fn new(dir: &str, bound: Option<u64>, writeable: bool) -> Result<TrapCache, String> {
        let path = PathBuf::from(codeql_js_trap::paths::java_file_path(dir));
        // Port of `DefaultTrapCache#initCache`; only creating the directory may fail.
        fs::create_dir_all(&path).map_err(|e| {
            java::nested_message(
                &format!("Could not initialize trap cache at {dir}"),
                "com.semmle.util.exception.ResourceError",
                Some(&java::nested_message(
                    &format!("Can't create {}", path.display()),
                    "java.io.IOException",
                    Some(&java::os_error_text(&e)),
                )),
            )
        })?;
        let cache = TrapCache {
            dir: path,
            writeable,
            warn_on_miss: None,
            tmp_counter: AtomicU64::new(0),
        };
        let bounds = match bound {
            Some(high) => Some((high * 2 / 5, high)),
            None => cache.read_size_bounds(),
        };
        if let Some((low, high)) = bounds {
            cache.trim(low, high);
        }
        Ok(cache)
    }

    /// Port of `DefaultTrapCache#readCacheSizeBounds`: `low[:high]` on the first line of
    /// `size.bounds`, in megabyte units.
    fn read_size_bounds(&self) -> Option<(u64, u64)> {
        let file = fs::File::open(self.dir.join("size.bounds")).ok()?;
        let mut first_line = String::new();
        BufReader::new(file).read_line(&mut first_line).ok()?;
        let first_line = first_line.trim_end_matches(['\n', '\r']);
        let sizes = java::split(first_line, ':');
        let low = as_file_size(sizes.first()?)?;
        let high = match sizes.get(1) {
            Some(high) => as_file_size(high)?,
            None => low,
        };
        (high >= low).then_some((low, high))
    }

    /// Deletes cache files if their total size exceeds `high`, keeping the first ones (in
    /// directory order) up to `low`. This is best effort: failures are ignored, so the cache may
    /// stay larger. Port of `DefaultTrapCache#trimCacheToSize`.
    fn trim(&self, low: u64, high: u64) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        let files: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.path())
            .filter(|p| java::file_name(p).ends_with(EXTENSION))
            .collect();
        let mut total = 0;
        let mut first_past_low = files.len();
        for (i, f) in files.iter().enumerate() {
            total += fs::metadata(f).map_or(0, |m| m.len());
            if first_past_low == files.len() && total > low {
                first_past_low = i;
            }
            if total > high {
                break;
            }
        }
        if total > high {
            for f in &files[first_past_low..] {
                let _ = fs::remove_file(f);
            }
        }
    }

    /// The cache file for `source` extracted as `file_type` with the configuration described by
    /// `config`, or `None` if the cache is read-only and has no such file.
    ///
    /// Port of `DefaultTrapCache#lookup` (and of the externs cache's warning on a miss).
    pub fn lookup(
        &self,
        source: &str,
        config: &str,
        file_type: &str,
        out: &dyn Output,
    ) -> Option<PathBuf> {
        let mut digest = Sha1::new();
        for part in [CACHE_VERSION, file_type, config, source] {
            digest.update((part.len() as u64).to_le_bytes());
            digest.update(part.as_bytes());
        }
        let hex = digest.finalize().iter().fold(String::new(), |mut hex, b| {
            use std::fmt::Write as _;
            let _ = write!(hex, "{b:02x}");
            hex
        });
        let file = self.dir.join(format!("{hex}{EXTENSION}"));
        if !self.writeable && !file.exists() {
            if let Some(warned) = &self.warn_on_miss
                && !warned.swap(true, Ordering::Relaxed)
            {
                out.err("Trap cache lookup for externs failed.");
            }
            return None;
        }
        Some(file)
    }

    /// A writer for a new cache entry for `cache_file` whose contents are also appended to
    /// `result_file` when it is committed. Port of `CachingTrapWriter`.
    pub fn writer(
        &self,
        cache_file: &Path,
        result_file: &Path,
        paths: Arc<PathTransformer>,
    ) -> std::io::Result<CachingTrapWriter> {
        let n = self.tmp_counter.fetch_add(1, Ordering::Relaxed);
        // Not named `*.trap.zst`, so that trimming never counts or deletes unfinished entries.
        let tmp_file = cache_file.with_file_name(format!(
            "{}.{}-{n}.tmp",
            java::file_name(cache_file),
            std::process::id()
        ));
        let writer = TrapWriter::create(&tmp_file, paths)?;
        Ok(CachingTrapWriter {
            writer,
            entry: PendingEntry {
                tmp_file,
                cache_file: cache_file.to_owned(),
                result_file: result_file.to_owned(),
            },
        })
    }
}

/// Port of `DefaultTrapCache#asFileSize`: a size in megabyte units, in bytes.
fn as_file_size(s: &str) -> Option<u64> {
    let mb = java::parse_megabytes(s)?;
    u64::try_from(mb).ok().map(|mb| mb * 1024 * 1024)
}

/// A TRAP writer for a new cache entry.
///
/// The tuples go to a temporary file, which is appended to the result TRAP file and then
/// atomically moved over the cache file when extraction succeeds. If the writer is dropped
/// without being committed (a failed or panicking extraction), the temporary file is deleted and
/// neither the cache nor the result file is updated.
///
/// Port of `CachingTrapWriter`.
pub struct CachingTrapWriter {
    // Dropped before `entry`, which deletes the file the writer has closed.
    pub writer: TrapWriter,
    entry: PendingEntry,
}

/// The files of a cache entry being written; deletes the temporary file when dropped.
struct PendingEntry {
    tmp_file: PathBuf,
    cache_file: PathBuf,
    result_file: PathBuf,
}

impl Drop for PendingEntry {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.tmp_file);
    }
}

impl CachingTrapWriter {
    /// Completes the entry: appends it to the result file and, if `cache`, moves it into the
    /// cache. A failure to write the entry is returned; failures to append or move are ignored,
    /// as in Java.
    pub fn commit(self, cache: bool) -> std::io::Result<()> {
        let CachingTrapWriter { writer, entry } = self;
        let result = writer.finish();
        // Appended first, in case the move fails: a failed move is better than a corrupt cache.
        if result.is_ok()
            && codeql_js_trap::output::append_file(&entry.tmp_file, &entry.result_file).is_ok()
            && cache
        {
            let _ = fs::rename(&entry.tmp_file, &entry.cache_file);
        }
        result.map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::output::CapturedOutput;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("codeql-js-trapcache-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn keys_depend_on_all_inputs() {
        let dir = temp_dir("keys");
        let cache = TrapCache::new(&dir.to_string_lossy(), None, true).unwrap();
        let out = CapturedOutput::default();
        let a = cache.lookup("x", "c", "javascript", &out).unwrap();
        assert_eq!(a, cache.lookup("x", "c", "javascript", &out).unwrap());
        assert_ne!(a, cache.lookup("y", "c", "javascript", &out).unwrap());
        assert_ne!(a, cache.lookup("x", "d", "javascript", &out).unwrap());
        assert_ne!(a, cache.lookup("x", "c", "json", &out).unwrap());
        // Length prefixes keep the parts apart.
        assert_ne!(
            cache.lookup("ab", "", "t", &out),
            cache.lookup("b", "a", "t", &out)
        );
        assert!(java::file_name(&a).ends_with(".trap.zst"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn read_only_caches_only_return_existing_files() {
        let dist = temp_dir("externs");
        let out = CapturedOutput::default();
        assert!(TrapCache::for_externs(&dist, &out).unwrap().is_none());
        assert_eq!(out.lines(), ["err: No externs trap cache found"]);
        fs::create_dir_all(dist.join(".cache/trap-cache/javascript")).unwrap();
        let out = CapturedOutput::default();
        let cache = TrapCache::for_externs(&dist, &out).unwrap().unwrap();
        assert!(cache.lookup("x", "c", "javascript", &out).is_none());
        assert!(cache.lookup("y", "c", "javascript", &out).is_none());
        assert_eq!(out.lines(), ["err: Trap cache lookup for externs failed."]);
        fs::remove_dir_all(&dist).unwrap();
    }

    #[test]
    fn trims_to_the_size_bounds() {
        let dir = temp_dir("trim");
        for i in 0..10 {
            fs::write(dir.join(format!("{i}.trap.zst")), vec![0; 1 << 20]).unwrap();
        }
        fs::write(dir.join("other.trap.gz"), vec![0; 5 << 20]).unwrap();
        // Within the bounds: nothing is deleted.
        fs::write(dir.join("size.bounds"), "5:10\nignored").unwrap();
        TrapCache::new(&dir.to_string_lossy(), None, true).unwrap();
        let count = |dir: &Path| {
            fs::read_dir(dir)
                .unwrap()
                .filter(|e| java::file_name(&e.as_ref().unwrap().path()).ends_with(EXTENSION))
                .count()
        };
        assert_eq!(count(&dir), 10);
        // Beyond the high water mark: trimmed to the low water mark.
        fs::write(dir.join("size.bounds"), "3:9").unwrap();
        TrapCache::new(&dir.to_string_lossy(), None, true).unwrap();
        assert_eq!(count(&dir), 3);
        // An explicit bound: the low water mark is 40% of it.
        TrapCache::new(&dir.to_string_lossy(), Some(2 << 20), true).unwrap();
        assert_eq!(count(&dir), 0);
        assert!(dir.join("other.trap.gz").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn options() {
        let env = |vars: &[(&str, &str)]| {
            Env::from_map(
                vars.iter()
                    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                    .collect(),
            )
        };
        assert!(TrapCache::from_options(&env(&[])).unwrap().is_none());
        let dir = temp_dir("options");
        let d = dir.to_string_lossy();
        let cache = TrapCache::from_options(&env(&[
            ("CODEQL_EXTRACTOR_JAVASCRIPT_OPTION_TRAP_CACHE_DIR", &d),
            (
                "CODEQL_EXTRACTOR_JAVASCRIPT_OPTION_TRAP_CACHE_WRITE",
                "false",
            ),
        ]))
        .unwrap()
        .unwrap();
        assert!(!cache.writeable);
        assert_eq!(
            TrapCache::from_options(&env(&[
                ("CODEQL_EXTRACTOR_JAVASCRIPT_OPTION_TRAP_CACHE_DIR", &d),
                (
                    "CODEQL_EXTRACTOR_JAVASCRIPT_OPTION_TRAP_CACHE_BOUND",
                    "lots"
                ),
            ]))
            .unwrap_err(),
            ConfigError::User("Invalid TRAP cache size bound: lots".to_owned())
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn caching_writers_commit_or_discard() {
        let dir = temp_dir("writer");
        let cache = TrapCache::new(&dir.to_string_lossy(), None, true).unwrap();
        let out = CapturedOutput::default();
        let paths = Arc::new(PathTransformer::default());
        let result = dir.join("result.trap.zst");
        let entry = cache.lookup("x", "c", "javascript", &out).unwrap();
        let mut w = cache.writer(&entry, &result, Arc::clone(&paths)).unwrap();
        w.writer.write_comment("discarded");
        drop(w);
        assert!(!entry.exists() && !result.exists());
        let mut w = cache.writer(&entry, &result, Arc::clone(&paths)).unwrap();
        w.writer.write_comment("not cached");
        w.commit(false).unwrap();
        assert!(!entry.exists() && result.exists());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let mut w = cache.writer(&entry, &result, paths).unwrap();
        w.writer.write_comment("kept");
        w.commit(true).unwrap();
        assert!(entry.exists() && result.exists());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_dir_all(&dir).unwrap();
    }
}
