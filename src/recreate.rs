//! Turning an existing container back into the `run` command that would
//! create it, so it can be edited (recreated) or duplicated.
//!
//! The CLI can't change a container's settings in place, so "editing" means
//! deleting it and running a new one. Only what differs from the image's
//! own defaults is carried over: copying the image's environment, user or
//! command would pin them, so a later image update couldn't change them.
//! Settings the CLI has no flag for are listed rather than silently dropped.

use container_cli::form::{Editable, FieldValue};
use container_cli::Command;
use container_cli::container::Run;
use serde_json::Value;

/// What an image does when a container doesn't say otherwise.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImageDefaults {
    pub user: String,
    pub env: Vec<String>,
    pub workdir: String,
    pub entrypoint: Vec<String>,
    pub cmd: Vec<String>,
}

impl ImageDefaults {
    /// From an `image list`/`image inspect` entry, for the given architecture.
    pub fn from_image(raw: &Value, arch: &str) -> Option<Self> {
        let variants = raw["variants"].as_array()?;
        let variant = variants
            .iter()
            .find(|v| v["platform"]["architecture"] == arch)
            .or_else(|| variants.first())?;
        let config = &variant["config"]["config"];
        let strings = |v: &Value| -> Vec<String> {
            v.as_array()
                .map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect())
                .unwrap_or_default()
        };
        Some(Self {
            user: config["User"].as_str().unwrap_or_default().to_owned(),
            env: strings(&config["Env"]),
            workdir: config["WorkingDir"].as_str().unwrap_or_default().to_owned(),
            entrypoint: strings(&config["Entrypoint"]),
            cmd: strings(&config["Cmd"]),
        })
    }
}

pub struct Recreated {
    /// A `run` command with the container's settings.
    pub cmd: Command,
    /// Settings that couldn't be carried over, in plain words.
    pub skipped: Vec<String>,
}

