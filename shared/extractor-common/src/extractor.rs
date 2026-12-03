use crate::{file_paths, trap};
use std::env;
use std::path::Path;

use tracing_subscriber::EnvFilter;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::Filtered;
use tracing_subscriber::fmt::format::DefaultFields;
use tracing_subscriber::fmt::format::Format;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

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
            vec![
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
            vec![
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
    writer.add_tuple("empty_location", vec![trap::Arg::Label(loc_label)]);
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
                    vec![
                        trap::Arg::Label(folder_label),
                        trap::Arg::Label(child_label),
                    ],
                );
                if fresh {
                    writer.add_tuple(
                        "folders",
                        vec![trap::Arg::Label(folder_label), trap::Arg::String(folder)],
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
    let (loc_label, fresh) = writer.global_id(&format!(
        "loc,{{{}}},{},{},{},{}",
        location.file_label,
        location.start_line,
        location.start_column,
        location.end_line,
        location.end_column
    ));
    if fresh {
        writer.add_tuple(
            "locations_default",
            vec![
                trap::Arg::Label(loc_label),
                trap::Arg::Label(location.file_label),
                trap::Arg::Int(location.start_line),
                trap::Arg::Int(location.start_column),
                trap::Arg::Int(location.end_line),
                trap::Arg::Int(location.end_column),
            ],
        );
    }
    loc_label
}

/** Get the label for the given location, creating it as a fresh ID if we haven't seen the location
 * yet for this file. */
pub fn location_label(writer: &mut trap::Writer, location: trap::Location) -> trap::Label {
    let (loc_label, fresh) = writer.location_label(location);
    if fresh {
        writer.add_tuple(
            "locations_default",
            vec![
                trap::Arg::Label(loc_label),
                trap::Arg::Label(location.file_label),
                trap::Arg::Int(location.start_line),
                trap::Arg::Int(location.start_column),
                trap::Arg::Int(location.end_line),
                trap::Arg::Int(location.end_column),
            ],
        );
    }
    loc_label
}
