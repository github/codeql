use crate::{Range, diagnostics, file_paths, trap};
use std::env;
use std::path::Path;

use tracing_subscriber::EnvFilter;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::Filtered;
use tracing_subscriber::fmt::format::DefaultFields;
use tracing_subscriber::fmt::format::Format;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

mod driver;
pub use driver::{LanguageExtractor, run_extractor};

/// Sets the tracing level based on the environment variables
/// `RUST_LOG` and `CODEQL_VERBOSITY` (prioritized in that order),
/// falling back to `warn` if neither is set.
pub fn set_tracing_level(language: &str) {
    let verbosity = env::var("CODEQL_VERBOSITY").ok();
    tracing_subscriber::registry()
        .with(default_subscriber_with_level(language, &verbosity))
        .init();
}

/// Create a `Subscriber` configured with the tracing level based on the environment variables
/// `RUST_LOG` and `verbosity` (prioritized in that order), falling back to `warn` if neither is set.
pub fn default_subscriber_with_level(
    language: &str,
    verbosity: &Option<String>,
) -> Filtered<
    tracing_subscriber::fmt::Layer<
        tracing_subscriber::Registry,
        DefaultFields,
        Format<tracing_subscriber::fmt::format::Full, ()>,
    >,
    EnvFilter,
    tracing_subscriber::Registry,
> {
    tracing_subscriber::fmt::layer()
        .with_target(false)
        .without_time()
        .with_level(true)
        .with_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(
                |_| -> tracing_subscriber::EnvFilter {
                    let verbosity =
                        verbosity
                            .as_ref()
                            .map_or("warn", |v| match v.to_lowercase().as_str() {
                                "off" | "errors" => "error",
                                "warnings" => "warn",
                                "info" | "progress" => "info",
                                "debug" | "progress+" => "debug",
                                "trace" | "progress++" | "progress+++" => "trace",
                                _ => "warn",
                            });
                    tracing_subscriber::EnvFilter::new(format!(
                        "{language}_extractor={verbosity},codeql_extractor={verbosity},extractor_common={verbosity}"
                    ))
                },
            ),
        )
}

pub fn populate_file(
    writer: &mut trap::Writer,
    absolute_path: &Path,
    transformer: Option<&file_paths::PathTransformer>,
) -> trap::Label {
    let (file_label, fresh) = writer.global_id(&trap::full_id_for_file(
        &file_paths::normalize_and_transform_path(absolute_path, transformer),
    ));
    if fresh {
        writer.add_tuple(
            "files",
            [
                trap::Arg::Label(file_label),
                trap::Arg::String(file_paths::normalize_and_transform_path(
                    absolute_path,
                    transformer,
                )),
            ],
        );
        populate_parent_folders(writer, file_label, absolute_path.parent(), transformer);
    }
    file_label
}

fn populate_empty_file(writer: &mut trap::Writer) -> trap::Label {
    let (file_label, fresh) = writer.global_id("empty;sourcefile");
    if fresh {
        writer.add_tuple(
            "files",
            [
                trap::Arg::Label(file_label),
                trap::Arg::String(String::new()),
            ],
        );
    }
    file_label
}

pub fn populate_empty_location(writer: &mut trap::Writer) {
    let file_label = populate_empty_file(writer);
    let loc_label = global_location(
        writer,
        trap::Location {
            file_label,
            start_line: 0,
            start_column: 0,
            end_line: 0,
            end_column: 0,
        },
    );
    writer.add_tuple("empty_location", [trap::Arg::Label(loc_label)]);
}

pub fn populate_parent_folders(
    writer: &mut trap::Writer,
    child_label: trap::Label,
    path: Option<&Path>,
    transformer: Option<&file_paths::PathTransformer>,
) {
    let mut path = path;
    let mut child_label = child_label;
    loop {
        match path {
            None => break,
            Some(folder) => {
                let parent = folder.parent();
                let folder = file_paths::normalize_and_transform_path(folder, transformer);
                let (folder_label, fresh) = writer.global_id(&trap::full_id_for_folder(&folder));
                writer.add_tuple(
                    "containerparent",
                    [
                        trap::Arg::Label(folder_label),
                        trap::Arg::Label(child_label),
                    ],
                );
                if fresh {
                    writer.add_tuple(
                        "folders",
                        [trap::Arg::Label(folder_label), trap::Arg::String(folder)],
                    );
                    path = parent;
                    child_label = folder_label;
                } else {
                    break;
                }
            }
        }
    }
}

/** Get the label for the given location, defining it a global ID if it doesn't exist yet. */
fn global_location(writer: &mut trap::Writer, location: trap::Location) -> trap::Label {
    let id = writer.global_id(&format!(
        "loc,{{{}}},{},{},{},{}",
        location.file_label,
        location.start_line,
        location.start_column,
        location.end_line,
        location.end_column
    ));
    add_location(writer, id, location)
}

fn add_location(
    writer: &mut trap::Writer,
    (label, fresh): (trap::Label, bool),
    location: trap::Location,
) -> trap::Label {
    if fresh {
        writer.add_tuple(
            "locations_default",
            [
                trap::Arg::Label(label),
                trap::Arg::Label(location.file_label),
                trap::Arg::Int(location.start_line),
                trap::Arg::Int(location.start_column),
                trap::Arg::Int(location.end_line),
                trap::Arg::Int(location.end_column),
            ],
        );
    }
    label
}

