//! Which files a database extraction extracts, on small source trees.
//!
//! Port of the Java extractor's `com.semmle.js.extractor.test.AutoBuildTests`: each test creates
//! files that are or are not expected to be extracted, sets the extraction variables, and compares
//! the files the driver plans to extract (with the type of files whose type is set by
//! `LGTM_INDEX_FILETYPES`), the bundled externs, and the files the XML phase would extract.

mod common;

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use codeql_js_extractor::driver::autobuild::AutoBuild;
use codeql_js_extractor::driver::config::{ConfigError, Env, Setup};
use codeql_js_extractor::driver::filetype::FileType;
use codeql_js_extractor::driver::output::CapturedOutput;
use codeql_js_trap::paths::{java_file_path, real_path};

struct Test {
    _dirs: Vec<tempfile::TempDir>,
    dist: PathBuf,
    src: PathBuf,
    expected: BTreeSet<String>,
    env: HashMap<String, String>,
}

impl Test {
    /// An empty source directory and a distribution with a few externs. Port of
    /// `AutoBuildTests#setup`.
    fn new() -> Test {
        let dist_dir = tempfile::tempdir().unwrap();
        let src_dir = tempfile::tempdir().unwrap();
        let dist = real_path(dist_dir.path()).unwrap();
        let src = real_path(src_dir.path()).unwrap();
        let scratch = dist.join("scratch");
        fs::create_dir_all(&scratch).unwrap();
        let env = [
            ("SEMMLE_DIST", &dist),
            ("LGTM_SRC", &src),
            ("CODEQL_EXTRACTOR_JAVASCRIPT_SCRATCH_DIR", &scratch),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_string_lossy().into_owned()))
        .collect();
        let mut test = Test {
            _dirs: vec![dist_dir, src_dir],
            dist: dist.clone(),
            src,
            expected: BTreeSet::new(),
            env,
        };
        let externs = dist.join("tools/data/externs");
        test.add(true, &externs, "a.js");
        test.add(false, &externs, "a.html");
        test.add(true, &externs, "sub/b.js");
        test.add(false, &externs, "sub/b.json");
        test
    }

    fn set(&mut self, name: &str, value: &str) {
        self.env.insert(name.to_owned(), value.to_owned());
    }

    /// Creates the file `path` under `root`, which is (`extracted`) or is not expected to be
    /// extracted.
    fn add(&mut self, extracted: bool, root: &Path, path: &str) -> PathBuf {
        self.add_typed(extracted, None, root, path)
    }

    /// Like [`Test::add`], for a file expected to be extracted as `file_type`, set by
    /// `LGTM_INDEX_FILETYPES`.
    fn add_typed(
        &mut self,
        extracted: bool,
        file_type: Option<FileType>,
        root: &Path,
        path: &str,
    ) -> PathBuf {
        // The native path, as the driver reports it.
        let file = PathBuf::from(java_file_path(&root.join(path).to_string_lossy()));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "").unwrap();
        if extracted {
            let suffix = file_type.map_or_else(String::new, |t| format!(":{t}"));
            self.expected.insert(format!("{}{suffix}", file.display()));
        }
        file
    }

    fn src_file(&mut self, extracted: bool, path: &str) -> PathBuf {
        let src = self.src.clone();
        self.add(extracted, &src, path)
    }

    /// The files the driver would extract. Port of `AutoBuildTests#runTest`, which saw code.
    fn actual(&self) -> Result<BTreeSet<String>, ConfigError> {
        let out = CapturedOutput::default();
        let autobuild = AutoBuild::new(&Env::from_map(self.env.clone()), &out, Setup::Discover)?;
        let plan = autobuild.plan().unwrap();
        let externs = autobuild.externs().unwrap();
        let mut actual = BTreeSet::new();
        for file in (plan.html.iter())
            .chain(&plan.typescript)
            .chain(&plan.rest)
            .chain(&externs)
        {
            let mut name = file.path.display().to_string();
            // Types set by `LGTM_INDEX_FILETYPES` differ from those the file name and header give.
            if file.file_type != FileType::for_file(&file.path, true)
                && let Some(t) = file.file_type
            {
                let _ = write!(name, ":{t}");
            }
            actual.insert(name);
        }
        // The XML phase extracts the files with the XML extensions.
        let xml = &autobuild.config.xml_extensions;
        for file in common::files(&self.src, false) {
            let name = file.file_name().unwrap().to_string_lossy();
            if let Some((_, ext)) = name.rsplit_once('.')
                && xml.iter().any(|x| x == ext)
            {
                actual.insert(file.display().to_string());
            }
        }
        Ok(actual)
    }

    fn run(&self) {
        assert_eq!(self.actual().unwrap(), self.expected);
    }

    /// Creates the symbolic link `link` to `target` and runs the test.
    #[cfg(unix)]
    fn symlink_and_run(&self, link: &Path, target: &Path) {
        std::os::unix::fs::symlink(target, link).unwrap();
        self.run();
    }
}

