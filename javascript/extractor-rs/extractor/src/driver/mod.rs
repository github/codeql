//! File discovery, scheduling, configuration and entry points.

pub mod args;
pub mod autobuild;
pub mod config;
pub mod filetype;
pub(crate) mod gson;
pub(crate) mod java;
pub mod main;
pub mod output;
pub mod overlay;
pub mod path_matcher;
pub mod pipeline;
pub mod runner;
pub mod trapcache;
pub mod xml;
