//! Commands that are identical across resource kinds, written once and
//! specialised by a marker type: `Inspect<Image>`, `Prune<Network>`, …

use std::fmt::Debug;
use std::marker::PhantomData;

use crate::args::{ArgList, ArgValue, PositionalValue, ToArgs};
use crate::form::{Editable, FieldSpec, FieldValue, FormValue, FromPath};
use crate::schema::{ArgsSchema, Arity, CommandSchema, CommandTree, Describe, collect_leaf};
use crate::types::{ContainerId, ImageRef, NetworkName, VolumeName};

/// A kind of thing the CLI manages.
pub trait Resource: Debug + Clone + Copy + Default + PartialEq + 'static {
    /// How one instance is named on the command line.
    type Id: ArgValue + crate::form::TextValue + Debug + Clone + PartialEq;
    /// Singular, lower-case label for UI text.
    const NAME: &'static str;
}

macro_rules! resource {
    ($($marker:ident => $id:ty, $name:literal;)*) => {$(
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
        pub struct $marker;
        impl Resource for $marker {
            type Id = $id;
            const NAME: &'static str = $name;
        }
    )*};
}

resource! {
    Container => ContainerId, "container";
    Image => ImageRef, "image";
    Network => NetworkName, "network";
    Volume => VolumeName, "volume";
}

/// `container [image|network|volume] inspect <ids>...`
#[derive(Debug, Clone, PartialEq)]
pub struct Inspect<R: Resource> {
    pub targets: Vec<R::Id>,
}

impl<R: Resource> Inspect<R> {
    pub fn new<I, T>(targets: I) -> Self
    where
        I: IntoIterator<Item = T>,
        T: Into<R::Id>,
    {
        Self {
            targets: targets.into_iter().map(Into::into).collect(),
        }
    }
}

impl<R: Resource> Default for Inspect<R> {
    fn default() -> Self {
        Self {
            targets: Vec::new(),
        }
    }
}

impl<R: Resource> ToArgs for Inspect<R> {
    fn write_args(&self, out: &mut ArgList) {
        self.targets.write_positional(out);
    }
}

impl<R: Resource> Describe for Inspect<R> {
    fn describe(schema: &mut ArgsSchema) {
        schema.positional("targets", Arity::Many);
    }
}

impl<R: Resource> Editable for Inspect<R> {
    fn field_specs(&self) -> Vec<FieldSpec> {
        vec![FieldSpec {
            id: "targets".into(),
            name: "targets",
            groups: Vec::new(),
            flag: None,
            positional: Some(0),
            raw: false,
            editor: <Vec<R::Id> as FormValue>::EDITOR,
        }]
    }
    fn get(&self, id: &str) -> Option<FieldValue> {
        (id == "targets").then(|| self.targets.get())
    }
    fn set(&mut self, id: &str, value: FieldValue) -> Option<Result<(), String>> {
        (id == "targets").then(|| self.targets.set(value))
    }
}

impl<R: Resource> FromPath for Inspect<R> {
    fn from_path(path: &[&str]) -> Option<Self> {
        path.is_empty().then(Self::default)
    }
}

impl<R: Resource> CommandTree for Inspect<R> {
    fn collect(path: &mut Vec<&'static str>, out: &mut Vec<CommandSchema>) {
        collect_leaf::<Self>(path, out);
    }
}

/// `container [network|volume] prune`: no arguments.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Prune<R: Resource>(PhantomData<R>);

impl<R: Resource> Prune<R> {
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<R: Resource> ToArgs for Prune<R> {
    fn write_args(&self, _out: &mut ArgList) {}
}

impl<R: Resource> Describe for Prune<R> {
    fn describe(_schema: &mut ArgsSchema) {}
}

impl<R: Resource> Editable for Prune<R> {
    fn field_specs(&self) -> Vec<FieldSpec> {
        Vec::new()
    }
    fn get(&self, _id: &str) -> Option<FieldValue> {
        None
    }
    fn set(&mut self, _id: &str, _value: FieldValue) -> Option<Result<(), String>> {
        None
    }
}

impl<R: Resource> FromPath for Prune<R> {
    fn from_path(path: &[&str]) -> Option<Self> {
        path.is_empty().then(Self::new)
    }
}

impl<R: Resource> CommandTree for Prune<R> {
    fn collect(path: &mut Vec<&'static str>, out: &mut Vec<CommandSchema>) {
        collect_leaf::<Self>(path, out);
    }
}
