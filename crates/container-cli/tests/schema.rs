//! The model checked against real `container` CLIs.
//!
//! * Against `tests/fixtures/<version>/`: help dumps saved from a release,
//!   so these run anywhere, CI included.
//! * Against the CLI installed on this machine, when there is one.
//!
//! To add a release: save its dumps with `tests/fixtures/save.sh` and add a
//! line to `fixture_versions`.
//!
//! In an audit, mismatches and gaps fail the test; "missing" items are
//! expected when the CLI is older than the model, and the runtime check
//! blocks them.

use std::fs;
use std::path::PathBuf;

use container_cli::prelude::*;

const PLUGINS: &[&str] = &["build", "builder", "cluster"];

fn fixture_versions() -> &'static [&'static str] {
    &["1.7.1"]
}

fn fixture(version: &str) -> Capabilities {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(version);
    let read = |name: &str| fs::read_to_string(dir.join(format!("{name}.json"))).unwrap();
    let mut caps = Capabilities::from_dump(&read("container")).unwrap();
    for plugin in PLUGINS {
        caps.add_plugin_dump(plugin, &read(plugin)).unwrap();
    }
    caps.set_version(version);
    caps
}

fn assert_model_fits(caps: &Capabilities) {
    let audit = caps.audit(&Command::schema());
    let version = caps.version().unwrap_or("unknown");
    eprintln!("container {version}\n{audit}");
    assert!(
        audit.mismatches.is_empty() && audit.gaps.is_empty(),
        "the model doesn't fit container {version}:\n{audit}"
    );
}

#[test]
fn model_fits_saved_releases() {
    for version in fixture_versions() {
        assert_model_fits(&fixture(version));
    }
}

#[test]
fn model_fits_installed_cli() {
    match ContainerCli::new().read_capabilities() {
        Ok(caps) => {
            let unverified: Vec<&str> = caps.unverified().collect();
            assert!(
                unverified.is_empty(),
                "couldn't describe plugins: {unverified:?}"
            );
            assert_model_fits(&caps);
        }
        Err(CliError::Spawn { .. }) => eprintln!("skipped: no `container` on PATH"),
        Err(e) => panic!("couldn't read the installed CLI: {e}"),
    }
}

#[test]
fn every_leaf_has_a_unique_path() {
    let schema = Command::schema();
    let mut paths: Vec<String> = schema.iter().map(|c| c.path_string()).collect();
    assert!(paths.iter().all(|p| !p.is_empty()));
    let count = paths.len();
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), count, "duplicate command paths");
}

#[test]
fn check_allows_what_the_cli_supports() {
    let caps = fixture("1.7.1");
    let mut run = Run::new("alpine");
    run.config.management.rm = true;
    run.config
        .management
        .publish
        .push(PortMapping::new(8080, 80));
    run.config.process.ulimits.push("nofile=1024".into());
    assert_eq!(caps.check(&run.into()), Ok(()));

    let logs = Logs {
        lines: Some(10),
        id: "web".into(),
        ..Default::default()
    };
    assert_eq!(caps.check(&logs.into()), Ok(()), "short-only flag -n");
}

#[test]
fn check_names_the_flags_the_cli_lacks() {
    let caps = fixture("1.7.1");
    let list = List {
        all: true,
        labels: vec![KeyValue::new("app", "web")],
        ..Default::default()
    };
    let err = caps.check(&list.into()).unwrap_err();
    assert_eq!(err.flags, ["--label"]);
    assert_eq!(
        err.to_string(),
        "`list` doesn't accept --label in container 1.7.1"
    );
    // Unset fields don't count: the same command without labels is fine.
    assert_eq!(caps.check(&List::default().into()), Ok(()));
}

#[test]
fn check_rejects_missing_commands_and_trusts_unverified_plugins() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/1.7.1");
    let root = fs::read_to_string(dir.join("container.json")).unwrap();
    let mut caps = Capabilities::from_dump(&root).unwrap();

    let build: Command = Build::default().into();
    let err = caps.check(&build).unwrap_err();
    assert!(err.flags.is_empty());
    assert_eq!(
        err.to_string(),
        "`build` isn't available in the installed container CLI"
    );

    caps.mark_unverified("build");
    assert_eq!(caps.check(&build), Ok(()));
    assert!(caps.supports_flag(&["build"], "--anything"));
}

#[test]
fn supports_queries_for_the_ui() {
    let caps = fixture("1.7.1");
    assert!(caps.supports(&["network", "create"]));
    assert!(caps.supports_flag(&["network", "create"], "--subnet-v6"));
    assert!(caps.supports_flag(&["run"], "-p"), "short names count");
    assert!(!caps.supports_flag(&["list"], "--label"));
    assert!(!caps.supports(&["network", "frobnicate"]));
}

#[test]
fn raw_commands_are_not_checked() {
    let caps = fixture("1.7.1");
    let raw = Command::Raw(RawArgs::new(["anything", "--goes"]));
    assert_eq!(caps.check(&raw), Ok(()));
}

#[test]
fn runner_refuses_before_spawning() {
    let cli = ContainerCli::new()
        .program("/nonexistent/container")
        .with_capabilities(fixture("1.7.1"));
    let list = List {
        labels: vec![KeyValue::bare("app")],
        ..Default::default()
    };
    let err = cli.run(&list.into()).unwrap_err();
    // Unsupported, not Spawn: the binary was never started.
    assert!(matches!(err, CliError::Unsupported(_)), "{err}");
}
