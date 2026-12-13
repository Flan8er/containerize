//! What the installed `container` CLI actually accepts, read from its own
//! help dump (`container --experimental-dump-help`) at run time.
//!
//! * [`Capabilities::check`] tells whether one command will be accepted,
//!   looking only at the flags it actually sets.
//! * [`Capabilities::supports`] / [`Capabilities::supports_flag`] let the UI
//!   hide or grey out what the installed version lacks.
//! * [`Capabilities::audit`] compares the whole model against the CLI.
//!
//! There are no version numbers here: an older CLI simply lacks the newer
//! commands and flags, and a newer one shows up as gaps in the audit.

use std::collections::{BTreeSet, HashMap};
use std::fmt;

use serde::Deserialize;

use crate::args::{ArgItem, ToArgs};
use crate::command::Command;
use crate::schema::{Arity, CommandSchema, FlagKind};

/// Flags every command accepts that the model never emits itself.
const IGNORED_FLAGS: &[&str] = &["--help", "-h", "--version", "--debug"];

/// Subcommands in the dump that aren't real commands.
const IGNORED_COMMANDS: &[&str] = &["help", "default-command"];

/// The command tree of one installed CLI.
#[derive(Debug, Clone, Default)]
pub struct Capabilities {
    version: Option<String>,
    commands: HashMap<String, CliCommand>,
    /// Top-level names (plugins) that exist but couldn't be described.
    unverified: BTreeSet<String>,
}

/// One command as the CLI describes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliCommand {
    /// One-line description, e.g. "Run a container".
    pub help: Option<String>,
    /// Longer notes, when the CLI has any.
    pub discussion: Option<String>,
    pub options: Vec<CliOption>,
    pub positionals: Vec<CliPositional>,
    /// Whether it has subcommands of its own (a group such as `image`).
    pub is_group: bool,
    by_name: HashMap<String, usize>,
}

impl CliCommand {
    /// The option known by this name (`--name`, `-n`, …).
    pub fn option(&self, name: &str) -> Option<&CliOption> {
        self.by_name.get(name).map(|&i| &self.options[i])
    }
}

/// One flag or option, with every name it answers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliOption {
    pub names: Vec<String>,
    pub takes_value: bool,
    pub repeating: bool,
    /// The CLI's own description.
    pub help: Option<String>,
    /// What the CLI uses when it's not given.
    pub default_value: Option<String>,
    /// The CLI's placeholder for the value, e.g. `image` or `limit`.
    pub value_name: Option<String>,
    pub path_kind: Option<PathKind>,
}

/// The value is a path on the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathKind {
    File,
    Directory,
}