#[test]
fn basic_test() {
    let mut t = Test::new();
    t.src_file(false, "tst.js");
    t.src_file(true, "tst.ts");
    t.src_file(true, "tst.html");
    t.src_file(true, "tst.xsjs");
    t.src_file(true, "tst.xsjslib");
    t.src_file(false, "tst.json");
    t.src_file(true, "package.json");
    t.src_file(true, ".eslintrc.yml");
    t.src_file(true, "vendor/leftpad/index.js");
    t.run();
}

#[test]
fn typescript() {
    let mut t = Test::new();
    t.src_file(true, "tst.ts");
    t.src_file(true, "tst.tsx");
    t.run();
}

#[test]
fn skip_js_files_derived_from_typescript_files() {
    let mut t = Test::new();
    t.src_file(true, "foo.ts");
    t.src_file(true, "bar.tsx");
    for derived in [
        "foo.js", "bar.jsx", "foo.cjs", "foo.mjs", "bar.cjsx", "bar.mjsx",
    ] {
        t.src_file(false, derived);
    }
    t.src_file(true, "normal.js");
    t.run();
}

/// Java's `Path#equals` ignores case on Windows only.
#[test]
fn skip_js_files_derived_from_typescript_files_differing_in_case() {
    let mut t = Test::new();
    t.src_file(true, "foo.ts");
    t.src_file(cfg!(not(windows)), "Foo.js");
    t.run();
}

fn tsconfig_out_dir(mut t: Test, out_dir: &str, extracted: bool) {
    let config = t.src_file(true, "tsconfig.json");
    fs::write(
        config,
        format!("{{\"compilerOptions\":{{\"outDir\":\"{out_dir}\"}}}}"),
    )
    .unwrap();
    t.src_file(true, "src/app.ts");
    t.src_file(true, "main.js");
    t.src_file(extracted, "dist/generated.js");
    t.src_file(extracted, "dist/sub/x.js");
    t.run();
}

#[test]
fn skip_files_in_tsconfig_out_dir() {
    tsconfig_out_dir(Test::new(), "dist", false);
}

/// Java's `Path#startsWith` ignores case on Windows only.
#[test]
fn skip_files_in_tsconfig_out_dir_differing_in_case() {
    tsconfig_out_dir(Test::new(), "Dist", cfg!(not(windows)));
}

/// Java uppercases each UTF-16 unit, so the long s `ſ` matches `s` (and `S`).
#[test]
fn skip_files_in_tsconfig_out_dir_differing_in_case_per_unit() {
    tsconfig_out_dir(Test::new(), "diſt", cfg!(not(windows)));
}

/// But `Path#startsWith` compares names with `String#equalsIgnoreCase`, so the Kelvin sign matches
/// `k` (which the uppercase key alone does not).
#[test]
fn skip_files_in_tsconfig_out_dir_differing_in_case_by_kelvin_sign() {
    let mut t = Test::new();
    let config = t.src_file(true, "tsconfig.json");
    fs::write(config, "{\"compilerOptions\":{\"outDir\":\"\u{212A}\"}}").unwrap();
    t.src_file(cfg!(not(windows)), "k/generated.js");
    t.run();
}

