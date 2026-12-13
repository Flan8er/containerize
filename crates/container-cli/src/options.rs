//! Option groups that several commands share. A command embeds a group as a
//! field with no `= "--flag"`, and the group's flags render in its place.

use std::path::PathBuf;

use crate::types::*;

cli_args! {
    /// Process options: `run`, `create`, `exec`, `machine run`.
    pub struct ProcessOptions {
        /// `key=value`, or a bare key to inherit the host's value.
        pub env: Vec<EnvVar> = "--env",
        pub env_file: Vec<PathBuf> = "--env-file",
        pub gid: Option<u32> = "--gid",
        pub interactive: bool = "--interactive",
        pub tty: bool = "--tty",
        /// `name|uid[:gid]`
        pub user: Option<String> = "--user",
        pub uid: Option<u32> = "--uid",
        pub workdir: Option<String> = "--workdir",
        /// `<type>=<soft>[:<hard>]`
        pub ulimits: Vec<String> = "--ulimit",
    }
}

cli_args! {
    /// CPU and memory: `run`, `create`, `build`, `builder start`,
    /// `machine create`, `cluster create`.
    pub struct ResourceOptions {
        pub cpus: Option<u32> = "--cpus",
        pub memory: Option<MemorySize> = "--memory",
    }
}

cli_args! {
    /// DNS options: container management, `build`, `builder start`.
    pub struct DnsOptions {
        pub nameservers: Vec<String> = "--dns",
        pub domain: Option<String> = "--dns-domain",
        pub options: Vec<String> = "--dns-option",
        pub search: Vec<String> = "--dns-search",
    }
}

cli_args! {
    /// Target platform: container management, `build`, image pull/push/save,
    /// `machine create`.
    pub struct PlatformOptions {
        pub arch: Option<Arch> = "--arch",
        pub os: Option<String> = "--os",
        /// Takes precedence over `arch` and `os`.
        pub platform: Option<Platform> = "--platform",
    }
}

cli_args! {
    /// Registry connection.
    pub struct RegistryOptions {
        pub scheme: Option<Scheme> = "--scheme",
    }
}

cli_args! {
    /// Progress output for image transfers.
    pub struct ProgressOptions {
        pub progress: Option<Progress> = "--progress",
    }
}

cli_args! {
    /// Image fetching.
    pub struct FetchOptions {
        pub max_concurrent_downloads: Option<u32> = "--max-concurrent-downloads",
    }
}

cli_args! {
    /// Output options for list-style commands.
    pub struct ListOutput {
        pub format: Option<Format> = "--format",
        /// Print only IDs/names.
        pub quiet: bool = "--quiet",
    }
}

cli_args! {
    /// Container management options: `run`, `create`.
    pub struct ManagementOptions {
        pub platform: PlatformOptions,
        pub dns: DnsOptions,
        pub cap_add: Vec<String> = "--cap-add",
        pub cap_drop: Vec<String> = "--cap-drop",
        pub cidfile: Option<PathBuf> = "--cidfile",
        pub detach: bool = "--detach",
        pub entrypoint: Option<String> = "--entrypoint",
        pub init: bool = "--init",
        pub init_image: Option<ImageRef> = "--init-image",
        pub kernel: Option<PathBuf> = "--kernel",
        pub kernel_args: Vec<String> = "--kernel-arg",
        pub labels: Vec<Label> = "--label",
        /// Experimental.
        pub masked_paths: Vec<String> = "--masked-path",
        pub mounts: Vec<String> = "--mount",
        pub name: Option<ContainerId> = "--name",
        /// `<name>[,mac=…][,mtu=…][,alias=…]`
        pub networks: Vec<String> = "--network",
        pub no_dns: bool = "--no-dns",
        pub publish: Vec<PortMapping> = "--publish",
        /// `host_path:container_path`
        pub publish_sockets: Vec<String> = "--publish-socket",
        pub read_only: bool = "--read-only",
        /// Experimental.
        pub read_only_paths: Vec<String> = "--read-only-path",
        /// Remove the container when it stops.
        pub rm: bool = "--rm",
        pub rosetta: bool = "--rosetta",
        pub runtime: Option<String> = "--runtime",
        pub ssh: bool = "--ssh",
        pub shm_size: Option<MemorySize> = "--shm-size",
        pub tmpfs: Vec<String> = "--tmpfs",
        pub volumes: Vec<String> = "--volume",
        pub virtualization: bool = "--virtualization",
    }
}

cli_args! {
    /// Everything that configures a new container; shared by `run` and `create`.
    pub struct ContainerConfig {
        pub process: ProcessOptions,
        pub resources: ResourceOptions,
        pub management: ManagementOptions,
        pub registry: RegistryOptions,
        pub fetch: FetchOptions,
        /// Words passed through as given, for flags not modeled yet.
        pub extra: Vec<String> = raw,
    }
}
