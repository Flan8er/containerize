//! Plain-language presentation for commands and fields.
//!
//! Nothing here is required for a command to work in the UI: forms are
//! generated from the command model and the installed CLI. This only adds
//! friendlier titles, sensible ordering, labels and examples. A command or
//! field missing from these tables still shows, with its CLI help text.

use container_cli::form::{Editable, FieldSpec, FieldValue};
use container_cli::Command;

/// Data the app keeps loaded, refreshed after commands that change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Status,
    Containers,
    Stats,
    Images,
    Networks,
    Volumes,
    Registries,
    Machines,
    Builder,
    Dns,
    Disk,
    Properties,
}

impl Kind {
    pub const ALL: [Kind; 12] = [
        Kind::Status,
        Kind::Containers,
        Kind::Stats,
        Kind::Images,
        Kind::Networks,
        Kind::Volumes,
        Kind::Registries,
        Kind::Machines,
        Kind::Builder,
        Kind::Dns,
        Kind::Disk,
        Kind::Properties,
    ];
}

#[derive(Debug, Clone, Copy)]
pub struct CommandInfo {
    /// Sheet title, e.g. "Run a container".
    pub title: &'static str,
    /// The submit button, e.g. "Run".
    pub verb: &'static str,
    /// Fields shown first; everything else sits under "More options".
    pub essentials: &'static [&'static str],
    /// Ask before running.
    pub destructive: bool,
    /// Needs an administrator password.
    pub admin: bool,
}

const fn info(title: &'static str, verb: &'static str, essentials: &'static [&'static str]) -> CommandInfo {
    CommandInfo { title, verb, essentials, destructive: false, admin: false }
}

const fn danger(title: &'static str, verb: &'static str, essentials: &'static [&'static str]) -> CommandInfo {
    CommandInfo { title, verb, essentials, destructive: true, admin: false }
}