/// But `Path#relativize` compares names with `equals`, so an `outDir` naming a source root `k`
/// with the Kelvin sign is not inside it, and excludes nothing.
#[test]
fn tsconfig_out_dir_naming_the_source_root_with_kelvin_sign_is_not_inside_it() {
    let mut t = Test::new();
    t.src = t.src.join("k");
    let src = t.src.to_string_lossy().into_owned();
    t.set("LGTM_SRC", &src);
    let out_dir = t.src.with_file_name("\u{212A}");
    let config = t.src_file(true, "tsconfig.json");
    let json = serde_json::json!({ "compilerOptions": { "outDir": out_dir } });
    fs::write(config, json.to_string()).unwrap();
    t.src_file(true, "a.js");
    t.run();
}

#[test]
fn skip_files_in_absolute_tsconfig_out_dir_differing_in_case() {
    let t = Test::new();
    let out_dir = t.src.join("dist").to_string_lossy().to_uppercase();
    tsconfig_out_dir(t, &out_dir.replace('\\', "/"), cfg!(not(windows)));
}

#[test]
fn skip_files_in_tsconfig_out_dir_pointing_to_parent() {
    tsconfig_out_dir(Test::new(), "..", true);
}

#[test]
fn skip_files_in_tsconfig_out_dir_pointing_to_source_root() {
    tsconfig_out_dir(Test::new(), ".", true);
}

#[test]
fn skip_files_in_tsconfig_out_dir_with_relative_path() {
    tsconfig_out_dir(Test::new(), "somedir/..", true);
}

/// `tsconfig.json` files are decoded like Java's `WholeIO`: the byte order mark is skipped, and the
/// encoded surrogate is one U+FFFD.
#[test]
fn skip_files_in_tsconfig_out_dir_decoded_like_java() {
    let mut t = Test::new();
    let config = t.src_file(true, "tsconfig.json");
    let json = b"\xEF\xBB\xBF{\"compilerOptions\":{\"outDir\":\"dist\xED\xA0\x80\"}}";
    fs::write(config, json).unwrap();
    t.src_file(false, "dist\u{FFFD}/generated.js");
    t.run();
}

/// A test with `tst.js` (extracted) and `vendor/leftpad/index.js` (not extracted).
fn vendor_excluded(var: &str, value: &str) {
    let mut t = Test::new();
    t.set(var, value);
    t.src_file(true, "tst.js");
    t.src_file(false, "vendor/leftpad/index.js");
    t.run();
}

#[test]
fn include_file() {
    vendor_excluded("LGTM_INDEX_INCLUDE", "tst.js");
}

#[test]
fn exclude_file() {
    vendor_excluded("LGTM_INDEX_EXCLUDE", "vendor/leftpad/index.js");
}

#[test]
fn exclude_folder_by_pattern() {
    vendor_excluded("LGTM_INDEX_FILTERS", "exclude:**/vendor");
}

#[test]
fn exclude_folder_by_pattern2() {
    let mut t = Test::new();
    t.set("LGTM_INDEX_FILTERS", "exclude:*/**/vendor");
    t.src_file(true, "tst.js");
    t.src_file(true, "vendor/dep/index.js");
    t.src_file(false, "vendor/dep/vendor/depdep/index.js");
    t.run();
}

#[test]
fn exclude_folder_by_pattern3() {
    vendor_excluded("LGTM_INDEX_FILTERS", "exclude:**/vendor\n");
}

#[test]
fn exclude_folder_by_patterns() {
    vendor_excluded("LGTM_INDEX_FILTERS", "exclude:foo\nexclude:**/vendor");
}