impl CliOption {
    /// The longest name, which is the most descriptive.
    pub fn display_name(&self) -> &str {
        self.names
            .iter()
            .max_by_key(|n| n.len())
            .map_or("", String::as_str)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliPositional {
    pub name: String,
    pub optional: bool,
    pub repeating: bool,
    pub help: Option<String>,
    pub default_value: Option<String>,
    pub path_kind: Option<PathKind>,
}

impl Capabilities {
    /// Parses the root dump: `container --experimental-dump-help`.
    pub fn from_dump(json: &str) -> Result<Self, serde_json::Error> {
        let dump: Dump = serde_json::from_str(json)?;
        let mut caps = Self::default();
        caps.insert(&mut Vec::new(), &dump.command);
        Ok(caps)
    }

    /// Adds a CLI plugin's dump (`…/plugins/build/bin/build
    /// --experimental-dump-help`) under its top-level name.
    pub fn add_plugin_dump(&mut self, name: &str, json: &str) -> Result<(), serde_json::Error> {
        let dump: Dump = serde_json::from_str(json)?;
        self.unverified.remove(name);
        self.insert(&mut vec![name.to_owned()], &dump.command);
        Ok(())
    }

    /// Records a top-level command that exists but couldn't be described.
    /// Commands under it pass every check.
    pub fn mark_unverified(&mut self, name: impl Into<String>) {
        self.unverified.insert(name.into());
    }

    pub fn set_version(&mut self, version: impl Into<String>) {
        self.version = Some(version.into());
    }

    /// The CLI version, when known (e.g. `1.7.1`).
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// Top-level names that exist but couldn't be described.
    pub fn unverified(&self) -> impl Iterator<Item = &str> {
        self.unverified.iter().map(String::as_str)
    }

    /// The command at this path, e.g. `["network", "create"]`.
    pub fn command(&self, path: &[&str]) -> Option<&CliCommand> {
        self.commands.get(&path.join(" "))
    }

    /// The CLI's description of a flag on a command.
    pub fn option(&self, path: &[&str], flag: &str) -> Option<&CliOption> {
        self.command(path)?.option(flag)
    }

    /// The CLI's description of the command's `index`th positional.
    pub fn positional(&self, path: &[&str], index: usize) -> Option<&CliPositional> {
        self.command(path)?.positionals.get(index)
    }

    /// Whether the command exists. `true` under an unverified plugin.
    pub fn supports(&self, path: &[&str]) -> bool {
        self.is_unverified(path) || self.command(path).is_some()
    }

    /// Whether the command exists and takes this flag. `true` under an
    /// unverified plugin.
    pub fn supports_flag(&self, path: &[&str], flag: &str) -> bool {
        self.is_unverified(path) || self.command(path).is_some_and(|c| c.option(flag).is_some())
    }

    /// Whether this command will be accepted, judged by the flags it sets.
    /// Raw words and `Command::Raw` are not checked.
    pub fn check(&self, cmd: &Command) -> Result<(), Unsupported> {
        let list = cmd.to_arg_list();
        let path = list.path();
        if path.is_empty() || self.is_unverified(path) {
            return Ok(());
        }
        let unsupported = |flags| Unsupported {
            path: path.iter().map(|s| (*s).to_owned()).collect(),
            flags,
            version: self.version.clone(),
        };
        let Some(spec) = self.command(path) else {
            return Err(unsupported(Vec::new()));
        };
        let mut missing: Vec<String> = Vec::new();
        for item in list.items() {
            if let ArgItem::Switch(name) | ArgItem::Option(name) = item
                && spec.option(name).is_none()
                && !missing.contains(name)
            {
                missing.push(name.clone());
            }
        }
        if missing.is_empty() {
            Ok(())
        } else {
            Err(unsupported(missing))
        }
    }

    /// Compares the model's schema with this CLI. See [`Audit`].
    pub fn audit(&self, schema: &[CommandSchema]) -> Audit {
        let mut audit = Audit::default();
        let mut modeled: BTreeSet<String> = BTreeSet::new();

        for cmd in schema {
            let key = cmd.path_string();
            modeled.insert(key.clone());
            if self.is_unverified(&cmd.path) {
                audit.unverified.push(key);
                continue;
            }
            let Some(cli) = self.commands.get(&key) else {
                audit
                    .missing
                    .push(Finding::new(&key, "command not in this CLI"));
                continue;
            };

            // Flags the model emits.
            let mut used = vec![false; cli.options.len()];
            for flag in &cmd.args.flags {
                let Some(&i) = cli.by_name.get(flag.name) else {
                    audit
                        .missing
                        .push(Finding::new(&key, format!("{} not in this CLI", flag.name)));
                    continue;
                };
                used[i] = true;
                let opt = &cli.options[i];
                match (flag.kind, opt.takes_value) {
                    (FlagKind::Switch, true) => audit.mismatches.push(Finding::new(
                        &key,
                        format!(
                            "{} is a switch in the model but takes a value in the CLI",
                            flag.name
                        ),
                    )),
                    (FlagKind::Value { .. }, false) => audit.mismatches.push(Finding::new(
                        &key,
                        format!(
                            "{} takes a value in the model but is a switch in the CLI",
                            flag.name
                        ),
                    )),
                    (FlagKind::Value { repeating: true }, true) if !opt.repeating => {
                        audit.mismatches.push(Finding::new(
                            &key,
                            format!(
                                "{} repeats in the model but the CLI takes it once",
                                flag.name
                            ),
                        ))
                    }
                    (FlagKind::Value { repeating: false }, true) if opt.repeating => {
                        audit.gaps.push(Finding::new(
                            &key,
                            format!(
                                "{} may repeat in the CLI but the model takes it once",
                                flag.name
                            ),
                        ))
                    }
                    _ => {}
                }
            }

            // Flags the CLI has that the model never emits.
            for (opt, used) in cli.options.iter().zip(used) {
                let ignored = opt
                    .names
                    .iter()
                    .any(|n| IGNORED_FLAGS.contains(&n.as_str()));
                if !used && !ignored {
                    audit.gaps.push(Finding::new(
                        &key,
                        format!("{} not modeled", opt.display_name()),
                    ));
                }
            }

            // Positionals, in order.
            let ours = &cmd.args.positionals;
            let theirs = &cli.positionals;
            let fits = ours.len() == theirs.len()
                && ours.iter().zip(theirs).all(|(o, t)| match o.arity {
                    Arity::Many => t.repeating,
                    Arity::Optional => t.optional && !t.repeating,
                    Arity::Required => !t.repeating,
                });
            if !fits {
                let describe_ours = ours
                    .iter()
                    .map(|p| match p.arity {
                        Arity::Required => format!("<{}>", p.name),
                        Arity::Optional => format!("[{}]", p.name),
                        Arity::Many => format!("<{}>...", p.name),
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                let describe_theirs = theirs
                    .iter()
                    .map(|p| {
                        let dots = if p.repeating { "..." } else { "" };
                        if p.optional {
                            format!("[{}]{dots}", p.name)
                        } else {
                            format!("<{}>{dots}", p.name)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                audit.mismatches.push(Finding::new(
                    &key,
                    format!("positionals: model `{describe_ours}`, CLI `{describe_theirs}`"),
                ));
            }
        }

        // Leaf commands the CLI has that the model doesn't.
        for (key, cli) in &self.commands {
            let ignored = key.is_empty()
                || cli.is_group
                || key.split(' ').any(|w| IGNORED_COMMANDS.contains(&w));
            if !ignored && !modeled.contains(key) {
                audit.gaps.push(Finding::new(key, "command not modeled"));
            }
        }

        audit.sort();
        audit
    }

    fn is_unverified(&self, path: &[impl AsRef<str>]) -> bool {
        path.first()
            .is_some_and(|p| self.unverified.contains(p.as_ref()))
    }

    fn insert(&mut self, path: &mut Vec<String>, cmd: &DumpCommand) {
        let mut spec = CliCommand {
            is_group: !cmd.subcommands.is_empty(),
            help: cmd.abstract_.clone().filter(|s| !s.is_empty()),
            discussion: cmd.discussion.clone().filter(|s| !s.is_empty()),
            ..CliCommand::default()
        };
        for arg in &cmd.arguments {
            let help = arg.abstract_.clone().filter(|s| !s.is_empty());
            let path_kind = arg
                .completion_kind
                .as_ref()
                .and_then(PathKind::from_completion);
            if arg.kind == "positional" {
                spec.positionals.push(CliPositional {
                    name: arg.value_name.clone().unwrap_or_default(),
                    optional: arg.is_optional,
                    repeating: arg.is_repeating,
                    help,
                    default_value: arg.default_value.clone(),
                    path_kind,
                });
                continue;
            }
            let names: Vec<String> = arg.names.iter().map(DumpName::render).collect();
            let index = spec.options.len();
            for n in &names {
                spec.by_name.insert(n.clone(), index);
            }
            spec.options.push(CliOption {
                names,
                takes_value: arg.kind == "option",
                repeating: arg.is_repeating,
                help,
                default_value: arg.default_value.clone(),
                value_name: arg.value_name.clone(),
                path_kind,
            });
        }
        self.commands.insert(path.join(" "), spec);

        for sub in &cmd.subcommands {
            path.push(sub.command_name.clone());
            self.insert(path, sub);
            path.pop();
        }
    }
}

/// A command the installed CLI won't accept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported {
    pub path: Vec<String>,
    /// The flags it lacks; empty when the whole command is missing.
    pub flags: Vec<String>,
    pub version: Option<String>,
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path.join(" ");
        let cli = match &self.version {
            Some(v) => format!("container {v}"),
            None => "the installed container CLI".to_owned(),
        };
        if self.flags.is_empty() {
            write!(f, "`{path}` isn't available in {cli}")
        } else {
            write!(
                f,
                "`{path}` doesn't accept {} in {cli}",
                self.flags.join(", ")
            )
        }
    }
}

impl std::error::Error for Unsupported {}

/// How the model and an installed CLI differ.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Audit {
    /// The model's shape is wrong for something both sides have, e.g. a
    /// flag the model treats as a switch but the CLI expects a value for.
    /// Always a model bug.
    pub mismatches: Vec<Finding>,
    /// The CLI has something the model can't produce yet.
    pub gaps: Vec<Finding>,
    /// The model has something this CLI lacks. Normal for an older CLI;
    /// [`Capabilities::check`] blocks these at run time.
    pub missing: Vec<Finding>,
    /// Modeled commands under a plugin that couldn't be described.
    pub unverified: Vec<String>,
}

impl Audit {
    fn sort(&mut self) {
        self.mismatches.sort();
        self.gaps.sort();
        self.missing.sort();
        self.unverified.sort();
    }
}

impl fmt::Display for Audit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sections = [
            ("Mismatches (model bugs)", &self.mismatches),
            ("Gaps (CLI has, model lacks)", &self.gaps),
            ("Missing (model has, CLI lacks)", &self.missing),
        ];
        for (title, findings) in sections {
            writeln!(f, "{title}: {}", findings.len())?;
            for finding in findings {
                writeln!(f, "  {finding}")?;
            }
        }
        if !self.unverified.is_empty() {
            writeln!(f, "Unverified: {}", self.unverified.join(", "))?;
        }
        Ok(())
    }
}

/// One difference, at one command.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub command: String,
    pub detail: String,
}

impl Finding {
    fn new(command: &str, detail: impl Into<String>) -> Self {
        Self {
            command: command.to_owned(),
            detail: detail.into(),
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.command, self.detail)
    }
}

// The parts of Swift Argument Parser's help dump this module reads.

#[derive(Deserialize)]
struct Dump {
    command: DumpCommand,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DumpCommand {
    command_name: String,
    #[serde(rename = "abstract")]
    abstract_: Option<String>,
    discussion: Option<String>,
    #[serde(default)]
    arguments: Vec<DumpArg>,
    #[serde(default)]
    subcommands: Vec<DumpCommand>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DumpArg {
    /// `flag`, `option` or `positional`.
    kind: String,
    #[serde(default)]
    names: Vec<DumpName>,
    #[serde(default)]
    is_optional: bool,
    #[serde(default)]
    is_repeating: bool,
    value_name: Option<String>,
    #[serde(rename = "abstract")]
    abstract_: Option<String>,
    default_value: Option<String>,
    completion_kind: Option<serde_json::Value>,
}

impl PathKind {
    /// `{"file": {...}}` or `{"directory": {}}` in the dump.
    fn from_completion(kind: &serde_json::Value) -> Option<Self> {
        let obj = kind.as_object()?;
        if obj.contains_key("file") {
            Some(Self::File)
        } else if obj.contains_key("directory") {
            Some(Self::Directory)
        } else {
            None
        }
    }
}

#[derive(Deserialize)]
struct DumpName {
    /// `long`, `short` or `longWithSingleDash`.
    kind: String,
    name: String,
}

impl DumpName {
    fn render(&self) -> String {
        match self.kind.as_str() {
            "long" => format!("--{}", self.name),
            _ => format!("-{}", self.name),
        }
    }
}
