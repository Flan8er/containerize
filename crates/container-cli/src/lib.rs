//! A typed model of Apple's `container` CLI.
//!
//! Each command is a plain struct whose fields are its flags and positionals;
//! enums group the subcommands into one tree rooted at [`Command`]. Turning a
//! command into argv is derived from the field declarations, so the model is
//! the only thing to keep in step with the CLI.
//!
//! ```
//! use container_cli::prelude::*;
//!
//! let mut run = Run::new("nginx:latest");
//! run.config.management.rm = true;
//! run.config.management.publish.push(PortMapping::new(8080, 80));
//!
//! let cmd: Command = run.into();
//! assert_eq!(cmd.to_string(), "container run --publish 8080:80 --rm nginx:latest");
//! ```
//!
//! # Keeping up with the CLI
//!
//! * **New flag:** add one field to the command's `cli_args!` struct, e.g.
//!   `pub quiet: bool = "--quiet",`. Its type picks how it renders.
//! * **New flag on several commands:** add it to the shared group in
//!   [`options`] instead.
//! * **New subcommand:** declare its struct with `cli_args!` and add one line
//!   to its group's `command_group!`, e.g. `Prune(ImagePrune) = "prune",`.
//! * **New group:** a `command_group!` enum `in Command::Foo`, plus one
//!   variant on [`Command`].
//! * **Not modeled yet:** the `extra` field on `run`/`create`/`build`, or
//!   [`Command::Raw`].
//!
//! # Installed version
//!
//! The installed CLI may be older or newer than the model. At startup,
//! [`ContainerCli::detect`] reads its command tree from
//! `container --experimental-dump-help` (and each CLI plugin's), and from
//! then on refuses commands that use something it lacks, before running
//! anything. [`Capabilities::supports_flag`] lets the UI hide those up front.
//!
//! `tests/schema.rs` audits the whole model against saved releases and the
//! installed CLI: it fails when a flag has the wrong shape, or when the CLI
//! has something the model doesn't (time to add a field).

#[macro_use]
mod macros;

pub mod args;
pub mod capabilities;
pub mod command;
pub mod container;
pub mod exec;
pub mod form;
pub mod image;
pub mod machine;
pub mod network;
pub mod options;
pub mod output;
pub mod resource;
pub mod schema;
pub mod system;
pub mod types;

pub use args::{ArgList, ToArgs};
pub use capabilities::{Audit, Capabilities, CliOption, CliPositional, PathKind, Unsupported};
pub use command::{Command, RawArgs};
pub use exec::{CliError, CommandOutput, ContainerCli, Runner};

/// Everything needed to build commands.
pub mod prelude {
    pub use crate::args::ToArgs;
    pub use crate::capabilities::{Capabilities, Unsupported};
    pub use crate::command::{Command, RawArgs};
    pub use crate::container::*;
    pub use crate::exec::{CliError, CommandOutput, ContainerCli, Runner};
    pub use crate::form::{Editable, Editor, FieldSpec, FieldValue, FromPath};
    pub use crate::image::*;
    pub use crate::machine::*;
    pub use crate::network::*;
    pub use crate::options::*;
    pub use crate::resource::{Container, Image, Inspect, Network, Prune, Resource, Volume};
    pub use crate::system::*;
    pub use crate::types::*;
}