#[test]
fn exclude_folder_by_name() {
    vendor_excluded("LGTM_INDEX_EXCLUDE", "vendor");
}

#[test]
fn exclude_folder_by_name2() {
    vendor_excluded("LGTM_INDEX_EXCLUDE", "vendor\n");
}

#[test]
fn exclude_folder_by_name3() {
    vendor_excluded("LGTM_INDEX_EXCLUDE", "./vendor\n");
}

#[test]
fn exclude_by_extension() {
    let mut t = Test::new();
    t.set("LGTM_INDEX_FILTERS", "exclude:**/*.js");
    t.src_file(false, "tst.js");
    t.src_file(true, "tst.html");
    t.src_file(false, "vendor/leftpad/index.js");
    t.src_file(true, "vendor/leftpad/index.html");
    t.run();
}

#[test]
fn include_by_extension() {
    let mut t = Test::new();
    t.set("LGTM_INDEX_FILTERS", "include:**/*.json");
    t.src_file(true, "tst.js");
    t.src_file(true, "tst.json");
    t.src_file(true, "vendor/leftpad/tst.json");
    t.run();
}

#[test]
fn include_by_extension_in_root_only() {
    let mut t = Test::new();
    t.set("LGTM_INDEX_FILTERS", "include:*.json");
    t.src_file(true, "tst.js");
    t.src_file(true, "tst.json");
    t.src_file(false, "vendor/leftpad/tst.json");
    t.run();
}

#[test]
fn include_and_exclude() {
    let mut t = Test::new();
    t.set("LGTM_INDEX_FILTERS", "include:**/*.json\nexclude:**/vendor");
    t.src_file(true, "tst.js");
    t.src_file(true, "tst.json");
    t.src_file(false, "vendor/leftpad/tst.json");
    t.run();
}

/// Writes `repositoryFolders.csv` with `lines` and points `LGTM_REPOSITORY_FOLDERS_CSV` at it.
fn repository_folders(t: &mut Test, lines: &[String]) {
    let csv = t.dist.join("repositoryFolders.csv");
    let mut text = String::from("classification,path\n");
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    fs::write(&csv, text).unwrap();
    t.set("LGTM_REPOSITORY_FOLDERS_CSV", &csv.to_string_lossy());
}

/// On Windows, Java drops the `/` before a drive letter after decoding the URI.
#[cfg(windows)]
#[test]
fn exclude_by_classification_windows_file_uris() {
    let mut t = Test::new();
    let src = t.src.to_string_lossy().replace('\\', "/");
    repository_folders(
        &mut t,
        &[
            format!("external,file:///{src}/a%20b"),
            format!("external,file:///{}/c", src.to_lowercase()),
            format!("external,file:///{}/d", src.replacen(':', "%3A", 1)),
        ],
    );
    t.src_file(true, "tst.js");
    for dir in ["a b", "c", "d"] {
        t.src_file(false, &format!("{dir}/tst.js"));
    }
    t.run();
}

#[test]
fn exclude_by_classification() {
    let mut t = Test::new();
    let src = t.src.clone();
    repository_folders(
        &mut t,
        &[
            format!("thirdparty,{}", src.join("vendor").display()),
            // Java `Path#toUri` (`file:///C:/...` on Windows).
            format!(
                "external,file:///{}",
                (src.join("foo/bar").to_string_lossy().replace('\\', "/")).trim_start_matches('/')
            ),
            format!("metadata,{}", src.join(".git").display()),
        ],
    );
    t.src_file(true, "tst.js");
    t.src_file(false, "foo/bar/tst.js");
    t.src_file(false, ".git/tst.js");
    t.src_file(true, "vendor/leftpad/tst.js");
    t.run();
}

#[test]
fn exclude_include_nested() {
    let mut t = Test::new();
    t.set("LGTM_INDEX_INCLUDE", ".\ntest/util");
    t.set("LGTM_INDEX_EXCLUDE", "test\ntest/util/test");
    t.src_file(true, "index.js");
    t.src_file(false, "test/tst.js");
    t.src_file(false, "test/subtest/tst.js");
    t.src_file(true, "test/util/util.js");
    t.src_file(false, "test/util/test/utiltst.js");
    t.run();
}