pub fn command_info(path: &[&str]) -> CommandInfo {
    match path.join(" ").as_str() {
        "run" => info(
            "Run a container",
            "Run",
            &[
                "image",
                "config.management.name",
                "config.management.publish",
                "config.process.env",
                "config.management.volumes",
                "args",
                "config.management.detach",
                "config.management.rm",
            ],
        ),
        "create" => info(
            "Create a container",
            "Create",
            &[
                "image",
                "config.management.name",
                "config.management.publish",
                "config.process.env",
                "config.management.volumes",
                "args",
            ],
        ),
        "build" => info("Build an image", "Build", &["context", "tags", "file", "build_args", "no_cache"]),
        "start" => info("Start a container", "Start", &["id"]),
        "stop" => info("Stop containers", "Stop", &["ids", "all", "time", "signal"]),
        "kill" => danger("Kill containers", "Kill", &["ids", "all", "signal"]),
        "delete" => danger("Delete containers", "Delete", &["ids", "all", "force"]),
        "list" => info("List containers", "List", &["all", "labels"]),
        "exec" => info("Run a command in a container", "Run", &["id", "args", "detach", "process.workdir", "process.user"]),
        "commit" => info("Save a container as an image", "Save image", &["id", "reference"]),
        "export" => info("Export a container's files", "Export", &["id", "output"]),
        "clean" => danger("Clean up containers", "Clean up", &["ids"]),
        "logs" => info("Container logs", "Show logs", &["id", "follow", "lines", "boot"]),
        "inspect" => info("Inspect containers", "Inspect", &["targets"]),
        "stats" => info("Container resource usage", "Show usage", &["ids", "no_stream"]),
        "copy" => info("Copy files", "Copy", &["source", "destination"]),
        "prune" => danger("Remove stopped containers", "Remove", &[]),

        "image list" => info("List images", "List", &[]),
        "image pull" => info("Pull an image", "Pull", &["reference", "platform.platform"]),
        "image push" => info("Push an image", "Push", &["reference"]),
        "image save" => info("Save images to a file", "Save", &["references", "output"]),
        "image load" => info("Load images from a file", "Load", &["input", "force"]),
        "image tag" => info("Tag an image", "Tag", &["source", "target"]),
        "image delete" => danger("Delete images", "Delete", &["images", "all", "force"]),
        "image prune" => danger("Remove unused images", "Remove", &["all"]),
        "image inspect" => info("Inspect images", "Inspect", &["targets"]),

        "builder start" => info("Start the image builder", "Start", &["resources.cpus", "resources.memory"]),
        "builder status" => info("Image builder status", "Check", &[]),
        "builder stop" => info("Stop the image builder", "Stop", &[]),
        "builder delete" => danger("Delete the image builder", "Delete", &["force"]),

        "network create" => info("Create a network", "Create", &["name", "subnet", "subnet_v6", "internal", "labels"]),
        "network delete" => danger("Delete networks", "Delete", &["names", "all"]),
        "network prune" => danger("Remove unused networks", "Remove", &[]),
        "network list" => info("List networks", "List", &[]),
        "network inspect" => info("Inspect networks", "Inspect", &["targets"]),

        "volume create" => info("Create a volume", "Create", &["name", "size", "labels", "options"]),
        "volume delete" => danger("Delete volumes", "Delete", &["names", "all"]),
        "volume prune" => danger("Remove unused volumes", "Remove", &[]),
        "volume list" => info("List volumes", "List", &[]),
        "volume inspect" => info("Inspect volumes", "Inspect", &["targets"]),

        "registry login" => info("Sign in to a registry", "Sign in", &["server", "username"]),
        "registry logout" => danger("Sign out of a registry", "Sign out", &["server"]),
        "registry list" => info("Registry sign-ins", "List", &[]),

        "machine create" => info(
            "Create a machine",
            "Create",
            &["image", "name", "resources.cpus", "resources.memory", "home_mount", "set_default"],
        ),
        "machine run" => info("Open a shell in a machine", "Open", &["name", "executable", "args", "root"]),
        "machine list" => info("List machines", "List", &[]),
        "machine inspect" => info("Inspect a machine", "Inspect", &["id"]),
        "machine set" => info("Change machine settings", "Apply", &["name", "settings"]),
        "machine set-default" => info("Make a machine the default", "Make default", &["id"]),
        "machine logs" => info("Machine logs", "Show logs", &["id", "follow", "lines", "boot"]),
        "machine stop" => info("Stop a machine", "Stop", &["id"]),
        "machine delete" => danger("Delete a machine", "Delete", &["id"]),

        "system start" => info("Start container services", "Start", &["kernel_install.mode", "timeout"]),
        "system stop" => danger("Stop container services", "Stop", &[]),
        "system status" => info("Service status", "Check", &[]),
        "system version" => info("Version", "Show", &[]),
        "system logs" => info("Service logs", "Show logs", &["follow", "last"]),
        "system df" => info("Disk usage", "Show", &[]),
        "system dns create" => CommandInfo { admin: true, ..info("Add a local domain", "Add", &["domain", "localhost"]) },
        "system dns delete" => CommandInfo { admin: true, ..danger("Remove a local domain", "Remove", &["domain"]) },
        "system dns list" => info("Local domains", "List", &[]),
        "system kernel set" => info(
            "Set the Linux kernel",
            "Apply",
            &["recommended", "binary", "tar", "digest", "arch", "force"],
        ),
        "system property list" => info("System properties", "Show", &[]),

        "cluster create" => info(
            "Create a Kubernetes cluster",
            "Create",
            &["name", "workers", "resources.cpus", "resources.memory"],
        ),
        "cluster delete" => danger("Delete a Kubernetes cluster", "Delete", &["name"]),
        "cluster list" => info("List Kubernetes clusters", "List", &[]),
        "cluster write-config" => info("Write a kubeconfig", "Write", &["name", "kubeconfig"]),

        _ => info("", "Run", &[]),
    }
}

/// A title for any command, falling back to its words: `image pull` → "Image pull".
pub fn command_title(path: &[&str]) -> String {
    let title = command_info(path).title;
    if title.is_empty() {
        humanize(&path.join(" "))
    } else {
        title.to_owned()
    }
}

/// Names for the areas of the command tree.
pub fn area_title(first: &str) -> &'static str {
    match first {
        "image" => "Images",
        "builder" => "Image builder",
        "network" => "Networks",
        "volume" => "Volumes",
        "registry" => "Registries",
        "machine" => "Machines",
        "system" => "System",
        "cluster" => "Kubernetes clusters",
        _ => "Containers",
    }
}

/// The heading for the option group a field sits in.
pub fn section_title(groups: &[&str]) -> &'static str {
    match groups.last().copied() {
        Some("process") => "Process",
        Some("resources") => "CPU & memory",
        Some("management") => "Container",
        Some("dns") => "DNS",
        Some("platform") => "Platform",
        Some("registry") => "Registry",
        Some("fetch") => "Downloads",
        Some("progress") => "Progress",
        Some("output") => "Output",
        Some("user") => "Machine user",
        _ => "Options",
    }
}

