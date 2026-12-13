//! Top-level container commands: `container run`, `container logs`, …

use std::path::PathBuf;

use crate::options::*;
use crate::types::*;

cli_args! {
    /// `container run [options] <image> [args...]`
    pub struct Run {
        pub config: ContainerConfig,
        pub progress: ProgressOptions,
        pub image: ImageRef = positional,
        /// Arguments for the container's init process.
        pub args: Vec<String> = positional,
    }
}

impl Run {
    pub fn new(image: impl Into<ImageRef>) -> Self {
        Self {
            image: image.into(),
            ..Self::default()
        }
    }
}

cli_args! {
    /// `container create [options] <image> [args...]`: like `run`, but leaves
    /// the container stopped.
    pub struct Create {
        pub config: ContainerConfig,
        pub image: ImageRef = positional,
        pub args: Vec<String> = positional,
    }
}

impl Create {
    pub fn new(image: impl Into<ImageRef>) -> Self {
        Self {
            image: image.into(),
            ..Self::default()
        }
    }
}

cli_args! {
    /// `container build [options] [context-dir]`
    ///
    /// Unlike other commands, the platform flags repeat: each adds a
    /// target for a multi-platform build.
    pub struct Build {
        pub arch: Vec<Arch> = "--arch",
        pub os: Vec<String> = "--os",
        /// `os/arch[/variant]`; takes precedence over `arch` and `os`.
        pub platforms: Vec<Platform> = "--platform",
        pub resources: ResourceOptions,
        pub dns: DnsOptions,
        pub build_args: Vec<KeyValue> = "--build-arg",
        pub cache_in: Vec<String> = "--cache-in",
        pub cache_out: Vec<String> = "--cache-out",
        pub file: Option<PathBuf> = "--file",
        pub labels: Vec<Label> = "--label",
        pub no_cache: bool = "--no-cache",
        /// `type=<oci|tar|local>[,dest=<path>]`
        pub outputs: Vec<String> = "--output",
        pub progress: Option<BuildProgress> = "--progress",
        pub pull: bool = "--pull",
        pub quiet: bool = "--quiet",
        /// `id=<key>[,env=<VAR>|,src=<path>]`
        pub secrets: Vec<String> = "--secret",
        pub ssh: Option<String> = "--ssh",
        pub tags: Vec<ImageRef> = "--tag",
        pub target: Option<String> = "--target",
        pub vsock_port: Option<u32> = "--vsock-port",
        pub extra: Vec<String> = raw,
        /// Defaults to `.`.
        pub context: Option<PathBuf> = positional,
    }
}

cli_args! {
    /// `container start [options] <container-id>`
    pub struct Start {
        pub attach: bool = "--attach",
        pub interactive: bool = "--interactive",
        pub id: ContainerId = positional,
    }
}

cli_args! {
    /// `container stop [options] [container-ids...]`
    pub struct Stop {
        pub all: bool = "--all",
        pub signal: Option<Signal> = "--signal",
        /// Seconds to wait before killing.
        pub time: Option<u32> = "--time",
        pub ids: Vec<ContainerId> = positional,
    }
}

cli_args! {
    /// `container kill [options] [container-ids...]`
    pub struct Kill {
        pub all: bool = "--all",
        pub signal: Option<Signal> = "--signal",
        pub ids: Vec<ContainerId> = positional,
    }
}

cli_args! {
    /// `container delete [options] [container-ids...]`
    pub struct Delete {
        pub all: bool = "--all",
        pub force: bool = "--force",
        pub ids: Vec<ContainerId> = positional,
    }
}

cli_args! {
    /// `container list [options]`
    pub struct List {
        pub all: bool = "--all",
        pub labels: Vec<Label> = "--label",
        pub output: ListOutput,
    }
}

cli_args! {
    /// `container exec [options] <container-id> <args...>`
    pub struct Exec {
        pub detach: bool = "--detach",
        pub process: ProcessOptions,
        pub id: ContainerId = positional,
        pub args: Vec<String> = positional,
    }
}

cli_args! {
    /// `container commit <container-id> <reference>`
    pub struct Commit {
        pub id: ContainerId = positional,
        pub reference: ImageRef = positional,
    }
}

cli_args! {
    /// `container export [options] <container-id>`
    pub struct Export {
        /// Defaults to stdout.
        pub output: Option<PathBuf> = "--output",
        pub id: ContainerId = positional,
    }
}

cli_args! {
    /// `container clean <container-ids...>`
    pub struct Clean {
        pub ids: Vec<ContainerId> = positional,
    }
}

cli_args! {
    /// `container logs [options] <container-id>`
    pub struct Logs {
        pub boot: bool = "--boot",
        pub follow: bool = "--follow",
        /// Last N lines; all when unset.
        pub lines: Option<u32> = "-n",
        pub id: ContainerId = positional,
    }
}

cli_args! {
    /// `container stats [options] [container-ids...]`
    pub struct Stats {
        pub format: Option<Format> = "--format",
        pub no_stream: bool = "--no-stream",
        pub ids: Vec<ContainerId> = positional,
    }
}

cli_args! {
    /// `container copy <source> <destination>`; one side is in a container.
    pub struct CopyFiles {
        pub source: CopyPath = positional,
        pub destination: CopyPath = positional,
    }
}