#[test]
fn include_implicitly_excluded() {
    let mut t = Test::new();
    let src = t.src.clone();
    repository_folders(
        &mut t,
        &[
            format!("thirdparty,{}", src.join("vendor").display()),
            format!("external,{}", src.join("foo/bar").display()),
            format!("metadata,{}", src.join(".git").display()),
        ],
    );
    t.set("LGTM_INDEX_INCLUDE", ".\nfoo/bar");
    t.src_file(true, "tst.js");
    t.src_file(true, "foo/bar/tst.js");
    t.src_file(false, ".git/tst.js");
    t.src_file(true, "vendor/leftpad/tst.js");
    t.run();
}

#[cfg(unix)]
#[test]
fn symlink_file() {
    let mut t = Test::new();
    let tst = t.src_file(true, "tst.js");
    t.symlink_and_run(&t.src.join("tst_link.js"), &tst);
}

#[cfg(unix)]
#[test]
fn symlink_dir() {
    let mut t = Test::new();
    let folder = tempfile::tempdir().unwrap();
    t.add(false, folder.path(), "tst.js");
    t.symlink_and_run(&t.src.join("test"), folder.path());
}

#[cfg(unix)]
#[test]
fn dead_symlink_file() {
    let t = Test::new();
    t.symlink_and_run(
        &t.src.join("tst_link.js"),
        Path::new("i/do/not/exist/tst.js"),
    );
}

#[cfg(unix)]
#[test]
fn dead_symlink_dir() {
    let t = Test::new();
    t.symlink_and_run(&t.src.join("test"), Path::new("i/do/not/exist"));
}

/// `LGTM_SRC` is canonical, but `repositoryFolders.csv` names it through a link.
#[cfg(unix)]
#[test]
fn exclude_by_classification_symlink() {
    let mut t = Test::new();
    let folder = tempfile::tempdir().unwrap();
    let link = folder.path().join("src");
    repository_folders(
        &mut t,
        &[format!("external,{}", link.join("foo").display())],
    );
    t.src_file(false, "foo/tst.js");
    let src = t.src.clone();
    t.symlink_and_run(&link, &src);
}

#[test]
fn exclude_by_classification_bad_path() {
    let mut t = Test::new();
    repository_folders(&mut t, &["external,no-such-path".to_owned()]);
    t.src_file(true, "tst.js");
    t.run();
}

#[test]
fn hidden_folders() {
    let mut t = Test::new();
    t.src_file(false, ".DS_Store/tst.js");
    common::hide(&t.src.join(".DS_Store"));
    t.run();
}

#[test]
fn hidden_files() {
    let mut t = Test::new();
    let file = t.src_file(true, ".eslintrc.json");
    common::hide(&file);
    t.run();
}

#[test]
fn include_non_existent_file() {
    let mut t = Test::new();
    t.set("LGTM_INDEX_INCLUDE", "tst.js");
    t.src_file(false, "vendor/leftpad/index.js");
    t.run();
}

#[test]
fn exclude_non_existent_file() {
    let mut t = Test::new();
    t.set("LGTM_INDEX_EXCLUDE", "vendor/leftpad/index.js");
    t.src_file(true, "tst.js");
    t.run();
}

fn minified(filters: Option<&str>) {
    let mut t = Test::new();
    if let Some(filters) = filters {
        t.set("LGTM_INDEX_FILTERS", filters);
    }
    t.src_file(true, "admin.js");
    t.src_file(filters.is_some(), "jquery.min.js");
    t.src_file(filters.is_some(), "lib/lodash-min.js");
    t.src_file(true, "compute_min.js");
    t.run();
}

#[test]
fn minified_files_are_excluded() {
    minified(None);
}

