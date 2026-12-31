//! wikirs core: the Wiki handle, the Operation registry, and every Operation.
//!
//! Adapters (CLI, MCP, HTTP, TUI, GUI) are generated from [`ops::registry`] and
//! stay thin (ADR 0004).

pub mod attachments;
pub mod config;
pub mod document;
pub mod error;
pub mod frontmatter;
pub mod hierarchy;
pub mod index;
pub mod links;
pub mod markdown;
pub mod mutations;
pub mod ops;
pub mod plan;
mod registry;
pub mod rewrite;
pub mod settings;
pub mod watch;
mod wiki;

pub use error::{ChangedFile, Error, ErrorKind, Result};
pub use registry::{Kind, OpInfo, Operation, catalogue, find, run_enveloped};
pub use wiki::{Discovery, PagePath, Wiki, config_base, resolve_root, state_base};

#[cfg(feature = "clap")]
pub use ops::Command;
pub use ops::registry;
