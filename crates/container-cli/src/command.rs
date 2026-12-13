//! The root of the command tree.

use std::fmt;

use crate::args::{ArgList, ToArgs, shell_join};
use crate::container::*;
use crate::image::{BuilderCommand, ImageCommand};
use crate::machine::MachineCommand;
use crate::network::{NetworkCommand, RegistryCommand, VolumeCommand};
use crate::resource::{Container, Inspect, Prune};
use crate::schema::{CommandSchema, CommandTree};
use crate::system::{ClusterCommand, SystemCommand};

command_group! {
    /// Every `container` invocation the app can make.
    ///
    /// Any leaf converts into it with `.into()`, however deep it sits:
    /// `Command::from(ImagePull::new("alpine"))`.
    pub enum Command {
        Run(Run) = "run",
        Create(Create) = "create",
        Build(Build) = "build",
        Start(Start) = "start",
        Stop(Stop) = "stop",
        Kill(Kill) = "kill",
        Delete(Delete) = "delete",
        List(List) = "list",
        Exec(Exec) = "exec",
        Commit(Commit) = "commit",
        Export(Export) = "export",
        Clean(Clean) = "clean",
        Logs(Logs) = "logs",
        Inspect(Inspect<Container>) = "inspect",
        Stats(Stats) = "stats",
        Copy(CopyFiles) = "copy",
        Prune(Prune<Container>) = "prune",

        Image(ImageCommand) = "image",
        Builder(BuilderCommand) = "builder",
        Network(NetworkCommand) = "network",
        Volume(VolumeCommand) = "volume",
        Registry(RegistryCommand) = "registry",
        Machine(MachineCommand) = "machine",
        System(SystemCommand) = "system",
        Cluster(ClusterCommand) = "cluster",

        /// Arguments passed as given, for subcommands not modeled yet.
        Raw(RawArgs),
    }
}

impl Command {
    /// The subcommand words, e.g. `["system", "dns", "create"]`. Empty for `Raw`.
    pub fn path(&self) -> Vec<&'static str> {
        self.to_arg_list().path().to_vec()
    }

    /// The argv after the program name.
    pub fn argv(&self) -> Vec<String> {
        self.to_arg_list().to_argv(&[])
    }

    /// Every leaf command the model can produce, with every flag and
    /// positional it may emit.
    pub fn schema() -> Vec<CommandSchema> {
        let mut out = Vec::new();
        <Self as CommandTree>::collect(&mut Vec::new(), &mut out);
        out
    }
}

/// Renders as a shell line, e.g. `container run --rm alpine echo hi`.
impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let argv = self.argv();
        if argv.is_empty() {
            f.write_str("container")
        } else {
            write!(f, "container {}", shell_join(argv))
        }
    }
}

/// `container <args...>` with nothing checked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawArgs(pub Vec<String>);

impl RawArgs {
    pub fn new<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self(args.into_iter().map(Into::into).collect())
    }
}

impl ToArgs for RawArgs {
    fn write_args(&self, out: &mut ArgList) {
        out.extend(self.0.iter().cloned());
    }
}

impl crate::form::Editable for RawArgs {
    fn field_specs(&self) -> Vec<crate::form::FieldSpec> {
        vec![crate::form::FieldSpec {
            id: "args".into(),
            name: "args",
            groups: Vec::new(),
            flag: None,
            positional: None,
            raw: true,
            editor: crate::form::Editor::List { choices: None },
        }]
    }
    fn get(&self, id: &str) -> Option<crate::form::FieldValue> {
        (id == "args").then(|| crate::form::FieldValue::List(self.0.clone()))
    }
    fn set(&mut self, id: &str, value: crate::form::FieldValue) -> Option<Result<(), String>> {
        (id == "args").then(|| {
            self.0 = value.as_list().to_vec();
            Ok(())
        })
    }
}

/// Raw arguments have no schema to check.
impl CommandTree for RawArgs {
    fn collect(_path: &mut Vec<&'static str>, _out: &mut Vec<CommandSchema>) {}
}
