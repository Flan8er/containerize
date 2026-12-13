//! `container image …` and `container builder …`

use std::path::PathBuf;

use crate::command::Command;
use crate::options::*;
use crate::resource::{Image, Inspect};
use crate::types::*;

command_group! {
    /// `container image <subcommand>`
    pub enum ImageCommand in Command::Image {
        List(ImageList) = "list",
        Pull(ImagePull) = "pull",
        Push(ImagePush) = "push",
        Save(ImageSave) = "save",
        Load(ImageLoad) = "load",
        Tag(ImageTag) = "tag",
        Delete(ImageDelete) = "delete",
        Prune(ImagePrune) = "prune",
        Inspect(Inspect<Image>) = "inspect",
    }
}

cli_args! {
    pub struct ImageList {
        pub output: ListOutput,
        pub verbose: bool = "--verbose",
    }
}

cli_args! {
    pub struct ImagePull {
        pub registry: RegistryOptions,
        pub progress: ProgressOptions,
        pub fetch: FetchOptions,
        pub platform: PlatformOptions,
        pub reference: ImageRef = positional,
    }
}

impl ImagePull {
    pub fn new(reference: impl Into<ImageRef>) -> Self {
        Self {
            reference: reference.into(),
            ..Self::default()
        }
    }
}

cli_args! {
    pub struct ImagePush {
        pub registry: RegistryOptions,
        pub progress: ProgressOptions,
        pub platform: PlatformOptions,
        pub reference: ImageRef = positional,
    }
}

cli_args! {
    pub struct ImageSave {
        pub platform: PlatformOptions,
        /// Required: the tar file to write.
        pub output: PathBuf = "--output",
        pub references: Vec<ImageRef> = positional,
    }
}

cli_args! {
    pub struct ImageLoad {
        /// Required: the tar file to read.
        pub input: PathBuf = "--input",
        pub force: bool = "--force",
    }
}

cli_args! {
    pub struct ImageTag {
        pub source: ImageRef = positional,
        pub target: ImageRef = positional,
    }
}

cli_args! {
    pub struct ImageDelete {
        pub all: bool = "--all",
        /// Ignore images that don't exist.
        pub force: bool = "--force",
        pub images: Vec<ImageRef> = positional,
    }
}

cli_args! {
    pub struct ImagePrune {
        /// Remove all unused images, not just dangling ones.
        pub all: bool = "--all",
    }
}

command_group! {
    /// `container builder <subcommand>`
    pub enum BuilderCommand in Command::Builder {
        Start(BuilderStart) = "start",
        Status(BuilderStatus) = "status",
        Stop(BuilderStop) = "stop",
        Delete(BuilderDelete) = "delete",
    }
}

cli_args! {
    pub struct BuilderStart {
        pub resources: ResourceOptions,
        pub dns: DnsOptions,
    }
}

cli_args! {
    pub struct BuilderStatus {
        pub output: ListOutput,
    }
}

cli_args! {
    pub struct BuilderStop {}
}

cli_args! {
    pub struct BuilderDelete {
        pub force: bool = "--force",
    }
}