/// Writes the AST rows of one source file; the caller walks its own tree.
pub struct Emitter<'a> {
    pub trap_writer: &'a mut trap::Writer,
    pub diagnostics_writer: &'a mut diagnostics::LogWriter,
    source: &'a [u8],
    /// Relative to the source root if possible, otherwise a file: URI.
    diagnostics_path: String,
    file_label: trap::Label,
    location_table: String,
    parent_table: String,
    tokeninfo_table: String,
}

impl<'a> Emitter<'a> {
    pub fn new(
        prefix: &str,
        diagnostics_writer: &'a mut diagnostics::LogWriter,
        trap_writer: &'a mut trap::Writer,
        transformer: Option<&file_paths::PathTransformer>,
        path: &Path,
        source: &'a [u8],
    ) -> Self {
        let path_str = file_paths::normalize_and_transform_path(path, transformer);
        let source_root = env::current_dir().ok().and_then(|d| d.canonicalize().ok());
        trap_writer.comment(&format!("Auto-generated TRAP file for {path_str}"));
        Self {
            file_label: populate_file(trap_writer, path, transformer),
            diagnostics_path: file_paths::relativize_for_diagnostic(path, source_root.as_deref()),
            trap_writer,
            diagnostics_writer,
            source,
            location_table: format!("{prefix}_ast_node_location"),
            parent_table: format!("{prefix}_ast_node_parent"),
            tokeninfo_table: format!("{prefix}_tokeninfo"),
        }
    }

    pub fn fresh_id(&mut self) -> trap::Label {
        self.trap_writer.fresh_id()
    }

    /// Get the label for a location, fresh if not seen before in this file.
    pub fn location(&mut self, range: Range) -> trap::Label {
        self.location_at(range).1
    }

    fn location_at(&mut self, range: Range) -> (trap::Location, trap::Label) {
        let loc = self.location_for(range);
        let id = self.trap_writer.location_label(loc);
        (loc, add_location(self.trap_writer, id, loc))
    }

    /// Record a node's location and, unless it is a root, its parent.
    pub fn node(
        &mut self,
        id: trap::Label,
        loc: trap::Label,
        parent: Option<(trap::Label, usize)>,
    ) {
        use trap::Arg::{Int, Label};
        self.trap_writer
            .add_tuple(&self.location_table, [Label(id), Label(loc)]);
        if let Some((parent, index)) = parent {
            self.trap_writer
                .add_tuple(&self.parent_table, [Label(id), Label(parent), Int(index)]);
        }
    }

    pub fn token(&mut self, id: trap::Label, kind_id: usize, text: String) {
        self.trap_writer.add_tuple(
            &self.tokeninfo_table,
            [
                trap::Arg::Label(id),
                trap::Arg::Int(kind_id),
                trap::Arg::String(text),
            ],
        );
    }

    pub fn parse_error(
        &mut self,
        range: Range,
        message: &str,
        args: &[diagnostics::MessageArg],
        status_page: bool,
    ) {
        let (loc, loc_label) = self.location_at(range);
        let mut mesg = self.diagnostics_writer.new_entry(
            "parse-error",
            "Could not process some files due to syntax errors",
        );
        mesg.severity(diagnostics::Severity::Warning)
            .location(
                &self.diagnostics_path,
                loc.start_line,
                loc.start_column,
                loc.end_line,
                loc.end_column,
            )
            .message(message, args);
        if status_page {
            mesg.status_page();
        }
        self.diagnostics_writer.write(&mesg);
        let id = self.trap_writer.fresh_id();
        self.trap_writer.add_tuple(
            "diagnostics",
            [
                trap::Arg::Label(id),
                trap::Arg::Int(30),
                trap::Arg::String("parse_error".to_string()),
                trap::Arg::String(mesg.plaintext_message.clone()),
                trap::Arg::String(mesg.full_error_message()),
                trap::Arg::Label(loc_label),
            ],
        );
    }

    fn internal_error(&mut self, message: &str, args: &[diagnostics::MessageArg]) {
        self.diagnostics_writer.write(
            self.diagnostics_writer
                .new_entry("internal-error", "Internal error")
                .message(message, args)
                .severity(diagnostics::Severity::Error),
        );
    }

    /// Convert a zero-based, half-open range to a one-based, inclusive location.
    fn location_for(&mut self, range: Range) -> trap::Location {
        let start_line = range.start_point.row + 1;
        let start_column = range.start_point.column + 1;
        let mut end_line = range.end_point.row + 1;
        let mut end_column = range.end_point.column;
        if start_line > end_line || start_line == end_line && start_column > end_column {
            // the range is empty, clip it to sensible values
            end_line = start_line;
            end_column = start_column - 1;
        } else if end_column == 0 {
            // Column 0 is invalid, so end at the end of the previous line instead.
            let source = self.source;
            let mut index = range.end_byte;
            if index > 0 && index <= source.len() {
                index -= 1;
                if source[index] != b'\n' {
                    self.internal_error("Expecting a line break symbol, but none found while correcting end column value", &[]);
                }
                end_line -= 1;
                end_column = 1;
                while index > 0 && source[index - 1] != b'\n' {
                    index -= 1;
                    end_column += 1;
                }
            } else {
                self.internal_error(
                    "Cannot correct end column value: end_byte index {} is not in range [1,{}].",
                    &[
                        diagnostics::MessageArg::Code(&index.to_string()),
                        diagnostics::MessageArg::Code(&source.len().to_string()),
                    ],
                );
            }
        }
        trap::Location {
            file_label: self.file_label,
            start_line,
            start_column,
            end_line,
            end_column,
        }
    }
}
