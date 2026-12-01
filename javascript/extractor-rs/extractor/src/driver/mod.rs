//! File discovery, scheduling, configuration and entry points.

pub mod autobuild;
pub mod config;
pub mod filetype;
mod gson;
pub(crate) mod java;
pub mod main;
pub mod output;
pub mod overlay;
pub mod runner;
pub mod trapcache;
