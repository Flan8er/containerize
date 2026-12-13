//! What the model can produce, as data: every command path with every flag
//! and positional it may emit. The macros generate it from the same field
//! declarations that render argv, so the two can't drift apart.
//!
//! [`Command::schema`](crate::Command::schema) lists every leaf command;
//! [`Capabilities::audit`](crate::Capabilities::audit) compares that list
//! against what an installed CLI accepts.

use std::fmt;

/// How a flag takes values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagKind {
    /// A switch with no value: `--rm`.
    Switch,
    /// Takes one value, `--name web`; `repeating` if it may appear more than once.
    Value { repeating: bool },
}

/// How many words a positional takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arity {
    Required,
    Optional,
    Many,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagSchema {
    pub name: &'static str,
    pub kind: FlagKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PositionalSchema {
    /// The Rust field name, for messages.
    pub name: &'static str,
    pub arity: Arity,
}

/// The arguments one command struct can produce.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArgsSchema {
    pub flags: Vec<FlagSchema>,
    pub positionals: Vec<PositionalSchema>,
    /// Has a `raw` field that passes words through unchecked.
    pub passthrough: bool,
}

impl ArgsSchema {
    pub fn flag(&mut self, name: &'static str, kind: FlagKind) {
        self.flags.push(FlagSchema { name, kind });
    }

    pub fn positional(&mut self, name: &'static str, arity: Arity) {
        self.positionals.push(PositionalSchema { name, arity });
    }
}

/// One leaf command: its subcommand path and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSchema {
    pub path: Vec<&'static str>,
    pub args: ArgsSchema,
}

impl CommandSchema {
    pub fn path_string(&self) -> String {
        self.path.join(" ")
    }
}

impl fmt::Display for CommandSchema {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.path_string())
    }
}

/// Describes the arguments a struct (or option group) can produce.
pub trait Describe {
    fn describe(schema: &mut ArgsSchema);

    fn args_schema() -> ArgsSchema {
        let mut schema = ArgsSchema::default();
        Self::describe(&mut schema);
        schema
    }
}

impl<T: Describe> Describe for Option<T> {
    fn describe(schema: &mut ArgsSchema) {
        T::describe(schema);
    }
}

/// Lists the leaf commands at and below a point in the command tree.
pub trait CommandTree {
    fn collect(path: &mut Vec<&'static str>, out: &mut Vec<CommandSchema>);
}

/// `CommandTree` for a leaf: records its own schema at `path`.
pub fn collect_leaf<T: Describe>(path: &[&'static str], out: &mut Vec<CommandSchema>) {
    out.push(CommandSchema {
        path: path.to_vec(),
        args: T::args_schema(),
    });
}
