//! Reading and editing any command's fields generically, by id, as text.
//!
//! This is what lets a UI build a form for every command without code per
//! command: [`Editable::field_specs`] lists the fields (with the editor each
//! needs), and [`Editable::get`] / [`Editable::set`] move values in and out
//! as plain strings, parsed and validated by the field's own type.
//!
//! Field ids are dotted paths through option groups, e.g.
//! `config.management.publish` on `Run`.

use std::path::PathBuf;

use crate::types::*;

/// A field's value, in the shape an editor works with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    Bool(bool),
    Text(String),
    List(Vec<String>),
}

impl FieldValue {
    pub fn as_bool(&self) -> bool {
        matches!(self, Self::Bool(true))
    }

    pub fn as_text(&self) -> &str {
        match self {
            Self::Text(s) => s,
            _ => "",
        }
    }

    pub fn as_list(&self) -> &[String] {
        match self {
            Self::List(v) => v,
            _ => &[],
        }
    }
}

/// The editor a field needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Editor {
    /// An on/off switch.
    Toggle,
    /// One value. `required` fields have no "unset" state; `choices` lists
    /// the only accepted values.
    Text {
        required: bool,
        choices: Option<&'static [&'static str]>,
    },
    /// Any number of values.
    List {
        choices: Option<&'static [&'static str]>,
    },
}

/// One editable field of a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSpec {
    /// Dotted path, e.g. `config.management.publish`.
    pub id: String,
    /// The Rust field name, e.g. `publish`.
    pub name: &'static str,
    /// The option groups it sits in, outermost first, e.g. `["config", "management"]`.
    pub groups: Vec<&'static str>,
    /// The flag it renders as, if any.
    pub flag: Option<&'static str>,
    /// Its index among the command's positionals, if it is one.
    pub positional: Option<usize>,
    /// Passed through unchecked (`extra` arguments).
    pub raw: bool,
    pub editor: Editor,
}

/// A single value that round-trips through text.
pub trait TextValue: Sized {
    /// The only accepted values, when the set is closed.
    const CHOICES: Option<&'static [&'static str]> = None;
    fn to_text(&self) -> String;
    fn from_text(text: &str) -> Result<Self, String>;
}

/// A field's type: how it shows in an editor.
pub trait FormValue {
    const EDITOR: Editor;
    fn get(&self) -> FieldValue;
    fn set(&mut self, value: FieldValue) -> Result<(), String>;
}

impl FormValue for bool {
    const EDITOR: Editor = Editor::Toggle;

    fn get(&self) -> FieldValue {
        FieldValue::Bool(*self)
    }

    fn set(&mut self, value: FieldValue) -> Result<(), String> {
        *self = value.as_bool();
        Ok(())
    }
}

impl<T: TextValue> FormValue for Option<T> {
    const EDITOR: Editor = Editor::Text {
        required: false,
        choices: T::CHOICES,
    };

    fn get(&self) -> FieldValue {
        FieldValue::Text(self.as_ref().map(T::to_text).unwrap_or_default())
    }

    fn set(&mut self, value: FieldValue) -> Result<(), String> {
        let text = value.as_text().trim();
        *self = if text.is_empty() {
            None
        } else {
            Some(T::from_text(text)?)
        };
        Ok(())
    }
}

impl<T: TextValue> FormValue for Vec<T> {
    const EDITOR: Editor = Editor::List {
        choices: T::CHOICES,
    };

    fn get(&self) -> FieldValue {
        FieldValue::List(self.iter().map(T::to_text).collect())
    }

    fn set(&mut self, value: FieldValue) -> Result<(), String> {
        let mut items = Vec::new();
        for text in value.as_list() {
            let text = text.trim();
            if !text.is_empty() {
                items.push(T::from_text(text).map_err(|e| format!("{text}: {e}"))?);
            }
        }
        *self = items;
        Ok(())
    }
}

/// Implements `FormValue` for single-value types that implement `TextValue`.
macro_rules! form_scalar {
    ($($t:ty),* $(,)?) => {$(
        impl $crate::form::FormValue for $t {
            const EDITOR: $crate::form::Editor = $crate::form::Editor::Text {
                required: true,
                choices: <$t as $crate::form::TextValue>::CHOICES,
            };
            fn get(&self) -> $crate::form::FieldValue {
                $crate::form::FieldValue::Text($crate::form::TextValue::to_text(self))
            }
            fn set(&mut self, value: $crate::form::FieldValue) -> Result<(), String> {
                *self = $crate::form::TextValue::from_text(value.as_text().trim())?;
                Ok(())
            }
        }
    )*};
}
pub(crate) use form_scalar;

impl TextValue for String {
    fn to_text(&self) -> String {
        self.clone()
    }
    fn from_text(text: &str) -> Result<Self, String> {
        Ok(text.to_owned())
    }
}

impl TextValue for PathBuf {
    fn to_text(&self) -> String {
        self.to_string_lossy().into_owned()
    }
    fn from_text(text: &str) -> Result<Self, String> {
        Ok(PathBuf::from(text))
    }
}

macro_rules! number_text {
    ($($t:ty),*) => {$(
        impl TextValue for $t {
            fn to_text(&self) -> String {
                self.to_string()
            }
            fn from_text(text: &str) -> Result<Self, String> {
                text.parse().map_err(|_| "must be a number".to_owned())
            }
        }
    )*};
}
number_text!(u8, u16, u32, u64, usize, i32, i64, f64);

form_scalar!(String, PathBuf, u8, u16, u32, u64, usize, i32, i64, f64);

/// `FromStr` + `Display` types.
macro_rules! parsed_text {
    ($($t:ty),*) => {$(
        impl TextValue for $t {
            fn to_text(&self) -> String {
                self.to_string()
            }
            fn from_text(text: &str) -> Result<Self, String> {
                text.parse().map_err(|e: ParseValueError| e.to_string())
            }
        }
    )*};
}
parsed_text!(KeyValue, PortMapping, CopyPath, MachineSetting);
form_scalar!(KeyValue, PortMapping, CopyPath, MachineSetting);

/// A struct (or option group) whose fields can be listed and edited by id.
pub trait Form {
    fn fields(prefix: &str, groups: &[&'static str], out: &mut Vec<FieldSpec>);
    fn get_field(&self, id: &str) -> Option<FieldValue>;
    fn set_field(&mut self, id: &str, value: FieldValue) -> Option<Result<(), String>>;
}

/// Field access on a value, including enums of commands (which delegate to
/// whichever command they hold).
pub trait Editable {
    fn field_specs(&self) -> Vec<FieldSpec>;
    fn get(&self, id: &str) -> Option<FieldValue>;
    /// `None` when there is no such field; `Some(Err)` when the text doesn't
    /// parse as the field's type.
    fn set(&mut self, id: &str, value: FieldValue) -> Option<Result<(), String>>;
}

/// Builds a command from its subcommand path, with every field at its default.
pub trait FromPath: Sized {
    fn from_path(path: &[&str]) -> Option<Self>;
}

/// Renumbers positionals so each command's are 0, 1, 2… in order.
pub(crate) fn number_positionals(fields: &mut [FieldSpec]) {
    let mut next = 0;
    for f in fields.iter_mut() {
        if f.positional.is_some() {
            f.positional = Some(next);
            next += 1;
        }
    }
}
