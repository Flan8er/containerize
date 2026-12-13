//! Value types shared across commands: identifiers, flag values, and the few
//! structured values the CLI encodes as strings (`key=value`, port mappings).

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use crate::args::{ArgList, ToArgs};
use crate::schema::{ArgsSchema, Describe, FlagKind};

/// Text that doesn't parse as the value it was meant to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseValueError {
    pub kind: &'static str,
    pub input: String,
}

impl ParseValueError {
    pub fn new(kind: &'static str, input: impl Into<String>) -> Self {
        Self {
            kind,
            input: input.into(),
        }
    }
}

impl fmt::Display for ParseValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid {}: {:?}", self.kind, self.input)
    }
}

impl std::error::Error for ParseValueError {}

// ---------------------------------------------------------------------------
// Identifiers

newtype! {
    /// A container ID or name.
    ContainerId;
    /// An image reference, e.g. `docker.io/library/alpine:latest`.
    ImageRef;
    /// A network name.
    NetworkName;
    /// A volume name.
    VolumeName;
    /// A container machine ID.
    MachineId;
    /// A registry host, e.g. `ghcr.io`.
    RegistryServer;
    /// A local DNS domain, e.g. `test`.
    DomainName;
    /// `os/arch[/variant]`, e.g. `linux/arm64`.
    Platform;
    /// A size with an optional K/M/G/T/P suffix, e.g. `4G` or `512M`.
    MemorySize;
    /// A signal name or number, e.g. `SIGTERM`, `KILL` or `9`.
    Signal;
}

// ---------------------------------------------------------------------------
// Closed sets of flag values

value_enum! {
    /// `--format` for most list/inspect-style commands.
    pub enum Format { Json = "json", Table = "table", Yaml = "yaml", Toml = "toml" }
}

value_enum! {
    /// `--format` for `machine list`.
    pub enum MachineListFormat { Json = "json", Table = "table" }
}

value_enum! {
    /// `--format` for `system property list`.
    pub enum PropertyFormat { Json = "json", Toml = "toml" }
}

value_enum! {
    /// `--scheme` for registry connections.
    pub enum Scheme { Http = "http", Https = "https" }
}

value_enum! {
    /// `--progress` for image transfers and `run`.
    pub enum Progress {
        Auto = "auto",
        None = "none",
        Ansi = "ansi",
        Plain = "plain",
        Color = "color",
    }
}

value_enum! {
    /// `--progress` for `build`.
    pub enum BuildProgress { Auto = "auto", Plain = "plain", Tty = "tty" }
}

value_enum! {
    /// `--arch`.
    pub enum Arch { Arm64 = "arm64", Amd64 = "amd64" }
}

value_enum! {
    /// `--home-mount` for machines.
    pub enum HomeMount { ReadOnly = "ro", ReadWrite = "rw", None = "none" }
}

value_enum! {
    /// Port protocol in a `--publish` spec.
    pub enum Protocol { Tcp = "tcp", Udp = "udp" }
}

// ---------------------------------------------------------------------------
// Structured values

/// `key=value`, or a bare `key`. Used for `--env` (where a bare key inherits
/// the host's value), `--label`, `--build-arg`, `--option` and `--opt`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct KeyValue {
    pub key: String,
    pub value: Option<String>,
}

/// An environment variable for `--env`.
pub type EnvVar = KeyValue;
/// A label for `--label`.
pub type Label = KeyValue;

impl KeyValue {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: Some(value.into()),
        }
    }

    /// Just the key: for `--env`, the value is inherited from the host.
    pub fn bare(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: None,
        }
    }
}

impl fmt::Display for KeyValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.value {
            Some(v) => write!(f, "{}={}", self.key, v),
            None => f.write_str(&self.key),
        }
    }
}

impl FromStr for KeyValue {
    type Err = ParseValueError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.split_once('=') {
            Some(("", _)) => Err(ParseValueError::new("key=value", s)),
            Some((k, v)) => Ok(Self::new(k, v)),
            None if s.is_empty() => Err(ParseValueError::new("key=value", s)),
            None => Ok(Self::bare(s)),
        }
    }
}

