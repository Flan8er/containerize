//! What `--format json` commands print, as Rust types.
//!
//! Shapes follow the CLI's own Codable types (apple/container 1.7.1,
//! `Sources/ContainerResource/...`). Parsing is deliberately lenient: every
//! field has a default, unknown fields are ignored, and each item keeps its
//! raw JSON, so a newer CLI that adds or moves fields still loads.

use std::collections::BTreeMap;
use std::ops::Deref;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// An item plus the JSON it came from (for "Inspect" views).
#[derive(Debug, Clone, PartialEq)]
pub struct WithRaw<T> {
    pub data: T,
    pub raw: Value,
}

impl<T> Deref for WithRaw<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.data
    }
}

/// Parses a JSON array, keeping each element's raw JSON. Elements that don't
/// fit `T` are skipped rather than failing the whole list.
pub fn parse_list<T: DeserializeOwned>(json: &str) -> Result<Vec<WithRaw<T>>, serde_json::Error> {
    let items: Vec<Value> = serde_json::from_str(json.trim())?;
    Ok(items
        .into_iter()
        .filter_map(|raw| {
            let data = serde_json::from_value(raw.clone()).ok()?;
            Some(WithRaw { data, raw })
        })
        .collect())
}

pub fn parse<T: DeserializeOwned>(json: &str) -> Result<T, serde_json::Error> {
    serde_json::from_str(json.trim())
}

pub type Labels = BTreeMap<String, String>;

// ---------------------------------------------------------------------------
// Containers: `list --all --format json`, `builder status --format json`

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContainerInfo {
    pub id: String,
    pub status: ContainerStatus,
    pub configuration: ContainerConfiguration,
}

