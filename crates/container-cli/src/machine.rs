//! `container machine …`

use std::path::PathBuf;

use crate::command::Command;
use crate::options::*;
use crate::types::*;

command_group! {
    /// `container machine <subcommand>`
    pub enum MachineCommand in Command::Machine {
        Create(MachineCreate) = "create",
        Run(MachineRun) = "run",
        List(MachineList) = "list",
        Inspect(MachineInspect) = "inspect",
        Set(MachineSet) = "set",
        SetDefault(MachineSetDefault) = "set-default",
        Logs(MachineLogs) = "logs",
        Stop(MachineStop) = "stop",
        Delete(MachineDelete) = "delete",
    }
}

cli_args! {
    /// The user created inside a machine.
    pub struct MachineUserOptions {
        pub user: Option<String> = "--user",
        pub uid: Option<u32> = "--uid",
        pub gid: Option<u32> = "--gid",
        /// Defaults to `/home/<user>`.
        pub home: Option<String> = "--home",
    }
}

cli_args! {
    pub struct MachineCreate {
        pub name: Option<MachineId> = "--name",
        pub set_default: bool = "--set-default",
        pub no_boot: bool = "--no-boot",
        pub resources: ResourceOptions,
        pub home_mount: Option<HomeMount> = "--home-mount",
        pub virtualization: bool = "--virtualization",
        pub kernel: Option<PathBuf> = "--kernel",
        pub platform: PlatformOptions,
        pub user: MachineUserOptions,
        pub registry: RegistryOptions,
        pub progress: ProgressOptions,
        pub fetch: FetchOptions,
        pub image: ImageRef = positional,
    }
}

cli_args! {
    pub struct MachineRun {
        /// Defaults to the default machine.
        pub name: Option<MachineId> = "--name",
        pub detach: bool = "--detach",
        pub root: bool = "--root",
        pub process: ProcessOptions,
        /// Defaults to the login shell.
        pub executable: Option<String> = positional,
        pub args: Vec<String> = positional,
    }
}

cli_args! {
    pub struct MachineList {
        pub format: Option<MachineListFormat> = "--format",
        pub quiet: bool = "--quiet",
    }
}

cli_args! {
    pub struct MachineInspect {
        pub id: Option<MachineId> = positional,
    }
}

cli_args! {
    pub struct MachineSet {
        pub name: Option<MachineId> = "--name",
        pub settings: Vec<MachineSetting> = positional,
    }
}

cli_args! {
    pub struct MachineSetDefault {
        pub id: MachineId = positional,
    }
}

cli_args! {
    pub struct MachineLogs {
        pub boot: bool = "--boot",
        pub follow: bool = "--follow",
        pub lines: Option<u32> = "-n",
        pub id: Option<MachineId> = positional,
    }
}

cli_args! {
    pub struct MachineStop {
        pub progress: ProgressOptions,
        pub id: Option<MachineId> = positional,
    }
}

cli_args! {
    pub struct MachineDelete {
        pub progress: ProgressOptions,
        pub id: MachineId = positional,
    }
}