/// Builds the `run` command for a container from its `inspect`/`list` JSON.
pub fn run_from_container(raw: &Value, image: Option<&ImageDefaults>) -> Recreated {
    let cfg = &raw["configuration"];
    let process = &cfg["initProcess"];
    let id = raw["id"].as_str().or_else(|| cfg["id"].as_str()).unwrap_or_default();
    let reference = cfg["image"]["reference"].as_str().unwrap_or_default();

    let mut cmd = Command::from(Run::new(reference));
    let mut skipped = Vec::new();
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect())
            .unwrap_or_default()
    };
    let text = |s: &str| FieldValue::Text(s.to_owned());

    put(&mut cmd, &mut skipped, "config.management.name", text(id), "name");
    put(&mut cmd, &mut skipped, "config.management.detach", FieldValue::Bool(true), "run in background");

    // Command line: only what differs from the image's entrypoint + command.
    let mut argv = vec![process["executable"].as_str().unwrap_or_default().to_owned()];
    argv.extend(strings(&process["arguments"]));
    argv.retain(|a| !a.is_empty());
    let image_argv: Option<Vec<String>> = image.map(|i| i.entrypoint.iter().chain(&i.cmd).cloned().collect());
    if image_argv.as_ref() != Some(&argv) && !argv.is_empty() {
        let entrypoint = image.map(|i| i.entrypoint.clone()).unwrap_or_default();
        if !entrypoint.is_empty() && argv.starts_with(&entrypoint) {
            put(&mut cmd, &mut skipped, "args", FieldValue::List(argv[entrypoint.len()..].to_vec()), "command");
        } else {
            put(&mut cmd, &mut skipped, "config.management.entrypoint", text(&argv[0]), "entrypoint");
            put(&mut cmd, &mut skipped, "args", FieldValue::List(argv[1..].to_vec()), "command");
        }
    }

    // Environment: only variables the image doesn't already set.
    let env: Vec<String> = strings(&process["environment"])
        .into_iter()
        .filter(|e| image.is_none_or(|i| !i.env.contains(e)))
        .collect();
    if !env.is_empty() {
        put(&mut cmd, &mut skipped, "config.process.env", FieldValue::List(env), "environment");
    }

    // User and working directory, when they differ from the image's.
    let user = match &process["user"] {
        u if u["raw"]["userString"].is_string() => u["raw"]["userString"].as_str().unwrap_or_default().to_owned(),
        u if u["id"]["uid"].is_number() => match u["id"]["gid"].as_u64() {
            Some(gid) => format!("{}:{gid}", u["id"]["uid"]),
            None => u["id"]["uid"].to_string(),
        },
        _ => String::new(),
    };
    let image_user = image.map(|i| i.user.as_str()).unwrap_or("");
    let same_user = user == image_user || (user == "root" && image_user.is_empty());
    if !user.is_empty() && (image.is_none() || !same_user) {
        put(&mut cmd, &mut skipped, "config.process.user", text(&user), "user");
    }
    let workdir = process["workingDirectory"].as_str().unwrap_or_default();
    let image_workdir = image.map(|i| if i.workdir.is_empty() { "/" } else { i.workdir.as_str() });
    if !workdir.is_empty() && image_workdir != Some(workdir) && !(image.is_none() && workdir == "/") {
        put(&mut cmd, &mut skipped, "config.process.workdir", text(workdir), "working directory");
    }
    if process["terminal"].as_bool() == Some(true) {
        skipped.push("terminal (TTY): attach to it with Open terminal instead".into());
    }
    if process["rlimits"].as_array().is_some_and(|a| !a.is_empty()) {
        skipped.push("resource limits (ulimits)".into());
    }
    if process["supplementalGroups"].as_array().is_some_and(|a| !a.is_empty()) {
        skipped.push("supplemental groups".into());
    }

    // Ports.
    let mut ports = Vec::new();
    for p in cfg["publishedPorts"].as_array().into_iter().flatten() {
        let (host, container) = (p["hostPort"].as_u64().unwrap_or(0), p["containerPort"].as_u64().unwrap_or(0));
        if p["count"].as_u64().unwrap_or(1) > 1 {
            skipped.push(format!("port range starting {host}→{container}"));
            continue;
        }
        let mut spec = String::new();
        if let Some(addr) = p["hostAddress"].as_str().filter(|a| !a.is_empty() && *a != "0.0.0.0") {
            spec.push_str(addr);
            spec.push(':');
        }
        spec.push_str(&format!("{host}:{container}"));
        if let Some(proto) = p["proto"].as_str().filter(|p| *p != "tcp") {
            spec.push('/');
            spec.push_str(proto);
        }
        ports.push(spec);
    }
    if !ports.is_empty() {
        put(&mut cmd, &mut skipped, "config.management.publish", FieldValue::List(ports), "ports");
    }
    let sockets: Vec<String> = cfg["publishedSockets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let host = s["hostPath"].as_str().or_else(|| s["hostPath"]["path"].as_str())?;
            let container = s["containerPath"].as_str().or_else(|| s["containerPath"]["path"].as_str())?;
            Some(format!("{host}:{container}"))
        })
        .collect();
    let socket_count = cfg["publishedSockets"].as_array().map_or(0, Vec::len);
    if sockets.len() < socket_count {
        skipped.push("published sockets".into());
    } else if !sockets.is_empty() {
        put(&mut cmd, &mut skipped, "config.management.publish_sockets", FieldValue::List(sockets), "published sockets");
    }

    // Storage.
    let (mut volumes, mut tmpfs) = (Vec::new(), Vec::new());
    for m in cfg["mounts"].as_array().into_iter().flatten() {
        let dest = m["destination"].as_str().unwrap_or_default();
        let read_only = m["options"].as_array().is_some_and(|o| o.iter().any(|x| x == "ro"));
        let suffix = if read_only { ":ro" } else { "" };
        let kind = &m["type"];
        if let Some(name) = kind["volume"]["name"].as_str() {
            volumes.push(format!("{name}:{dest}{suffix}"));
        } else if kind.get("virtiofs").is_some() {
            let source = m["source"].as_str().unwrap_or_default();
            volumes.push(format!("{source}:{dest}{suffix}"));
        } else if kind.get("tmpfs").is_some() {
            tmpfs.push(dest.to_owned());
        } else {
            skipped.push(format!("mount at {dest}"));
        }
    }
    if !volumes.is_empty() {
        put(&mut cmd, &mut skipped, "config.management.volumes", FieldValue::List(volumes), "volumes");
    }
    if !tmpfs.is_empty() {
        put(&mut cmd, &mut skipped, "config.management.tmpfs", FieldValue::List(tmpfs), "temporary filesystems");
    }

    // Labels, networks, DNS.
    let labels: Vec<String> = cfg["labels"]
        .as_object()
        .map(|o| o.iter().map(|(k, v)| format!("{k}={}", v.as_str().unwrap_or_default())).collect())
        .unwrap_or_default();
    if !labels.is_empty() {
        put(&mut cmd, &mut skipped, "config.management.labels", FieldValue::List(labels), "labels");
    }
    let networks: Vec<&Value> = cfg["networks"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let only_default = networks.len() <= 1 && networks.iter().all(|n| n["network"] == "default");
    if !only_default {
        let specs = networks
            .iter()
            .map(|n| {
                let mut spec = n["network"].as_str().unwrap_or_default().to_owned();
                if let Some(mac) = n["options"]["macAddress"].as_str() {
                    spec.push_str(&format!(",mac={mac}"));
                }
                spec
            })
            .collect();
        put(&mut cmd, &mut skipped, "config.management.networks", FieldValue::List(specs), "networks");
    }
    let dns = &cfg["dns"];
    for (field, key, what) in [
        ("config.management.dns.nameservers", "nameservers", "DNS servers"),
        ("config.management.dns.search", "searchDomains", "DNS search domains"),
        ("config.management.dns.options", "options", "DNS options"),
    ] {
        let values = strings(&dns[key]);
        if !values.is_empty() {
            put(&mut cmd, &mut skipped, field, FieldValue::List(values), what);
        }
    }
    if let Some(domain) = dns["domain"].as_str() {
        put(&mut cmd, &mut skipped, "config.management.dns.domain", text(domain), "DNS domain");
    }

    // Resources and platform.
    if let Some(cpus) = cfg["resources"]["cpus"].as_u64() {
        put(&mut cmd, &mut skipped, "config.resources.cpus", text(&cpus.to_string()), "CPUs");
    }
    if let Some(bytes) = cfg["resources"]["memoryInBytes"].as_u64().filter(|b| *b > 0) {
        put(&mut cmd, &mut skipped, "config.resources.memory", text(&memory_size(bytes)), "memory");
    }
    if let Some(bytes) = cfg["shmSize"].as_u64().filter(|b| *b > 0) {
        put(&mut cmd, &mut skipped, "config.management.shm_size", text(&memory_size(bytes)), "shared memory size");
    }
    let host_arch = if std::env::consts::ARCH == "aarch64" { "arm64" } else { "amd64" };
    if let Some(arch) = cfg["platform"]["architecture"].as_str().filter(|a| *a != host_arch) {
        put(&mut cmd, &mut skipped, "config.management.platform.arch", text(arch), "architecture");
    }
    if let Some(runtime) = cfg["runtimeHandler"].as_str().filter(|r| *r != "container-runtime-linux") {
        put(&mut cmd, &mut skipped, "config.management.runtime", text(runtime), "runtime");
    }

    // Switches and lists.
    for (field, key, what) in [
        ("config.management.rosetta", "rosetta", "Rosetta"),
        ("config.management.read_only", "readOnly", "read-only filesystem"),
        ("config.management.ssh", "ssh", "SSH agent forwarding"),
        ("config.management.init", "useInit", "init process"),
        ("config.management.virtualization", "virtualization", "nested virtualization"),
    ] {
        if cfg[key].as_bool() == Some(true) {
            put(&mut cmd, &mut skipped, field, FieldValue::Bool(true), what);
        }
    }
    for (field, key, what) in [
        ("config.management.cap_add", "capAdd", "added capabilities"),
        ("config.management.cap_drop", "capDrop", "dropped capabilities"),
        ("config.management.masked_paths", "maskedPaths", "masked paths"),
        ("config.management.read_only_paths", "readonlyPaths", "read-only paths"),
    ] {
        let values = strings(&cfg[key]);
        if !values.is_empty() {
            put(&mut cmd, &mut skipped, field, FieldValue::List(values), what);
        }
    }

    // No flag exists for these.
    if cfg["sysctls"].as_object().is_some_and(|o| !o.is_empty()) {
        skipped.push("kernel parameters (sysctls)".into());
    }
    if cfg["stopSignal"].is_string() {
        skipped.push("stop signal".into());
    }

    Recreated { cmd, skipped }
}