#[test]
fn minified_files_can_be_re_included() {
    minified(Some("include:**/*.min.js\ninclude:**/*-min.js"));
}

fn dependency_folder(folder: &str, filters: Option<&str>) {
    let mut t = Test::new();
    if let Some(filters) = filters {
        t.set("LGTM_INDEX_FILTERS", filters);
    }
    t.src_file(true, "index.js");
    t.src_file(filters.is_some(), &format!("{folder}/dep/main.js"));
    t.src_file(
        filters.is_some(),
        &format!("{folder}/dep/{folder}/leftpad/index.js"),
    );
    t.run();
}

#[test]
fn node_modules_are_excluded() {
    dependency_folder("node_modules", None);
}

#[test]
fn node_modules_can_be_reincluded() {
    dependency_folder("node_modules", Some("include:**/node_modules"));
}

#[test]
fn bower_components_are_excluded() {
    dependency_folder("bower_components", None);
}

#[test]
fn bower_components_can_be_reincluded() {
    dependency_folder("bower_components", Some("include:**/bower_components"));
}

#[test]
fn custom_extensions() {
    let mut t = Test::new();
    t.set("LGTM_INDEX_FILETYPES", ".jsm:js\n.soy:html");
    let src = t.src.clone();
    t.add_typed(true, Some(FileType::Js), &src, "tst.jsm");
    t.src_file(false, "tstjsm");
    t.add_typed(true, Some(FileType::Html), &src, "tst.soy");
    t.src_file(true, "tst.html");
    t.src_file(true, "tst.js");
    t.run();
}

#[test]
fn override_extension() {
    let mut t = Test::new();
    t.set("LGTM_INDEX_FILETYPES", ".js:typescript");
    let src = t.src.clone();
    t.add_typed(true, Some(FileType::TypeScript), &src, "tst.js");
    t.run();
}

#[test]
fn invalid_file_type() {
    let mut t = Test::new();
    t.set("LGTM_INDEX_FILETYPES", ".jsm:javascript");
    assert_eq!(
        t.actual().unwrap_err(),
        ConfigError::User("Invalid file type 'JAVASCRIPT'.".to_owned())
    );
}

#[test]
fn include_yaml() {
    let mut t = Test::new();
    t.src_file(true, "tst.yaml");
    t.src_file(true, "tst.yml");
    t.src_file(true, "tst.raml");
    t.run();
}

fn xml(mode: Option<&str>, file_types: Option<&str>, xml: bool, qhelp: bool) {
    let mut t = Test::new();
    if let Some(mode) = mode {
        t.set("LGTM_INDEX_XML_MODE", mode);
    }
    if let Some(file_types) = file_types {
        t.set("LGTM_INDEX_FILETYPES", file_types);
    }
    t.src_file(xml, "tst.xml");
    t.src_file(qhelp, "tst.qhelp");
    t.run();
}

#[test]
fn dont_include_xml_by_default() {
    xml(None, None, false, false);
}

#[test]
fn include_xml() {
    xml(Some("all"), None, true, false);
}

#[test]
fn qhelp_as_xml() {
    xml(None, Some(".qhelp:xml"), false, true);
}

#[test]
fn qhelp_as_xml_and_all_xml() {
    xml(Some("all"), Some(".qhelp:xml"), true, true);
}

#[test]
fn skip_codeql_databases() {
    let mut t = Test::new();
    t.src_file(true, "tst.js");
    t.src_file(false, "db/codeql-database.yml");
    t.src_file(false, "db/foo.js");
    t.run();
}

#[test]
fn hidden_github_folders_are_included() {
    let mut t = Test::new();
    t.src_file(true, ".github/workflows/test.yml");
    common::hide(&t.src.join(".github"));
    t.run();
}

#[test]
fn hidden_github_folders_can_be_excluded() {
    let mut t = Test::new();
    t.set("LGTM_INDEX_FILTERS", "exclude:**/.github");
    t.src_file(false, ".github/workflows/test.yml");
    t.run();
}
