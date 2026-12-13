//! The macros that keep each command and flag down to one line of code.
//!
//! * [`cli_args!`] — a struct of options/positionals plus its `ToArgs` impl.
//! * [`command_group!`] — an enum of subcommands plus `ToArgs` and `From` impls.
//! * [`value_enum!`] — a closed set of flag values (`--format json|table|…`).
//! * [`newtype!`] — a `String` newtype such as `ContainerId` or `ImageRef`.

/// Implements `FlagValue` and `PositionalValue` for types that implement `ArgValue`.
macro_rules! scalar_arg {
    ($($t:ty),* $(,)?) => {$(
        impl $crate::args::FlagValue for $t {
            const KIND: $crate::schema::FlagKind =
                $crate::schema::FlagKind::Value { repeating: false };
            fn write_flag(&self, name: &'static str, out: &mut $crate::args::ArgList) {
                out.option(name, $crate::args::ArgValue::to_arg(self));
            }
        }
        impl $crate::args::PositionalValue for $t {
            const ARITY: $crate::schema::Arity = $crate::schema::Arity::Required;
            fn write_positional(&self, out: &mut $crate::args::ArgList) {
                out.arg($crate::args::ArgValue::to_arg(self));
            }
        }
    )*};
}

/// Implements `ArgValue` through `Display`, then everything `scalar_arg!` does.
macro_rules! display_arg {
    ($($t:ty),* $(,)?) => {$(
        impl $crate::args::ArgValue for $t {
            fn to_arg(&self) -> String {
                self.to_string()
            }
        }
        scalar_arg!($t);
    )*};
}

/// Declares `String` newtypes that can be used as flag values and positionals.
///
/// ```ignore
/// newtype! {
///     /// A container ID or name.
///     ContainerId;
/// }
/// ```
macro_rules! newtype {
    ($( $(#[$m:meta])* $name:ident; )*) => {$(
        $(#[$m])*
        #[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }
        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }
        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }
        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(&self.0)
            }
        }
        display_arg!($name);

        impl $crate::form::TextValue for $name {
            fn to_text(&self) -> String {
                self.0.clone()
            }
            fn from_text(text: &str) -> Result<Self, String> {
                Ok(Self(text.to_owned()))
            }
        }
        $crate::form::form_scalar!($name);
    )*};
}