/// Sets one field, noting it as skipped if the command can't take it.
fn put(cmd: &mut Command, skipped: &mut Vec<String>, field: &str, value: FieldValue, what: &str) {
    match cmd.set(field, value) {
        Some(Ok(())) => {}
        Some(Err(e)) => skipped.push(format!("{what} ({e})")),
        None => skipped.push(what.to_owned()),
    }
}

/// `1073741824` → `1G`, `536870912` → `512M`.
fn memory_size(bytes: u64) -> String {
    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * MIB;
    if bytes.is_multiple_of(GIB) {
        format!("{}G", bytes / GIB)
    } else if bytes.is_multiple_of(MIB) {
        format!("{}M", bytes / MIB)
    } else {
        format!("{}K", bytes.div_ceil(1024))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn start_page_image() -> ImageDefaults {
        ImageDefaults {
            user: "nextjs".into(),
            env: vec![
                "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into(),
                "NODE_ENV=production".into(),
                "PORT=3030".into(),
            ],
            workdir: "/app".into(),
            entrypoint: vec!["docker-entrypoint.sh".into()],
            cmd: vec!["node".into(), "server.js".into()],
        }
    }

    fn container(user: &str, env: &[&str], args: &[&str]) -> Value {
        json!({
            "id": "start",
            "configuration": {
                "id": "start",
                "image": {"reference": "excalith/start-page:latest"},
                "initProcess": {
                    "executable": "docker-entrypoint.sh",
                    "arguments": args,
                    "environment": env,
                    "user": {"raw": {"userString": user}},
                    "workingDirectory": "/app",
                    "terminal": false,
                    "rlimits": [],
                    "supplementalGroups": []
                },
                "publishedPorts": [{"containerPort": 3030, "count": 1, "hostAddress": "0.0.0.0", "hostPort": 8000, "proto": "tcp"}],
                "publishedSockets": [],
                "mounts": [{"destination": "/app/public/data", "options": [], "source": "/x/volume.img",
                            "type": {"volume": {"name": "start-data", "format": "ext4"}}}],
                "networks": [{"network": "default", "options": {"hostname": "start", "mtu": 1280}}],
                "dns": {"nameservers": [], "options": [], "searchDomains": []},
                "labels": {},
                "platform": {"architecture": "arm64", "os": "linux"},
                "resources": {"cpus": 4, "memoryInBytes": 1073741824, "cpuOverhead": 1},
                "rosetta": false, "readOnly": false, "ssh": false, "useInit": false, "virtualization": false,
                "capAdd": [], "capDrop": [], "sysctls": {}, "runtimeHandler": "container-runtime-linux"
            }
        })
    }

    #[test]
    fn carries_only_what_differs_from_the_image() {
        let env = ["PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin", "PORT=3030", "NODE_ENV=production"];
        let raw = container("nextjs", &env, &["node", "server.js"]);
        let r = run_from_container(&raw, Some(&start_page_image()));
        assert!(r.skipped.is_empty(), "{:?}", r.skipped);
        let argv = r.cmd.argv();
        assert_eq!(
            argv,
            [
                "run", "--cpus", "4", "--memory", "1G", "--detach", "--name", "start", "--publish", "8000:3030",
                "--volume", "start-data:/app/public/data", "excalith/start-page:latest"
            ],
            "{argv:?}"
        );
    }

    #[test]
    fn carries_user_changes_extra_env_and_a_different_command() {
        let raw = container("root", &["PORT=3030", "THEME=dark"], &["node", "server.js", "--verbose"]);
        let r = run_from_container(&raw, Some(&start_page_image()));
        let line = r.cmd.argv().join(" ");
        assert!(line.contains("--user root"), "{line}");
        assert!(line.contains("--env THEME=dark"), "{line}");
        assert!(!line.contains("PORT=3030"), "{line}");
        assert!(line.ends_with("excalith/start-page:latest node server.js --verbose"), "{line}");
        assert!(!line.contains("--entrypoint"), "{line}");
    }

    #[test]
    fn without_image_defaults_everything_is_explicit() {
        let raw = container("nextjs", &["PORT=3030"], &["node", "server.js"]);
        let r = run_from_container(&raw, None);
        let line = r.cmd.argv().join(" ");
        assert!(line.contains("--user nextjs"), "{line}");
        assert!(line.contains("--env PORT=3030"), "{line}");
        assert!(line.contains("--entrypoint docker-entrypoint.sh"), "{line}");
        assert!(line.contains("--workdir /app"), "{line}");
    }

    #[test]
    fn lists_what_cannot_be_carried_over() {
        let mut raw = container("nextjs", &[], &["node", "server.js"]);
        raw["configuration"]["sysctls"] = json!({"net.core.somaxconn": "1024"});
        raw["configuration"]["publishedPorts"][0]["count"] = json!(10);
        raw["configuration"]["initProcess"]["terminal"] = json!(true);
        let r = run_from_container(&raw, Some(&start_page_image()));
        assert_eq!(r.skipped.len(), 3, "{:?}", r.skipped);
        assert!(!r.cmd.argv().contains(&"--publish".to_string()));
    }

    #[test]
    fn image_defaults_come_from_the_matching_variant() {
        let raw = json!({"variants": [
            {"platform": {"architecture": "amd64"}, "config": {"config": {"User": "a"}}},
            {"platform": {"architecture": "arm64"}, "config": {"config": {"User": "b", "Env": ["X=1"], "Cmd": ["sh"]}}}
        ]});
        let d = ImageDefaults::from_image(&raw, "arm64").unwrap();
        assert_eq!((d.user.as_str(), d.env.len(), d.cmd.len()), ("b", 1, 1));
    }

    #[test]
    fn memory_sizes() {
        assert_eq!(memory_size(1073741824), "1G");
        assert_eq!(memory_size(536870912), "512M");
    }
}

