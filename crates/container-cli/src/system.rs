//! `container system …` and `container cluster …`

use std::path::PathBuf;

use crate::command::Command;
use crate::options::*;
use crate::types::*;

command_group! {
    /// `container system <subcommand>`
    pub enum SystemCommand in Command::System {
        Start(SystemStart) = "start",
        Stop(SystemStop) = "stop",
        Status(SystemStatus) = "status",
        Version(SystemVersion) = "version",
        Logs(SystemLogs) = "logs",
        Df(SystemDf) = "df",
        Dns(DnsCommand) = "dns",
        Kernel(KernelCommand) = "kernel",
        Property(PropertyCommand) = "property",
    }
}

cli_args! {
    pub struct SystemStart {
        pub app_root: Option<PathBuf> = "--app-root",
        pub install_root: Option<PathBuf> = "--install-root",
        pub log_root: Option<PathBuf> = "--log-root",
        /// `None` lets the CLI prompt.
        pub kernel_install: Option<KernelInstall>,
        /// Seconds.
        pub timeout: Option<u32> = "--timeout",
    }
}

cli_args! {
    pub struct SystemStop {
        pub prefix: Option<String> = "--prefix",
    }
}

cli_args! {
    pub struct SystemStatus {
        pub prefix: Option<String> = "--prefix",
        pub format: Option<Format> = "--format",
    }
}

cli_args! {
    pub struct SystemVersion {
        pub format: Option<Format> = "--format",
    }
}

cli_args! {
    pub struct SystemLogs {
        pub follow: bool = "--follow",
        /// e.g. `5m`, `2h`, `1d`.
        pub last: Option<String> = "--last",
    }
}

cli_args! {
    pub struct SystemDf {
        pub format: Option<Format> = "--format",
    }
}

command_group! {
    /// `container system dns <subcommand>` (create/delete need admin rights)
    pub enum DnsCommand in SystemCommand::Dns, Command::System {
        Create(DnsCreate) = "create",
        Delete(DnsDelete) = "delete",
        List(DnsList) = "list",
    }
}

cli_args! {
    pub struct DnsCreate {
        pub localhost: Option<String> = "--localhost",
        pub domain: DomainName = positional,
    }
}

cli_args! {
    pub struct DnsDelete {
        pub domain: DomainName = positional,
    }
}

cli_args! {
    pub struct DnsList {
        pub output: ListOutput,
    }
}

command_group! {
    /// `container system kernel <subcommand>`
    pub enum KernelCommand in SystemCommand::Kernel, Command::System {
        Set(KernelSet) = "set",
    }
}

cli_args! {
    pub struct KernelSet {
        pub arch: Option<Arch> = "--arch",
        pub binary: Option<PathBuf> = "--binary",
        pub force: bool = "--force",
        pub recommended: bool = "--recommended",
        /// Path or URL.
        pub tar: Option<String> = "--tar",
        /// `sha256:<hex>`; required when `tar` is a URL.
        pub digest: Option<String> = "--digest",
    }
}

command_group! {
    /// `container system property <subcommand>`
    pub enum PropertyCommand in SystemCommand::Property, Command::System {
        List(PropertyList) = "list",
    }
}

cli_args! {
    pub struct PropertyList {
        pub format: Option<PropertyFormat> = "--format",
    }
}

command_group! {
    /// `container cluster <subcommand>` (experimental)
    pub enum ClusterCommand in Command::Cluster {
        Create(ClusterCreate) = "create",
        Delete(ClusterDelete) = "delete",
        List(ClusterList) = "list",
        WriteConfig(ClusterWriteConfig) = "write-config",
    }
}

cli_args! {
    pub struct ClusterCreate {
        pub name: Option<String> = "--name",
        pub node_image: Option<ImageRef> = "--node-image",
        /// Path, or `NONE`.
        pub cni: Option<String> = "--cni",
        /// `<n>` or `count=<n>,cpus=<n>,memory=<size>`
        pub workers: Vec<String> = "--workers",
        pub shared_image_store: bool = "--shared-image-store",
        pub rm: bool = "--rm",
        pub resources: ResourceOptions,
        pub registry: RegistryOptions,
        pub fetch: FetchOptions,
    }
}

cli_args! {
    pub struct ClusterDelete {
        pub name: Option<String> = "--name",
    }
}

cli_args! {
    pub struct ClusterList {
        pub nodes: bool = "--nodes",
        pub output: ListOutput,
    }
}

cli_args! {
    pub struct ClusterWriteConfig {
        pub name: Option<String> = "--name",
        pub kubeconfig: Option<PathBuf> = "--kubeconfig",
    }
}