/// The label for a field.
pub fn field_label(path: &[&str], spec: &FieldSpec) -> String {
    let in_machine = path.first() == Some(&"machine");
    let label = match spec.name {
        "image" => "Image",
        "args" if path == ["exec"] => "Command",
        "args" => "Arguments",
        "executable" => "Program",
        "id" if in_machine => "Machine",
        "id" => "Container",
        "ids" => "Containers",
        "name" if in_machine && spec.flag.is_some() => "Machine",
        "name" => "Name",
        "names" => "Names",
        "targets" => "Targets",
        "images" | "references" => "Images",
        "reference" if path == ["commit"] => "New image name",
        "reference" => "Image",
        "publish" => "Ports",
        "env" => "Environment variables",
        "env_file" => "Environment files",
        "volumes" => "Volumes",
        "mounts" => "Mounts",
        "detach" if path == ["run"] => "Run in the background",
        "detach" => "Don't wait for it to finish",
        "rm" => "Remove when stopped",
        "interactive" => "Keep input open (interactive)",
        "tty" => "Allocate a terminal",
        "attach" => "Attach to output",
        "cpus" => "CPUs",
        "memory" => "Memory",
        "workdir" => "Working directory",
        "user" => "User",
        "uid" => "User ID",
        "gid" => "Group ID",
        "ulimits" => "Resource limits",
        "labels" => "Labels",
        "nameservers" => "DNS servers",
        "domain" if spec.groups.last() == Some(&"dns") => "DNS domain",
        "domain" => "Domain",
        "options" if spec.groups.last() == Some(&"dns") => "DNS options",
        "options" => "Options",
        "search" => "DNS search domains",
        "arch" => "Architecture",
        "os" => "Operating system",
        "platform" => "Platform",
        "platforms" => "Platforms",
        "cap_add" => "Add capabilities",
        "cap_drop" => "Drop capabilities",
        "cidfile" => "Write container ID to file",
        "entrypoint" => "Entrypoint",
        "init" => "Run an init process",
        "init_image" => "Init image",
        "kernel" => "Custom kernel",
        "kernel_args" => "Kernel arguments",
        "masked_paths" => "Masked paths",
        "networks" => "Networks",
        "no_dns" => "Turn off DNS",
        "publish_sockets" => "Sockets",
        "read_only" => "Read-only filesystem",
        "read_only_paths" => "Read-only paths",
        "rosetta" => "Use Rosetta (run x86 programs)",
        "runtime" => "Runtime",
        "ssh" => "Forward SSH agent",
        "shm_size" => "Shared memory size",
        "tmpfs" => "Temporary filesystems",
        "virtualization" => "Nested virtualization",
        "extra" => "Extra arguments",
        "scheme" => "Connection",
        "progress" => "Progress style",
        "max_concurrent_downloads" => "Parallel downloads",
        "format" => "Output format",
        "quiet" => "Only show IDs",
        "all" => "All",
        "force" => "Force",
        "signal" => "Signal",
        "time" => "Wait before killing (seconds)",
        "follow" => "Keep following",
        "lines" => "Number of lines",
        "boot" => "Boot logs",
        "no_stream" => "Show once",
        "context" => "Build folder",
        "file" => "Dockerfile",
        "tags" => "Image names",
        "build_args" => "Build arguments",
        "cache_in" => "Import cache",
        "cache_out" => "Export cache",
        "no_cache" => "Don't use the cache",
        "outputs" => "Outputs",
        "pull" => "Always pull base images",
        "secrets" => "Secrets",
        "target" => "Target stage",
        "vsock_port" => "Builder port",
        "source" => "From",
        "destination" => "To",
        "output" if path == ["export"] => "Save to file",
        "output" => "Save to",
        "input" => "File",
        "internal" => "Internal only (no internet)",
        "plugin" => "Network plugin",
        "subnet" => "IPv4 subnet",
        "subnet_v6" => "IPv6 subnet",
        "size" => "Size",
        "server" => "Registry",
        "username" => "Username",
        "password_stdin" => "Read password from input",
        "set_default" => "Make this the default machine",
        "no_boot" => "Don't start it yet",
        "home_mount" => "Home folder access",
        "home" => "Home folder",
        "root" => "Run as root",
        "settings" => "Settings",
        "kernel_install" => "Linux kernel install",
        "timeout" => "Timeout (seconds)",
        "app_root" => "App data folder",
        "install_root" => "Install folder",
        "log_root" => "Log folder",
        "prefix" => "Service prefix",
        "last" => "Time span",
        "localhost" => "Local IP address",
        "binary" => "Kernel file",
        "recommended" => "Use the recommended kernel",
        "tar" => "Kernel archive",
        "digest" => "Archive checksum",
        "node_image" => "Node image",
        "cni" => "Network plugin (CNI)",
        "workers" => "Worker nodes",
        "shared_image_store" => "Share images with nodes",
        "nodes" => "Show nodes",
        "kubeconfig" => "Kubeconfig file",
        "verbose" => "More detail",
        other => return humanize(other),
    };
    label.to_owned()
}