/// `[host-ip:]host-port:container-port[/protocol]` for `--publish`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PortMapping {
    pub host_ip: Option<String>,
    pub host_port: u16,
    pub container_port: u16,
    pub protocol: Option<Protocol>,
}

impl PortMapping {
    pub fn new(host_port: u16, container_port: u16) -> Self {
        Self {
            host_ip: None,
            host_port,
            container_port,
            protocol: None,
        }
    }

    pub fn host_ip(mut self, ip: impl Into<String>) -> Self {
        self.host_ip = Some(ip.into());
        self
    }

    pub fn protocol(mut self, protocol: Protocol) -> Self {
        self.protocol = Some(protocol);
        self
    }
}

impl fmt::Display for PortMapping {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(ip) = &self.host_ip {
            write!(f, "{ip}:")?;
        }
        write!(f, "{}:{}", self.host_port, self.container_port)?;
        if let Some(p) = self.protocol {
            write!(f, "/{p}")?;
        }
        Ok(())
    }
}

impl FromStr for PortMapping {
    type Err = ParseValueError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseValueError::new("port mapping", s);
        let (spec, protocol) = match s.rsplit_once('/') {
            Some((spec, p)) => (spec, Some(p.parse::<Protocol>().map_err(|_| err())?)),
            None => (s, None),
        };
        // rsplitn keeps an IPv6 host such as `[::1]` in one piece.
        let mut parts = spec.rsplitn(3, ':');
        let container_port = parts.next().and_then(|p| p.parse().ok()).ok_or_else(err)?;
        let host_port = parts.next().and_then(|p| p.parse().ok()).ok_or_else(err)?;
        let host_ip = parts.next().map(str::to_owned);
        Ok(Self {
            host_ip,
            host_port,
            container_port,
            protocol,
        })
    }
}

/// One side of `container copy`: a host path, or `container-id:path`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CopyPath {
    Host(PathBuf),
    Container { id: ContainerId, path: String },
}

impl CopyPath {
    pub fn host(path: impl Into<PathBuf>) -> Self {
        Self::Host(path.into())
    }

    pub fn container(id: impl Into<ContainerId>, path: impl Into<String>) -> Self {
        Self::Container {
            id: id.into(),
            path: path.into(),
        }
    }
}

impl FromStr for CopyPath {
    type Err = ParseValueError;

    /// `container-id:/path` is a container path; anything else is a host path.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() {
            return Err(ParseValueError::new("path", s));
        }
        match s.split_once(':') {
            Some((id, path)) if !id.is_empty() && !id.contains('/') && !path.is_empty() => {
                Ok(Self::container(id, path))
            }
            _ => Ok(Self::host(s)),
        }
    }
}

impl Default for CopyPath {
    fn default() -> Self {
        Self::Host(PathBuf::new())
    }
}

impl fmt::Display for CopyPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Host(p) => write!(f, "{}", p.display()),
            Self::Container { id, path } => write!(f, "{id}:{path}"),
        }
    }
}

/// A `key=value` setting for `container machine set`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MachineSetting {
    Cpus(u32),
    Memory(MemorySize),
    HomeMount(HomeMount),
    Virtualization(bool),
    /// `None` clears the custom kernel.
    Kernel(Option<PathBuf>),
}

impl fmt::Display for MachineSetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cpus(n) => write!(f, "cpus={n}"),
            Self::Memory(m) => write!(f, "memory={m}"),
            Self::HomeMount(h) => write!(f, "home-mount={h}"),
            Self::Virtualization(b) => write!(f, "virtualization={b}"),
            Self::Kernel(Some(p)) => write!(f, "kernel={}", p.display()),
            Self::Kernel(None) => f.write_str("kernel="),
        }
    }
}

