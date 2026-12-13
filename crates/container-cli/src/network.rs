//! `container network …`, `container volume …` and `container registry …`

use crate::command::Command;
use crate::options::*;
use crate::resource::{Inspect, Network, Prune, Volume};
use crate::types::*;

command_group! {
    /// `container network <subcommand>`
    pub enum NetworkCommand in Command::Network {
        Create(NetworkCreate) = "create",
        Delete(NetworkDelete) = "delete",
        Prune(Prune<Network>) = "prune",
        List(NetworkList) = "list",
        Inspect(Inspect<Network>) = "inspect",
    }
}

cli_args! {
    pub struct NetworkCreate {
        pub internal: bool = "--internal",
        pub labels: Vec<Label> = "--label",
        pub options: Vec<KeyValue> = "--option",
        pub plugin: Option<String> = "--plugin",
        /// IPv4 CIDR.
        pub subnet: Option<String> = "--subnet",
        /// IPv6 CIDR.
        pub subnet_v6: Option<String> = "--subnet-v6",
        pub name: NetworkName = positional,
    }
}

cli_args! {
    pub struct NetworkDelete {
        pub all: bool = "--all",
        pub names: Vec<NetworkName> = positional,
    }
}

cli_args! {
    pub struct NetworkList {
        pub output: ListOutput,
    }
}

command_group! {
    /// `container volume <subcommand>`
    pub enum VolumeCommand in Command::Volume {
        Create(VolumeCreate) = "create",
        Delete(VolumeDelete) = "delete",
        Prune(Prune<Volume>) = "prune",
        List(VolumeList) = "list",
        Inspect(Inspect<Volume>) = "inspect",
    }
}

cli_args! {
    pub struct VolumeCreate {
        pub labels: Vec<Label> = "--label",
        /// e.g. `size=10G`, `journal=ordered:64M`
        pub options: Vec<KeyValue> = "--opt",
        /// Overrides `--opt size=`.
        pub size: Option<MemorySize> = "-s",
        pub name: VolumeName = positional,
    }
}

cli_args! {
    pub struct VolumeDelete {
        pub all: bool = "--all",
        pub names: Vec<VolumeName> = positional,
    }
}

cli_args! {
    pub struct VolumeList {
        pub output: ListOutput,
    }
}

command_group! {
    /// `container registry <subcommand>`
    pub enum RegistryCommand in Command::Registry {
        Login(RegistryLogin) = "login",
        Logout(RegistryLogout) = "logout",
        List(RegistryList) = "list",
    }
}

cli_args! {
    /// The password is never a flag: set `password_stdin` and write it to
    /// the child's stdin.
    pub struct RegistryLogin {
        pub registry: RegistryOptions,
        pub password_stdin: bool = "--password-stdin",
        pub username: Option<String> = "--username",
        pub server: RegistryServer = positional,
    }
}

cli_args! {
    pub struct RegistryLogout {
        pub server: RegistryServer = positional,
    }
}

cli_args! {
    pub struct RegistryList {
        pub output: ListOutput,
    }
}
