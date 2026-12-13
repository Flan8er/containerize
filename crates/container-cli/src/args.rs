//! How typed values become command-line words.
//!
//! Three small traits decide how a field renders, chosen by its type:
//!
//! * [`ArgValue`] — a single value as one word (`"alpine:latest"`, `"8080:80"`).
//! * [`FlagValue`] — a field behind a flag: `bool` is a switch, `Option<T>`
//!   appears when set, `Vec<T>` repeats the flag, a plain `T` always appears.
//! * [`PositionalValue`] — a field given by position: `T`, `Option<T>`, `Vec<T>`.
//!
//! [`ToArgs`] is implemented by every command and option group.

use std::path::PathBuf;

use crate::schema::{Arity, FlagKind};

/// A command line under construction: the subcommand path (`image`, `pull`)
/// kept apart from the options and positionals that follow it.
///
/// Alongside the words it records what each one is ([`ArgItem`]), so the
/// capability check knows `--name` is a flag without re-parsing argv.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArgList {
    path: Vec<&'static str>,
    args: Vec<String>,
    items: Vec<ArgItem>,
}

/// What one part of an [`ArgList`] is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgItem {
    /// A flag with no value.
    Switch(String),
    /// A flag followed by its value.
    Option(String),
    /// A positional argument.
    Positional,
    /// A word passed through unchecked.
    Raw,
}

impl ArgList {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a subcommand word, such as `image`.
    pub fn subcommand(&mut self, name: &'static str) -> &mut Self {
        self.path.push(name);
        self
    }

    /// Appends a switch, such as `--rm`.
    pub fn flag(&mut self, name: &str) -> &mut Self {
        self.args.push(name.to_owned());
        self.items.push(ArgItem::Switch(name.to_owned()));
        self
    }

    /// Appends a flag and its value as two words: `--name web`.
    pub fn option(&mut self, name: &str, value: impl Into<String>) -> &mut Self {
        self.args.push(name.to_owned());
        self.args.push(value.into());
        self.items.push(ArgItem::Option(name.to_owned()));
        self
    }

    /// Appends a positional argument.
    pub fn arg(&mut self, value: impl Into<String>) -> &mut Self {
        self.args.push(value.into());
        self.items.push(ArgItem::Positional);
        self
    }

    /// Appends words as given, unchecked.
    pub fn extend<I, S>(&mut self, values: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for v in values {
            self.args.push(v.into());
            self.items.push(ArgItem::Raw);
        }
        self
    }

    /// The subcommand words, e.g. `["image", "pull"]`.
    pub fn path(&self) -> &[&'static str] {
        &self.path
    }

    /// Everything after the subcommand words.
    pub fn args(&self) -> &[String] {
        &self.args
    }

    /// What each flag, positional and raw word is, in order.
    pub fn items(&self) -> &[ArgItem] {
        &self.items
    }

    /// The full argv (without the program name). `global` options such as
    /// `--debug` go right after the subcommand path, where every
    /// subcommand accepts them; a command with no path gets none.
    pub fn to_argv(&self, global: &[&str]) -> Vec<String> {
        let mut argv: Vec<String> = self.path.iter().map(|s| (*s).to_owned()).collect();
        if !self.path.is_empty() {
            argv.extend(global.iter().map(|s| (*s).to_owned()));
        }
        argv.extend(self.args.iter().cloned());
        argv
    }
}

/// Anything that contributes words to a command line.
pub trait ToArgs {
    fn write_args(&self, out: &mut ArgList);

    fn to_arg_list(&self) -> ArgList {
        let mut out = ArgList::new();
        self.write_args(&mut out);
        out
    }
}

/// An optional group, such as `Option<KernelInstall>`, renders when set.
impl<T: ToArgs> ToArgs for Option<T> {
    fn write_args(&self, out: &mut ArgList) {
        if let Some(v) = self {
            v.write_args(out);
        }
    }
}

/// One value as one command-line word.
pub trait ArgValue {
    fn to_arg(&self) -> String;
}

/// A field that sits behind a flag.
pub trait FlagValue {
    const KIND: FlagKind;
    fn write_flag(&self, name: &'static str, out: &mut ArgList);
}

/// A field given by position.
pub trait PositionalValue {
    const ARITY: Arity;
    fn write_positional(&self, out: &mut ArgList);
}

impl FlagValue for bool {
    const KIND: FlagKind = FlagKind::Switch;
    fn write_flag(&self, name: &'static str, out: &mut ArgList) {
        if *self {
            out.flag(name);
        }
    }
}

impl<T: ArgValue> FlagValue for Option<T> {
    const KIND: FlagKind = FlagKind::Value { repeating: false };
    fn write_flag(&self, name: &'static str, out: &mut ArgList) {
        if let Some(v) = self {
            out.option(name, v.to_arg());
        }
    }
}

impl<T: ArgValue> FlagValue for Vec<T> {
    const KIND: FlagKind = FlagKind::Value { repeating: true };
    fn write_flag(&self, name: &'static str, out: &mut ArgList) {
        for v in self {
            out.option(name, v.to_arg());
        }
    }
}

impl<T: ArgValue> PositionalValue for Option<T> {
    const ARITY: Arity = Arity::Optional;
    fn write_positional(&self, out: &mut ArgList) {
        if let Some(v) = self {
            out.arg(v.to_arg());
        }
    }
}

impl<T: ArgValue> PositionalValue for Vec<T> {
    const ARITY: Arity = Arity::Many;
    fn write_positional(&self, out: &mut ArgList) {
        for v in self {
            out.arg(v.to_arg());
        }
    }
}

display_arg!(String, u8, u16, u32, u64, usize, i32, i64, f64);

impl ArgValue for PathBuf {
    fn to_arg(&self) -> String {
        self.to_string_lossy().into_owned()
    }
}
scalar_arg!(PathBuf);

/// Joins words into a line a POSIX shell would split back the same way,
/// quoting only where needed. For display; execution never goes through a shell.
pub fn shell_join<I, S>(words: I) -> String
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    words
        .into_iter()
        .map(|w| shell_quote(w.as_ref()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn shell_quote(word: &str) -> String {
    let safe = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=@,+%^".contains(c));
    if safe {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_only_when_needed() {
        assert_eq!(
            shell_join(["run", "--env", "A=b c", "it's", ""]),
            r#"run --env 'A=b c' 'it'\''s' ''"#
        );
    }

    #[test]
    fn global_flags_follow_the_path() {
        let mut list = ArgList::new();
        list.subcommand("image").subcommand("pull").arg("alpine");
        assert_eq!(
            list.to_argv(&["--debug"]),
            ["image", "pull", "--debug", "alpine"]
        );
    }
}