/// Example text shown in an empty field.
pub fn placeholder(path: &[&str], spec: &FieldSpec) -> Option<&'static str> {
    Some(match spec.name {
        "image" if path.first() == Some(&"machine") => "e.g. ubuntu:latest",
        "image" | "reference" | "init_image" | "node_image" => "e.g. nginx:latest",
        "images" | "references" => "e.g. alpine:latest",
        "publish" => "host:container, e.g. 8080:80",
        "env" => "NAME=value",
        "env_file" => "path/to/.env",
        "volumes" => "my-volume:/data  or  /Users/me/site:/data",
        "mounts" => "type=bind,source=/host/path,target=/data",
        "labels" | "options" | "build_args" => "key=value",
        "cpus" => "e.g. 2",
        "memory" | "shm_size" | "size" => "e.g. 4G",
        "name" if path == ["network", "create"] => "e.g. backend",
        "name" if path == ["volume", "create"] => "e.g. app-data",
        "name" if path.first() == Some(&"cluster") => "cluster-dev",
        "name" => "e.g. my-app",
        "id" | "ids" => "container name or ID",
        "args" if path == ["exec"] => "e.g. ls",
        "args" => "argument",
        "workdir" => "/app",
        "user" => "name or uid:gid",
        "ulimits" => "nofile=1024:2048",
        "nameservers" => "e.g. 1.1.1.1",
        "search" => "example.com",
        "networks" => "default",
        "tmpfs" => "/tmp",
        "kernel_args" => "console=hvc0",
        "platform" | "platforms" => "linux/arm64",
        "context" => "folder with a Dockerfile, e.g. .",
        "file" => "Dockerfile",
        "tags" => "my-app:latest",
        "target" => "stage name",
        "secrets" => "id=token,src=./token.txt",
        "cache_in" | "cache_out" => "type=local,src=./cache",
        "outputs" => "type=oci",
        "source" | "destination" => "container:/path  or  /Users/me/file",
        "output" | "input" => "/Users/me/archive.tar",
        "signal" => "e.g. SIGTERM",
        "time" => "5",
        "lines" => "e.g. 100",
        "last" => "e.g. 5m, 2h, 1d",
        "subnet" => "e.g. 192.168.100.0/24",
        "subnet_v6" => "e.g. fd00:1::/64",
        "server" => "e.g. ghcr.io",
        "domain" => "e.g. test",
        "localhost" => "e.g. 127.0.0.1",
        "settings" => "cpus=4, memory=8G, home-mount=ro",
        "workers" => "e.g. 2",
        "timeout" => "seconds",
        "entrypoint" => "/bin/sh",
        "executable" => "default: your login shell",
        "extra" => "--some-new-flag",
        _ => return None,
    })
}

/// Fields the app fills in itself.
pub fn is_hidden(path: &[&str], spec: &FieldSpec) -> bool {
    path == ["registry", "login"] && spec.name == "password_stdin"
}

/// Pre-filled values for a new form, so common choices need no thought.
pub fn defaults(path: &[&str]) -> &'static [(&'static str, FieldDefault)] {
    match path.join(" ").as_str() {
        "run" => &[
            ("config.management.detach", FieldDefault::Bool(true)),
            ("progress.progress", FieldDefault::Text("plain")),
        ],
        "image pull" | "image push" => &[("progress.progress", FieldDefault::Text("plain"))],
        "machine create" => &[("progress.progress", FieldDefault::Text("plain"))],
        "build" => &[("progress", FieldDefault::Text("plain")), ("context", FieldDefault::Text("."))],
        "logs" | "machine logs" => &[("lines", FieldDefault::Text("500"))],
        "stats" => &[("no_stream", FieldDefault::Bool(true))],
        _ => &[],
    }
}

