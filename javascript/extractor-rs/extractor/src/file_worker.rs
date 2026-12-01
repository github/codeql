//! The `file-worker` mode of the extractor binary: extracts whole files on behalf of the Java
//! extractor (`com.semmle.js.extractor.RustFileWorker`), which still discovers and schedules them.
//!
//! The protocol is one JSON object per line in each direction. A request
//! `{"file": <absolute path>, "fileType": <FileType#toString>, "defaultEncoding": <charset>}` is
//! answered once the file's TRAP and source archive entry are complete, with one of
//! - `{"status": "ok", "linesOfCode": n, "linesOfComments": m}`,
//! - `{"status": "unsupported"}`: nothing was written, and Java extracts the file itself,
//! - `{"status": "error", "message": <Java Throwable#toString>}`: the extraction must fail like
//!   the Java extractor does on that exception.
//!
//! Output locations and the path transformer come from the environment, as for the Java
//! extractor.

use crate::file_extractor::{self, FileType, Outcome};
use codeql_js_trap::{Compression, ExtractorOutputConfig, PathTransformer};
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    file: String,
    file_type: String,
    default_encoding: String,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
enum Response {
    #[serde(rename_all = "camelCase")]
    Ok {
        lines_of_code: i32,
        lines_of_comments: i32,
    },
    Unsupported,
    Error {
        message: String,
    },
}

/// Answers requests from `input` on `output` until `input` ends.
pub fn serve(input: impl BufRead, mut output: impl Write) -> Result<(), String> {
    let paths = PathTransformer::from_env().map_err(|e| e.to_string())?;
    let out = ExtractorOutputConfig::from_env("javascript", Compression::Zstd, Arc::new(paths))
        .map_err(|e| e.to_string())?;
    for line in input.lines() {
        let line = line.map_err(|e| e.to_string())?;
        let request: Request =
            serde_json::from_str(&line).map_err(|e| format!("invalid request {line:?}: {e}"))?;
        let response = handle(&out, &request);
        serde_json::to_writer(&mut output, &response).map_err(|e| e.to_string())?;
        writeln!(output)
            .and_then(|()| output.flush())
            .map_err(|e: io::Error| e.to_string())?;
    }
    Ok(())
}

fn handle(out: &ExtractorOutputConfig, request: &Request) -> Response {
    let Some(file_type) = FileType::from_name(&request.file_type) else {
        return Response::Error {
            message: format!("unsupported file type {}", request.file_type),
        };
    };
    match file_extractor::extract(
        out,
        Path::new(&request.file),
        file_type,
        &request.default_encoding,
    ) {
        Ok(Outcome::Extracted(info)) => Response::Ok {
            lines_of_code: info.lines_of_code,
            lines_of_comments: info.lines_of_comments,
        },
        Ok(Outcome::Unsupported) => Response::Unsupported,
        Err(e) => Response::Error { message: e.0 },
    }
}