impl ContainerInfo {
    pub fn is_running(&self) -> bool {
        self.status.state == "running"
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContainerStatus {
    /// `running`, `stopped`, `stopping` or `unknown`.
    pub state: String,
    pub networks: Vec<NetworkAttachment>,
    pub started_date: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NetworkAttachment {
    pub network: String,
    pub hostname: Option<String>,
    pub ipv4_address: Option<String>,
    pub ipv4_gateway: Option<String>,
    pub ipv6_address: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContainerConfiguration {
    pub id: String,
    pub image: ImageDescription,
    pub init_process: ProcessConfiguration,
    pub labels: Labels,
    pub mounts: Vec<Value>,
    pub networks: Vec<NetworkConfigurationRef>,
    pub published_ports: Vec<PublishedPort>,
    pub published_sockets: Vec<Value>,
    pub platform: Platform,
    pub resources: Resources,
    pub creation_date: Option<String>,
    pub rosetta: bool,
    pub read_only: bool,
    pub ssh: bool,
    pub use_init: bool,
    pub virtualization: bool,
    pub cap_add: Vec<String>,
    pub cap_drop: Vec<String>,
    pub runtime_handler: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ImageDescription {
    pub reference: String,
    pub descriptor: Descriptor,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Descriptor {
    pub media_type: String,
    pub digest: String,
    pub size: u64,
    pub annotations: Labels,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProcessConfiguration {
    pub executable: String,
    pub arguments: Vec<String>,
    pub environment: Vec<String>,
    pub working_directory: String,
    pub terminal: bool,
}

impl ProcessConfiguration {
    /// The command line as one string, e.g. `node server.js`.
    pub fn command_line(&self) -> String {
        std::iter::once(self.executable.as_str())
            .chain(self.arguments.iter().map(String::as_str))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NetworkConfigurationRef {
    pub network: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PublishedPort {
    pub host_address: Option<String>,
    pub host_port: u16,
    pub container_port: u16,
    pub proto: Option<String>,
    pub count: Option<u16>,
}

impl PublishedPort {
    /// `8080→80/tcp`, with a range when `count` > 1.
    pub fn label(&self) -> String {
        let count = self.count.unwrap_or(1).max(1);
        let range = |start: u16| {
            if count > 1 {
                format!("{start}-{}", start.saturating_add(count - 1))
            } else {
                start.to_string()
            }
        };
        let proto = self.proto.as_deref().unwrap_or("tcp");
        format!(
            "{}→{}/{proto}",
            range(self.host_port),
            range(self.container_port)
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Platform {
    pub architecture: String,
    pub os: String,
    pub variant: Option<String>,
}

impl Platform {
    pub fn label(&self) -> String {
        let mut s = format!("{}/{}", self.os, self.architecture);
        if let Some(v) = &self.variant {
            s.push('/');
            s.push_str(v);
        }
        s
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Resources {
    pub cpus: u32,
    pub memory_in_bytes: u64,
}

// ---------------------------------------------------------------------------
// Images: `image list --format json`, `image inspect`

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ImageInfo {
    /// Digest hex, without `sha256:`.
    pub id: String,
    pub configuration: ImageConfiguration,
    pub variants: Vec<ImageVariant>,
}

impl ImageInfo {
    pub fn reference(&self) -> &str {
        &self.configuration.name
    }

    /// Total size of every platform variant.
    pub fn size(&self) -> u64 {
        self.variants.iter().map(|v| v.size).sum()
    }

    pub fn platforms(&self) -> Vec<String> {
        self.variants
            .iter()
            .map(|v| v.platform.label())
            .filter(|p| p != "unknown/unknown")
            .collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ImageConfiguration {
    pub name: String,
    pub creation_date: Option<String>,
    pub descriptor: Descriptor,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ImageVariant {
    pub platform: Platform,
    pub digest: String,
    pub size: u64,
}

// ---------------------------------------------------------------------------
// Networks: `network list --format json`

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NetworkInfo {
    pub id: String,
    pub configuration: NetworkConfiguration,
    pub status: Option<NetworkStatus>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NetworkConfiguration {
    pub name: String,
    pub creation_date: Option<String>,
    /// `nat` or `hostOnly`.
    pub mode: String,
    pub ipv4_subnet: Option<String>,
    pub ipv6_subnet: Option<String>,
    pub labels: Labels,
    pub plugin: String,
    pub options: Labels,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NetworkStatus {
    pub ipv4_subnet: Option<String>,
    pub ipv4_gateway: Option<String>,
    pub ipv6_subnet: Option<String>,
}

// ---------------------------------------------------------------------------
// Volumes: `volume list --format json`

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VolumeInfo {
    pub id: String,
    pub configuration: VolumeConfiguration,
}

impl VolumeInfo {
    pub fn is_anonymous(&self) -> bool {
        self.configuration
            .labels
            .contains_key("com.apple.container.resource.anonymous")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VolumeConfiguration {
    pub name: String,
    pub driver: String,
    pub format: String,
    pub source: String,
    pub creation_date: Option<String>,
    pub labels: Labels,
    pub options: Labels,
    pub size_in_bytes: Option<u64>,
}

// ---------------------------------------------------------------------------
// Registries: `registry list --format json`

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RegistryInfo {
    pub id: String,
    pub name: String,
    pub username: String,
    pub creation_date: Option<String>,
    pub modification_date: Option<String>,
}

// ---------------------------------------------------------------------------
// Machines: `machine list --format json`

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MachineInfo {
    pub id: String,
    /// `running`, `stopped`, `stopping` or `unknown`.
    pub status: String,
    pub default: bool,
    pub ip_address: Option<String>,
    pub cpus: u32,
    /// Bytes.
    pub memory: u64,
    pub disk_size: Option<u64>,
    pub created_date: Option<String>,
}

// ---------------------------------------------------------------------------
// Stats: `stats --format json` (running containers only, ~2 s to sample)

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContainerStats {
    pub id: String,
    pub cpu_usage_usec: Option<u64>,
    pub memory_usage_bytes: Option<u64>,
    pub memory_limit_bytes: Option<u64>,
    pub network_rx_bytes: Option<u64>,
    pub network_tx_bytes: Option<u64>,
    pub block_read_bytes: Option<u64>,
    pub block_write_bytes: Option<u64>,
    pub num_processes: Option<u64>,
    /// Fraction of one core: 1.0 = one full core.
    pub cpu_utilization: Option<f64>,
}

// ---------------------------------------------------------------------------
// System: `system status --format json`, `system df --format json`

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SystemStatusInfo {
    /// `running`, `not running` or `unregistered`.
    pub status: String,
    pub client: Option<BuildInfo>,
    pub server: Option<BuildInfo>,
    pub host: Option<HostInfo>,
    pub paths: Option<SystemPaths>,
    pub resources: Option<SystemResources>,
}

impl SystemStatusInfo {
    pub fn is_running(&self) -> bool {
        self.status == "running"
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BuildInfo {
    pub version: String,
    pub build: String,
    pub commit: String,
    pub app_name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HostInfo {
    pub architecture: String,
    pub operating_system: String,
    pub cpus: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SystemPaths {
    pub app_root: String,
    pub install_root: String,
    pub log_root: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SystemResources {
    pub containers_total: u32,
    pub containers_running: u32,
    pub images: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DiskUsage {
    pub images: ResourceUsage,
    pub containers: ResourceUsage,
    pub volumes: ResourceUsage,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ResourceUsage {
    pub total: u64,
    pub active: u64,
    pub size_in_bytes: u64,
    pub reclaimable: u64,
}

/// `1.2 GB`, `340 MB`, `12 KB`.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lenient_parsing_keeps_raw_and_skips_misfits() {
        let json = r#"[
            {"id":"web","status":{"state":"running"},"configuration":{
                "image":{"reference":"nginx"},
                "publishedPorts":[{"hostPort":8080,"containerPort":80,"proto":"tcp"}],
                "somethingNew":true}},
            {"id": 42}
        ]"#;
        let list = parse_list::<ContainerInfo>(json).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].is_running());
        assert_eq!(
            list[0].configuration.published_ports[0].label(),
            "8080→80/tcp"
        );
        assert_eq!(list[0].raw["configuration"]["somethingNew"], true);
    }

    #[test]
    fn status_and_sizes() {
        let s: SystemStatusInfo = parse(r#"{"status":"not running"}"#).unwrap();
        assert!(!s.is_running());
        assert_eq!(format_bytes(999), "999 B");
        assert_eq!(format_bytes(1_234_567), "1.2 MB");
        assert_eq!(format_bytes(250_000_000_000), "250 GB");
    }
}