#[derive(Debug, Clone, Copy)]
pub enum FieldDefault {
    Bool(bool),
    Text(&'static str),
}

/// Applies [`defaults`] to a fresh command.
pub fn apply_defaults(cmd: &mut Command) {
    let path = cmd.path();
    for (id, value) in defaults(&path) {
        let value = match value {
            FieldDefault::Bool(b) => FieldValue::Bool(*b),
            FieldDefault::Text(s) => FieldValue::Text((*s).to_owned()),
        };
        let _ = cmd.set(id, value);
    }
}

/// Whether a command wants a real terminal (an interactive shell).
pub fn needs_terminal(cmd: &Command) -> bool {
    let path = cmd.path();
    if path == ["machine", "run"] {
        return !cmd.get("detach").is_some_and(|v| v.as_bool());
    }
    cmd.field_specs().iter().any(|spec| {
        matches!(spec.name, "interactive" | "tty" | "attach")
            && cmd.get(&spec.id).is_some_and(|v| v.as_bool())
    })
}

/// What to reload after a command at this path finishes.
pub fn refresh_after(path: &[&str]) -> &'static [Kind] {
    match path.first().copied() {
        Some("image") => &[Kind::Images, Kind::Disk],
        Some("build") => &[Kind::Images, Kind::Builder, Kind::Disk],
        Some("builder") => &[Kind::Builder, Kind::Containers],
        Some("network") => &[Kind::Networks, Kind::Containers],
        Some("volume") => &[Kind::Volumes, Kind::Disk],
        Some("registry") => &[Kind::Registries],
        Some("machine") => &[Kind::Machines],
        Some("cluster") => &[Kind::Containers],
        Some("system") => match path.get(1).copied() {
            Some("dns") => &[Kind::Dns],
            Some("kernel") | Some("property") => &[Kind::Properties],
            Some("start") | Some("stop") => &Kind::ALL,
            _ => &[Kind::Status],
        },
        Some("commit") => &[Kind::Containers, Kind::Images, Kind::Disk],
        Some("logs") | Some("inspect") | Some("stats") | Some("list") => &[],
        Some(_) => &[Kind::Containers, Kind::Stats, Kind::Volumes, Kind::Disk],
        None => &[],
    }
}

/// The names a command acts on (container IDs, images, networks…), so the
/// UI can show which items are busy.
pub fn job_subjects(cmd: &Command) -> Vec<String> {
    let mut subjects = Vec::new();
    for spec in cmd.field_specs() {
        let named = matches!(
            spec.name,
            "id" | "ids" | "targets" | "names" | "images" | "references" | "reference" | "server" | "domain"
        ) || spec.id == "config.management.name"
            || (spec.name == "name" && spec.positional.is_some());
        if !named {
            continue;
        }
        match cmd.get(&spec.id) {
            Some(FieldValue::Text(t)) if !t.is_empty() => subjects.push(t),
            Some(FieldValue::List(items)) => subjects.extend(items.into_iter().filter(|i| !i.is_empty())),
            _ => {}
        }
    }
    subjects
}

/// `subnet_v6` → "Subnet v6".
pub fn humanize(name: &str) -> String {
    let spaced = name.replace(['_', '-'], " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use container_cli::form::FromPath;

    #[test]
    fn every_essential_field_exists() {
        for schema in Command::schema() {
            let cmd = Command::from_path(&schema.path).unwrap();
            let ids: Vec<String> = cmd.field_specs().into_iter().map(|s| s.id).collect();
            for id in command_info(&schema.path).essentials {
                assert!(ids.iter().any(|i| i == id), "`{schema}` has no field {id}");
            }
        }
    }

    #[test]
    fn every_default_applies() {
        for schema in Command::schema() {
            let mut cmd = Command::from_path(&schema.path).unwrap();
            for (id, _) in defaults(&schema.path) {
                assert!(cmd.get(id).is_some(), "`{schema}` has no field {id}");
            }
            apply_defaults(&mut cmd);
        }
    }

    #[test]
    fn every_command_has_a_title() {
        for schema in Command::schema() {
            assert!(!command_info(&schema.path).title.is_empty(), "`{schema}` has no title");
        }
    }
}
