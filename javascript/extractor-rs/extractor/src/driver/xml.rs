//! XML extraction (`LGTM_INDEX_XML_MODE=ALL` and XML file types).
//!
//! Port of `AutoBuild#extractXml`, which runs the CLI's XML extractor
//! (`codeql database index-files --language xml`) on the database being created. The in-process
//! XML extractor (deviation D3, task XML1) replaces this child process.

use std::path::Path;
use std::process::Command;

use super::autobuild::RunError;
use super::config::Config;
use super::java;

/// Runs the XML extractor for the configured extensions, if any, and waits for it. Its exit
/// status is ignored, as in Java.
pub fn extract_xml(config: &Config) -> Result<(), RunError> {
    if config.xml_extensions.is_empty() {
        return Ok(());
    }
    let mut args: Vec<String> = Vec::new();
    let program = match &config.codeql_dist {
        // The legacy odasa XML extractor.
        None => {
            args.extend(["index", "--xml", "--extensions"].map(str::to_owned));
            args.extend(config.xml_extensions.iter().cloned());
            "odasa".to_owned()
        }
        Some(dist) => {
            let command = if cfg!(windows) {
                "codeql.exe"
            } else {
                "codeql"
            };
            args.extend(
                [
                    "database",
                    "index-files",
                    "--language",
                    "xml",
                    "--size-limit",
                    "10m",
                ]
                .map(str::to_owned),
            );
            for extension in &config.xml_extensions {
                args.push("--include-extension".to_owned());
                args.push(extension.clone());
            }
            args.push("--".to_owned());
            // Java adds a `null` argument, and `ProcessBuilder#start` fails on it.
            let wip = config
                .wip_database
                .clone()
                .ok_or_else(|| RunError("java.lang.NullPointerException".to_owned()))?;
            args.push(wip);
            Path::new(dist).join(command).to_string_lossy().into_owned()
        }
    };
    // Port of `ProcessBuilder#start` (stdout and stderr are inherited) and `Process#waitFor`.
    let mut child = Command::new(&program).args(&args).spawn().map_err(|e| {
        RunError(format!(
            "java.io.IOException: Cannot run program \"{program}\": error={}, {}",
            e.raw_os_error().unwrap_or(0),
            java::os_error_text(&e)
        ))
    })?;
    let _ = child.wait();
    Ok(())
}
