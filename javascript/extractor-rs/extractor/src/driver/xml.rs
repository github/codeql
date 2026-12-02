//! XML extraction (`LGTM_INDEX_XML_MODE=ALL` and XML file types).
//!
//! Port of `AutoBuild#extractXml`. With a CLI (`CODEQL_DIST`), Java ran its XML extractor
//! (`codeql database index-files --language xml`) on the database being created; the files are
//! extracted in-process instead ([`crate::markup::xml`], deviation D3). Without a CLI, the legacy
//! `odasa index --xml` is run, as in Java. Either way the include and exclude paths and filters do
//! not apply, which Java documented as a bug to fix eventually.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use codeql_js_trap::PathTransformer;
use codeql_js_trap::diagnostics::log_timestamp;

use super::autobuild::RunError;
use super::config::Config;
use super::java;
use super::output::Output;
use crate::markup::xml::{self, XmlLog, XmlOutput};

/// Extracts the files with the configured XML extensions, if any. As in Java, a failure of the
/// XML extraction does not fail the database extraction.
pub fn extract_xml(config: &Config, out: &dyn Output) -> Result<(), RunError> {
    if config.xml_extensions.is_empty() {
        return Ok(());
    }
    if config.codeql_dist.is_some() {
        // Java adds a `null` argument, and `ProcessBuilder#start` fails on it.
        let wip = config
            .wip_database
            .as_deref()
            .ok_or_else(|| RunError("java.lang.NullPointerException".to_owned()))?;
        index_files(config, Path::new(wip), out);
        return Ok(());
    }
    // The legacy odasa XML extractor.
    let program = "odasa";
    let mut args: Vec<String> = ["index", "--xml", "--extensions"].map(str::to_owned).into();
    args.extend(config.xml_extensions.iter().cloned());
    // Port of `ProcessBuilder#start` (stdout and stderr are inherited) and `Process#waitFor`.
    let mut child = Command::new(program).args(&args).spawn().map_err(|e| {
        RunError(format!(
            "java.io.IOException: Cannot run program \"{program}\": error={}, {}",
            e.raw_os_error().unwrap_or(0),
            java::os_error_text(&e)
        ))
    })?;
    let _ = child.wait();
    Ok(())
}

/// In-process `codeql database index-files --language xml --size-limit 10m --include-extension
/// <ext>... -- <database>`, with the console output that child process printed: the XML
/// extractor's lines as `[build-stdout]`, and fatal errors on standard error. Logback's
/// duplicates of the extractor's lines and the CLI's progress messages are not reproduced.
fn index_files(config: &Config, database: &Path, out: &dyn Output) {
    let database = std::path::absolute(database).unwrap_or_else(|_| database.to_owned());
    if !database.exists() {
        out.err(&format!(
            "A fatal error occurred: Database root {} does not exist.",
            database.display()
        ));
        return;
    }
    let Some(source_root) = xml::database_source_root(&database) else {
        out.err(&format!(
            "A fatal error occurred: {} is not a recognized CodeQL database.",
            database.display()
        ));
        return;
    };
    // The CLI creates the XML extractor's diagnostic directory, which stays empty.
    let _ = std::fs::create_dir_all(database.join("diagnostic/extractors/xml"));
    let (Some((trap_dir, source_archive_dir)), Ok(paths)) =
        (xml::env_output_dirs(), PathTransformer::from_env())
    else {
        return;
    };
    let output = XmlOutput {
        trap_dir,
        source_archive_dir,
        paths: Arc::new(paths),
    };
    let mut log = |line: XmlLog| match line {
        XmlLog::Fatal(message) => out.err(&message),
        line => {
            let time = log_timestamp();
            for line in line.format(&format!("[{time}] ")).lines() {
                out.out(&format!("[{time}] [build-stdout] {line}"));
            }
        }
    };
    // The Java extractor ran this as a separate process and ignored its exit status, so an
    // internal error here must not end the database extraction either. A panic while extracting
    // a file is handled there (removing its partial TRAP); this catches the rest.
    let indexed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        xml::index_files(&source_root, &config.xml_extensions, &output, &mut log);
    }));
    if let Err(payload) = indexed {
        out.err(&format!(
            "Exception in thread \"main\" {}",
            super::runner::panic_message(payload.as_ref())
        ));
    }
}
