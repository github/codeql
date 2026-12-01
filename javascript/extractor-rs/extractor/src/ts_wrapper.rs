//! `codeql-extractor-javascript typescript-parser-wrapper`: the TypeScript parser process of the
//! Java extractor.
//!
//! `com.semmle.ts.extractor.TypeScriptParser` talks to it in the JSON-lines protocol of the former
//! Node.js wrapper (`javascript/extractor/lib/typescript/src/main.ts`); it parses with tsrs.
//!
//! This is a migration step: it goes away once the extractor converts tsrs trees in-process.

use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};

use codeql_js_ts::parse::{self, NestingTooDeep};
use codeql_js_ts::wrapper;
use serde::Deserialize;

/// A failure that ends the wrapper process; the Java side then reports the wrapper as crashed.
#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    /// A request that is not valid JSON or not a known command.
    Request(serde_json::Error),
    /// A file could not be read.
    Read {
        file: String,
        cause: std::io::Error,
    },
    /// A file is too deeply nested to parse; the Node.js wrapper ran out of stack on such files.
    TooDeep {
        file: String,
        cause: NestingTooDeep,
    },
    /// The parser thread stopped (it panicked).
    ParserGone,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "I/O error: {e}"),
            Error::Request(e) => write!(f, "Invalid request: {e}"),
            Error::Read { file, cause } => write!(f, "Could not read {file}: {cause}"),
            Error::TooDeep { file, cause } => write!(f, "RangeError while parsing {file}: {cause}"),
            Error::ParserGone => write!(f, "The TypeScript parser thread stopped unexpectedly"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

// Port of the `Command` types in javascript/extractor/lib/typescript/src/main.ts
#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "kebab-case")]
enum Command {
    Parse { filename: String },
    PrepareFiles { filenames: Vec<String> },
    Reset,
    GetMetadata,
    Quit,
}

/// Answers the requests in `input` (one JSON object per line) on `output` until `quit` or the end
/// of `input`.
// Port of javascript/extractor/lib/typescript/src/main.ts#runReadLineInterface
pub fn serve(input: impl BufRead, mut output: impl Write) -> Result<(), Error> {
    let mut parser = Parser::spawn()?;
    // The files announced by `prepare-files`, and the index of the next one expected.
    let mut pending: Vec<String> = Vec::new();
    let mut next = 0;
    for line in input.lines() {
        let response = match serde_json::from_str(&line?).map_err(Error::Request)? {
            // Port of main.ts#handleParseCommand
            Command::Parse { filename } => {
                // A file requested out of order (the Java side skipped one) restarts the lookahead
                // after it.
                next = if pending.get(next) == Some(&filename) {
                    next + 1
                } else {
                    pending
                        .iter()
                        .position(|f| *f == filename)
                        .map_or(0, |i| i + 1)
                };
                parser.parse(&filename)?
            }
            // Port of main.ts#handlePrepareFilesCommand
            Command::PrepareFiles { filenames } => {
                parser.discard()?;
                pending = filenames;
                next = 0;
                r#"{"type":"ok"}"#.to_string()
            }
            // Port of main.ts#handleResetCommand
            Command::Reset => {
                parser.discard()?;
                pending.clear();
                next = 0;
                r#"{"type":"reset-done"}"#.to_string()
            }
            Command::GetMetadata => wrapper::metadata_response(),
            Command::Quit => return Ok(()),
        };
        writeln!(output, "{response}")?;
        output.flush()?;
        // Port of main.ts#prepareNextFile: parse the next file while the Java side converts this one.
        if let Some(file) = pending.get(next) {
            parser.prefetch(file);
        }
    }
    Ok(())
}

/// Parses `file` and returns its `ast` response, for the wrapper's single-file mode.
pub fn parse_one(file: &str) -> Result<String, Error> {
    let mut parser = Parser::spawn()?;
    parser.parse(file)
}

/// A thread with a large stack that parses files in order, so that one file can be parsed ahead.
struct Parser {
    jobs: Sender<String>,
    results: Receiver<Result<String, Error>>,
    /// The file whose result is pending.
    in_flight: Option<String>,
}

impl Parser {
    fn spawn() -> std::io::Result<Parser> {
        let (jobs, job_rx) = channel::<String>();
        let (result_tx, results) = channel();
        std::thread::Builder::new()
            .name("typescript-parser".to_string())
            .stack_size(parse::PARSER_STACK_SIZE)
            .spawn(move || {
                for file in job_rx {
                    if result_tx.send(parse_file(file)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Parser {
            jobs,
            results,
            in_flight: None,
        })
    }

    fn prefetch(&mut self, file: &str) {
        if self.in_flight.is_none() && self.jobs.send(file.to_string()).is_ok() {
            self.in_flight = Some(file.to_string());
        }
    }

    fn parse(&mut self, file: &str) -> Result<String, Error> {
        if self.in_flight.as_deref() != Some(file) {
            self.discard()?;
            self.jobs
                .send(file.to_string())
                .map_err(|_| Error::ParserGone)?;
            self.in_flight = Some(file.to_string());
        }
        self.in_flight = None;
        self.results.recv().map_err(|_| Error::ParserGone)?
    }

    /// Waits for the file being parsed ahead, if any, and drops its result. A failure still ends the
    /// process, as it did when the Node.js wrapper parsed ahead.
    fn discard(&mut self) -> Result<(), Error> {
        if self.in_flight.take().is_some() {
            self.results.recv().map_err(|_| Error::ParserGone)??;
        }
        Ok(())
    }
}

// Port of javascript/extractor/lib/typescript/src/main.ts#extractFile
fn parse_file(file: String) -> Result<String, Error> {
    let text = match parse::read_source(Path::new(&file)) {
        Ok(text) => text,
        Err(cause) => return Err(Error::Read { file, cause }),
    };
    parse::with_source_file(&file, text, wrapper::ast_response)
        .and_then(|response| response)
        .map_err(|cause| Error::TooDeep { file, cause })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn serve_lines(requests: &[String]) -> Result<Vec<serde_json::Value>, Error> {
        let mut out = Vec::new();
        serve(requests.join("\n").as_bytes(), &mut out)?;
        Ok(String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect())
    }

    fn parse_request(file: &Path) -> String {
        serde_json::json!({"command": "parse", "filename": file}).to_string()
    }

    #[test]
    fn protocol_with_lookahead_and_out_of_order_requests() {
        let dir = tempfile::tempdir().unwrap();
        let files: Vec<_> = ["a.ts", "b.ts", "c.ts"]
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let path = dir.path().join(name);
                std::fs::write(&path, format!("let x{i} = {i};")).unwrap();
                path
            })
            .collect();
        let responses = serve_lines(&[
            r#"{"command":"get-metadata"}"#.to_string(),
            serde_json::json!({"command": "prepare-files", "filenames": files}).to_string(),
            parse_request(&files[0]),
            // `b.ts` is being parsed ahead but skipped.
            parse_request(&files[2]),
            parse_request(&files[1]),
            r#"{"command":"reset"}"#.to_string(),
            r#"{"command":"quit"}"#.to_string(),
            parse_request(&files[0]),
        ])
        .unwrap();
        let types: Vec<_> = responses
            .iter()
            .map(|r| r["type"].as_str().unwrap())
            .collect();
        assert_eq!(types, ["metadata", "ok", "ast", "ast", "ast", "reset-done"]);
        let kinds = &responses[0]["syntaxKinds"];
        let identifier = kinds["Identifier"].as_u64().unwrap();
        for (response, name) in responses[2..5].iter().zip(["x0", "x2", "x1"]) {
            let decl = &response["ast"]["statements"][0]["declarationList"]["declarations"][0];
            assert_eq!(decl["name"]["kind"].as_u64(), Some(identifier));
            assert_eq!(decl["name"]["escapedText"], name);
        }
    }

    /// The TS 7 shapes that are translated back to TS 5.9 ones, rescanned tokens and positions.
    #[test]
    fn emits_typescript_5_9_json() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.ts");
        let source = "class C implements A.B<T> {}\nlet [, __x] = y;\nfunction f<T = U>() {}\n\
                      export declare namespace N.M {}\n/*\u{e4}\u{1f600}*/ a >>= b, /re/g;\n";
        std::fs::write(&file, source).unwrap();
        let meta: serde_json::Value = serde_json::from_str(&wrapper::metadata_response()).unwrap();
        let kind = |name: &str| meta["syntaxKinds"][name].clone();
        let ast: serde_json::Value =
            serde_json::from_str(&parse_one(file.to_str().unwrap()).unwrap()).unwrap();
        let ast = &ast["ast"];
        let stmt = |i: usize| &ast["statements"][i];

        let implements = &stmt(0)["heritageClauses"][0]["types"][0];
        assert_eq!(implements["kind"], kind("ExpressionWithTypeArguments"));
        assert_eq!(
            implements["expression"]["kind"],
            kind("PropertyAccessExpression")
        );
        assert_eq!(implements["expression"]["name"]["escapedText"], "B");
        assert_eq!(
            implements["typeArguments"][0]["kind"],
            kind("TypeReference")
        );

        let pattern = &stmt(1)["declarationList"]["declarations"][0]["name"]["elements"];
        assert_eq!(pattern[0]["kind"], kind("OmittedExpression"));
        assert_eq!(pattern[1]["name"]["escapedText"], "___x");
        assert_eq!(stmt(1)["declarationList"]["$declarationKind"], "let");

        assert_eq!(
            stmt(2)["typeParameters"][0]["default"]["kind"],
            kind("TypeReference")
        );

        let flags = &meta["nodeFlags"];
        let outer = stmt(3);
        let inner = &outer["body"];
        assert_eq!(outer["modifiers"].as_array().unwrap().len(), 2);
        assert_eq!(outer["flags"], flags["Namespace"]);
        assert!(inner.get("modifiers").is_none());
        assert_eq!(
            inner["flags"].as_u64().unwrap(),
            flags["Namespace"].as_u64().unwrap() | flags["NestedNamespace"].as_u64().unwrap()
        );

        // Positions are UTF-16 offsets after leading trivia.
        let start = source.find("/*").unwrap();
        assert_eq!(stmt(4)["$pos"].as_u64(), Some(start as u64 + 8));
        // Rescanned tokens keep their first kind but get the rescanned text.
        let tokens: Vec<_> = ast["$tokens"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| (t["kind"].clone(), t["text"].as_str().unwrap().to_string()))
            .collect();
        assert!(tokens.contains(&(kind("GreaterThanToken"), ">>=".to_string())));
        assert!(tokens.contains(&(kind("SlashToken"), "/re/g".to_string())));
        assert_eq!(tokens.last().unwrap().0, kind("EndOfFileToken"));
    }

    #[test]
    fn invalid_requests_and_unreadable_files_fail() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            serve_lines(&[r#"{"command":"compile"}"#.to_string()]),
            Err(Error::Request(_))
        ));
        assert!(matches!(
            serve_lines(&[parse_request(&dir.path().join("missing.ts"))]),
            Err(Error::Read { .. })
        ));
    }

    /// Lone surrogates in string values are escaped like `JSON.stringify`, so that the output stays
    /// UTF-8 and Java reads the same UTF-16 strings as from Node.js.
    #[test]
    fn escapes_lone_surrogates() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.ts");
        std::fs::write(&file, r#"x = ["\uD83D\uDE00", "\uD800", `a\uDC00\n`];"#).unwrap();
        let response = parse_one(file.to_str().unwrap()).unwrap();
        assert!(std::str::from_utf8(response.as_bytes()).is_ok());
        assert!(response.contains("\"text\":\"\u{1f600}\""), "{response}");
        assert!(response.contains(r#""text":"\ud800""#), "{response}");
        assert!(response.contains(r#""text":"a\udc00\n""#), "{response}");
    }

    /// Files nested as deeply as the Node.js wrapper could parse (a nesting estimate of at most
    /// about 22.7k on every construct measured) parse, using the constructs that need the most
    /// stack per level.
    #[test]
    fn parses_files_nested_as_deeply_as_node_could() {
        let dir = tempfile::tempdir().unwrap();
        let depth = 23_000;
        let r = |s: &str| s.repeat(depth);
        for (name, source) in [
            ("array.ts", format!("x = {}1{};", r("["), r("]"))),
            (
                "parentype.ts",
                format!("let x: {}number{};", r("("), r(")")),
            ),
            (
                "templtype.ts",
                format!("type T = {}X{};", r("`${"), r("}`")),
            ),
        ] {
            let file = dir.path().join(name);
            std::fs::write(&file, source).unwrap();
            let response = parse_one(file.to_str().unwrap()).unwrap();
            assert!(response.starts_with(r#"{"type":"ast""#), "{name}");
        }
    }

    #[test]
    fn too_deeply_nested_file_fails_without_crashing() {
        let dir = tempfile::tempdir().unwrap();
        let deep = dir.path().join("deep.ts");
        let depth = parse::MAX_NESTING + 1;
        std::fs::write(
            &deep,
            format!("x = {}1{};", "(".repeat(depth), ")".repeat(depth)),
        )
        .unwrap();
        let ok = dir.path().join("ok.ts");
        std::fs::write(&ok, "x = 1;").unwrap();
        // The failure surfaces even when the file was only parsed ahead.
        let prepare = serde_json::json!({"command": "prepare-files", "filenames": [&ok, &deep]});
        let err = serve_lines(&[prepare.to_string(), parse_request(&ok), parse_request(&ok)]);
        assert!(matches!(err, Err(Error::TooDeep { .. })), "{err:?}");
    }
}