/// Declares an enum of the values a flag accepts, with `ALL` for UI pickers,
/// `as_str`, `Display` and `FromStr`.
///
/// ```ignore
/// value_enum! {
///     pub enum Scheme { Http = "http", Https = "https" }
/// }
/// ```
macro_rules! value_enum {
    (
        $(#[$m:meta])*
        $vis:vis enum $name:ident {
            $( $(#[$vm:meta])* $variant:ident = $value:literal ),+ $(,)?
        }
    ) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        $vis enum $name {
            $( $(#[$vm])* $variant, )+
        }

        impl $name {
            /// Every value, in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The word the CLI expects.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $( Self::$variant => $value, )+
                }
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl ::std::str::FromStr for $name {
            type Err = $crate::types::ParseValueError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::ALL
                    .iter()
                    .copied()
                    .find(|v| v.as_str() == s)
                    .ok_or_else(|| $crate::types::ParseValueError::new(stringify!($name), s))
            }
        }

        display_arg!($name);

        impl $crate::form::TextValue for $name {
            const CHOICES: Option<&'static [&'static str]> = Some(&[$($value),+]);
            fn to_text(&self) -> String {
                self.as_str().to_owned()
            }
            fn from_text(text: &str) -> Result<Self, String> {
                text.parse().map_err(|e: $crate::types::ParseValueError| e.to_string())
            }
        }
        $crate::form::form_scalar!($name);
    };
}

/// Declares a struct of command arguments and derives how it renders.
///
/// Each field says how it reaches the command line:
///
/// | field                                 | renders as                               |
/// |---------------------------------------|------------------------------------------|
/// | `rm: bool = "--rm"`                   | `--rm` when true                         |
/// | `name: Option<T> = "--name"`          | `--name <v>` when set                    |
/// | `env: Vec<T> = "--env"`               | `--env <v>` once per item                |
/// | `output: T = "--output"`              | `--output <v>` always                    |
/// | `image: T = positional`               | `<v>`, after every flag, in field order  |
/// | `extra: Vec<String> = raw`            | the words as given, among the flags      |
/// | `process: ProcessOptions` (no `=`)    | the nested group's own arguments         |
///
/// The struct derives `Debug, Clone, Default, PartialEq`, so every field type
/// must implement those.
macro_rules! cli_args {
    // How one field renders in the flags pass.
    (@flag $out:ident, $v:expr, positional) => {};
    (@flag $out:ident, $v:expr, raw) => {
        $out.extend($v.iter().cloned());
    };
    (@flag $out:ident, $v:expr, $flag:literal) => {
        $crate::args::FlagValue::write_flag(&$v, $flag, $out);
    };
    (@flag $out:ident, $v:expr) => {
        $crate::args::ToArgs::write_args(&$v, $out);
    };

    // How one field renders in the positionals pass.
    (@pos $out:ident, $v:expr, positional) => {
        $crate::args::PositionalValue::write_positional(&$v, $out);
    };
    (@pos $out:ident, $v:expr, $other:tt) => {};
    (@pos $out:ident, $v:expr) => {};

    // How one field appears in the schema.
    (@describe $s:ident, $field:ident, $ty:ty, positional) => {
        $s.positional(
            stringify!($field),
            <$ty as $crate::args::PositionalValue>::ARITY,
        );
    };
    (@describe $s:ident, $field:ident, $ty:ty, raw) => {
        $s.passthrough = true;
    };
    (@describe $s:ident, $field:ident, $ty:ty, $flag:literal) => {
        $s.flag($flag, <$ty as $crate::args::FlagValue>::KIND);
    };
    (@describe $s:ident, $field:ident, $ty:ty) => {
        <$ty as $crate::schema::Describe>::describe($s);
    };

    // How one field appears in a form.
    (@fields $out:ident, $prefix:ident, $groups:ident, $field:ident, $ty:ty $(, $kind:tt)?) => {
        cli_args!(@spec $out, $prefix, $groups, $field, $ty $(, $kind)?);
    };
    (@spec $out:ident, $prefix:ident, $groups:ident, $field:ident, $ty:ty, positional) => {
        $out.push(cli_args!(@leaf $prefix, $groups, $field, $ty, None, Some(0), false));
    };
    (@spec $out:ident, $prefix:ident, $groups:ident, $field:ident, $ty:ty, raw) => {
        $out.push(cli_args!(@leaf $prefix, $groups, $field, $ty, None, None, true));
    };
    (@spec $out:ident, $prefix:ident, $groups:ident, $field:ident, $ty:ty, $flag:literal) => {
        $out.push(cli_args!(@leaf $prefix, $groups, $field, $ty, Some($flag), None, false));
    };
    (@spec $out:ident, $prefix:ident, $groups:ident, $field:ident, $ty:ty) => {{
        let mut groups = $groups.to_vec();
        groups.push(stringify!($field));
        <$ty as $crate::form::Form>::fields(
            &format!("{}{}.", $prefix, stringify!($field)),
            &groups,
            $out,
        );
    }};
    (@leaf $prefix:ident, $groups:ident, $field:ident, $ty:ty, $flag:expr, $pos:expr, $raw:expr) => {
        $crate::form::FieldSpec {
            id: format!("{}{}", $prefix, stringify!($field)),
            name: stringify!($field),
            groups: $groups.to_vec(),
            flag: $flag,
            positional: $pos,
            raw: $raw,
            editor: <$ty as $crate::form::FormValue>::EDITOR,
        }
    };

    (@get $this:ident, $id:ident, $field:ident, $kind:tt) => {
        if $id == stringify!($field) {
            return Some($crate::form::FormValue::get(&$this.$field));
        }
    };
    (@get $this:ident, $id:ident, $field:ident) => {
        if let Some(rest) = $id.strip_prefix(concat!(stringify!($field), ".")) {
            return $crate::form::Form::get_field(&$this.$field, rest);
        }
    };
    (@set $this:ident, $id:ident, $value:ident, $field:ident, $kind:tt) => {
        if $id == stringify!($field) {
            return Some($crate::form::FormValue::set(&mut $this.$field, $value));
        }
    };
    (@set $this:ident, $id:ident, $value:ident, $field:ident) => {
        if let Some(rest) = $id.strip_prefix(concat!(stringify!($field), ".")) {
            return $crate::form::Form::set_field(&mut $this.$field, rest, $value);
        }
    };

    (
        $(#[$m:meta])*
        $vis:vis struct $name:ident {
            $(
                $(#[$fm:meta])*
                $fvis:vis $field:ident : $ty:ty $(= $kind:tt)?
            ),* $(,)?
        }
    ) => {
        $(#[$m])*
        #[derive(Debug, Clone, Default, PartialEq)]
        $vis struct $name {
            $( $(#[$fm])* $fvis $field: $ty, )*
        }

        impl $crate::args::ToArgs for $name {
            #[allow(unused_variables)]
            fn write_args(&self, out: &mut $crate::args::ArgList) {
                $( cli_args!(@flag out, self.$field $(, $kind)?); )*
                $( cli_args!(@pos out, self.$field $(, $kind)?); )*
            }
        }

        impl $crate::schema::Describe for $name {
            #[allow(unused_variables)]
            fn describe(schema: &mut $crate::schema::ArgsSchema) {
                $( cli_args!(@describe schema, $field, $ty $(, $kind)?); )*
            }
        }

        impl $crate::schema::CommandTree for $name {
            fn collect(
                path: &mut Vec<&'static str>,
                out: &mut Vec<$crate::schema::CommandSchema>,
            ) {
                $crate::schema::collect_leaf::<Self>(path, out);
            }
        }

        impl $crate::form::Form for $name {
            #[allow(unused_variables)]
            fn fields(
                prefix: &str,
                groups: &[&'static str],
                out: &mut Vec<$crate::form::FieldSpec>,
            ) {
                $( cli_args!(@fields out, prefix, groups, $field, $ty $(, $kind)?); )*
            }

            #[allow(unused_variables)]
            fn get_field(&self, id: &str) -> Option<$crate::form::FieldValue> {
                let this = self;
                $( cli_args!(@get this, id, $field $(, $kind)?); )*
                None
            }

            #[allow(unused_variables)]
            fn set_field(
                &mut self,
                id: &str,
                value: $crate::form::FieldValue,
            ) -> Option<Result<(), String>> {
                let this = self;
                $( cli_args!(@set this, id, value, $field $(, $kind)?); )*
                None
            }
        }

        impl $crate::form::Editable for $name {
            fn field_specs(&self) -> Vec<$crate::form::FieldSpec> {
                let mut out = Vec::new();
                <Self as $crate::form::Form>::fields("", &[], &mut out);
                $crate::form::number_positionals(&mut out);
                out
            }
            fn get(&self, id: &str) -> Option<$crate::form::FieldValue> {
                $crate::form::Form::get_field(self, id)
            }
            fn set(
                &mut self,
                id: &str,
                value: $crate::form::FieldValue,
            ) -> Option<Result<(), String>> {
                $crate::form::Form::set_field(self, id, value)
            }
        }

        impl $crate::form::FromPath for $name {
            fn from_path(path: &[&str]) -> Option<Self> {
                path.is_empty().then(Self::default)
            }
        }
    };
}

/// Declares an enum of subcommands.
///
/// Each variant wraps one type and names its CLI word (`List(ImageList) = "list"`).
/// A variant without `= "word"` passes its arguments through untouched.
///
/// Generates `ToArgs`, plus `From<Inner>` for the enum and for up to two
/// parent enums, so any leaf converts straight into the root `Command`:
///
/// ```ignore
/// command_group! {
///     pub enum DnsCommand in SystemCommand::Dns, Command::System {
///         Create(DnsCreate) = "create",
///     }
/// }
/// let cmd: Command = DnsCreate::default().into();
/// ```
macro_rules! command_group {
    (@name $out:ident) => {};
    (@name $out:ident $cmd:literal) => {
        $out.subcommand($cmd);
    };

    (@from_path $path:ident, $name:ident, $variant:ident, $inner:ty) => {};
    (@from_path $path:ident, $name:ident, $variant:ident, $inner:ty, $cmd:literal) => {
        if $path.first() == Some(&$cmd) {
            return <$inner as $crate::form::FromPath>::from_path(&$path[1..]).map($name::$variant);
        }
    };

    (@collect $path:ident, $out:ident, $inner:ty) => {
        <$inner as $crate::schema::CommandTree>::collect($path, $out);
    };
    (@collect $path:ident, $out:ident, $inner:ty, $cmd:literal) => {
        $path.push($cmd);
        <$inner as $crate::schema::CommandTree>::collect($path, $out);
        $path.pop();
    };

    // `From<Leaf> for Parent`, one level up.
    (@from $name:ident, $p1:ident :: $v1:ident;
        $( $(#[$vm:meta])* $variant:ident ( $inner:ty ) $(= $cmd:literal)? ),+ $(,)?
    ) => {
        $(
            impl From<$inner> for $p1 {
                fn from(c: $inner) -> Self {
                    $p1::$v1($name::$variant(c))
                }
            }
        )+
    };

    // `From<Leaf> for Grandparent`, two levels up.
    (@from2 $name:ident, $p1:ident :: $v1:ident, $p2:ident :: $v2:ident;
        $( $(#[$vm:meta])* $variant:ident ( $inner:ty ) $(= $cmd:literal)? ),+ $(,)?
    ) => {
        $(
            impl From<$inner> for $p2 {
                fn from(c: $inner) -> Self {
                    $p2::$v2($p1::$v1($name::$variant(c)))
                }
            }
        )+
    };

    (
        $(#[$m:meta])*
        $vis:vis enum $name:ident in $p1:ident :: $v1:ident, $p2:ident :: $v2:ident { $($body:tt)* }
    ) => {
        command_group!($(#[$m])* $vis enum $name { $($body)* });
        command_group!(@from $name, $p1::$v1; $($body)*);
        command_group!(@from2 $name, $p1::$v1, $p2::$v2; $($body)*);
    };

    (
        $(#[$m:meta])*
        $vis:vis enum $name:ident in $p1:ident :: $v1:ident { $($body:tt)* }
    ) => {
        command_group!($(#[$m])* $vis enum $name { $($body)* });
        command_group!(@from $name, $p1::$v1; $($body)*);
    };

    (
        $(#[$m:meta])*
        $vis:vis enum $name:ident {
            $( $(#[$vm:meta])* $variant:ident ( $inner:ty ) $(= $cmd:literal)? ),+ $(,)?
        }
    ) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq)]
        $vis enum $name {
            $( $(#[$vm])* $variant($inner), )+
        }

        impl $crate::args::ToArgs for $name {
            fn write_args(&self, out: &mut $crate::args::ArgList) {
                match self {
                    $(
                        $name::$variant(inner) => {
                            command_group!(@name out $($cmd)?);
                            $crate::args::ToArgs::write_args(inner, out);
                        }
                    )+
                }
            }
        }

        impl $crate::schema::CommandTree for $name {
            fn collect(
                path: &mut Vec<&'static str>,
                out: &mut Vec<$crate::schema::CommandSchema>,
            ) {
                $( command_group!(@collect path, out, $inner $(, $cmd)?); )+
            }
        }

        impl $crate::form::Editable for $name {
            fn field_specs(&self) -> Vec<$crate::form::FieldSpec> {
                match self {
                    $( $name::$variant(c) => $crate::form::Editable::field_specs(c), )+
                }
            }
            fn get(&self, id: &str) -> Option<$crate::form::FieldValue> {
                match self {
                    $( $name::$variant(c) => $crate::form::Editable::get(c, id), )+
                }
            }
            fn set(
                &mut self,
                id: &str,
                value: $crate::form::FieldValue,
            ) -> Option<Result<(), String>> {
                match self {
                    $( $name::$variant(c) => $crate::form::Editable::set(c, id, value), )+
                }
            }
        }

        impl $crate::form::FromPath for $name {
            fn from_path(path: &[&str]) -> Option<Self> {
                $( command_group!(@from_path path, $name, $variant, $inner $(, $cmd)?); )+
                None
            }
        }

        $(
            impl From<$inner> for $name {
                fn from(c: $inner) -> Self {
                    $name::$variant(c)
                }
            }
        )+
    };
}