impl FromStr for MachineSetting {
    type Err = ParseValueError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseValueError::new("machine setting", s);
        let (key, value) = s.split_once('=').ok_or_else(err)?;
        Ok(match key {
            "cpus" => Self::Cpus(value.parse().map_err(|_| err())?),
            "memory" => Self::Memory(value.into()),
            "home-mount" => Self::HomeMount(value.parse().map_err(|_| err())?),
            "virtualization" => Self::Virtualization(value.parse().map_err(|_| err())?),
            "kernel" if value.is_empty() => Self::Kernel(None),
            "kernel" => Self::Kernel(Some(value.into())),
            _ => return Err(err()),
        })
    }
}

display_arg!(KeyValue, PortMapping, CopyPath, MachineSetting);

/// `--enable-kernel-install` / `--disable-kernel-install` for `system start`.
/// Leave it `None` to let the CLI prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelInstall {
    Enable,
    Disable,
}

impl ToArgs for KernelInstall {
    fn write_args(&self, out: &mut ArgList) {
        out.flag(match self {
            Self::Enable => "--enable-kernel-install",
            Self::Disable => "--disable-kernel-install",
        });
    }
}

/// Shown as one choice, `enable` / `disable`, empty to let the CLI prompt.
impl crate::form::Form for Option<KernelInstall> {
    fn fields(prefix: &str, groups: &[&'static str], out: &mut Vec<crate::form::FieldSpec>) {
        out.push(crate::form::FieldSpec {
            id: format!("{prefix}mode"),
            name: "kernel_install",
            // The caller added this field's own name as a group; drop it.
            groups: groups[..groups.len().saturating_sub(1)].to_vec(),
            flag: None,
            positional: None,
            raw: false,
            editor: crate::form::Editor::Text {
                required: false,
                choices: Some(&["enable", "disable"]),
            },
        });
    }

    fn get_field(&self, id: &str) -> Option<crate::form::FieldValue> {
        (id == "mode").then(|| {
            crate::form::FieldValue::Text(
                match self {
                    Some(KernelInstall::Enable) => "enable",
                    Some(KernelInstall::Disable) => "disable",
                    None => "",
                }
                .to_owned(),
            )
        })
    }

    fn set_field(
        &mut self,
        id: &str,
        value: crate::form::FieldValue,
    ) -> Option<Result<(), String>> {
        if id != "mode" {
            return None;
        }
        Some(match value.as_text() {
            "" => {
                *self = None;
                Ok(())
            }
            "enable" => {
                *self = Some(KernelInstall::Enable);
                Ok(())
            }
            "disable" => {
                *self = Some(KernelInstall::Disable);
                Ok(())
            }
            other => Err(format!("expected enable or disable, got {other:?}")),
        })
    }
}

impl Describe for KernelInstall {
    fn describe(schema: &mut ArgsSchema) {
        schema.flag("--enable-kernel-install", FlagKind::Switch);
        schema.flag("--disable-kernel-install", FlagKind::Switch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_mappings_round_trip() {
        for s in ["8080:80", "127.0.0.1:8080:80/tcp", "[::1]:53:53/udp"] {
            assert_eq!(s.parse::<PortMapping>().unwrap().to_string(), s);
        }
        assert!("80".parse::<PortMapping>().is_err());
        assert!("8080:80/sctp".parse::<PortMapping>().is_err());
    }

    #[test]
    fn key_values_parse() {
        assert_eq!(
            "A=b=c".parse::<KeyValue>().unwrap(),
            KeyValue::new("A", "b=c")
        );
        assert_eq!("HOME".parse::<KeyValue>().unwrap(), KeyValue::bare("HOME"));
        assert!("=x".parse::<KeyValue>().is_err());
    }

    #[test]
    fn value_enums_parse_their_words() {
        assert_eq!("ro".parse::<HomeMount>().unwrap(), HomeMount::ReadOnly);
        assert_eq!(Format::ALL.len(), 4);
        assert!("xml".parse::<Format>().is_err());
    }
}
