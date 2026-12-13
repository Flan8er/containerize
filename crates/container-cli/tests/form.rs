use container_cli::prelude::*;

#[test]
fn every_command_is_reachable_from_its_path() {
    for schema in Command::schema() {
        let cmd =
            Command::from_path(&schema.path).unwrap_or_else(|| panic!("no command at `{schema}`"));
        assert_eq!(cmd.path(), schema.path, "round trip of `{schema}`");
    }
    assert!(Command::from_path(&["image", "nope"]).is_none());
    assert!(Command::from_path(&[]).is_none());
}

#[test]
fn every_field_round_trips_through_its_editor() {
    for schema in Command::schema() {
        let mut cmd = Command::from_path(&schema.path).unwrap();
        let specs = cmd.field_specs();
        for spec in &specs {
            let value = cmd
                .get(&spec.id)
                .unwrap_or_else(|| panic!("`{schema}` can't read {}", spec.id));
            let result = cmd.set(&spec.id, value.clone());
            // Required fields start empty, which some types (numbers) reject.
            if let Some(Err(e)) = &result {
                assert!(
                    matches!(spec.editor, Editor::Text { required: true, .. }),
                    "`{schema}` {}: {e}",
                    spec.id
                );
            } else {
                assert_eq!(result, Some(Ok(())), "`{schema}` can't write {}", spec.id);
            }
        }
        // Every flag a form offers is one the schema knows.
        for spec in specs.iter().filter_map(|s| s.flag) {
            assert!(
                schema.args.flags.iter().any(|f| f.name == spec),
                "`{schema}` form offers {spec} but the schema doesn't"
            );
        }
    }
}

#[test]
fn fields_edit_the_command() {
    let mut cmd = Command::from_path(&["run"]).unwrap();
    let specs = cmd.field_specs();
    let image = specs.iter().find(|s| s.id == "image").unwrap();
    assert_eq!(image.positional, Some(0));
    let publish = specs
        .iter()
        .find(|s| s.id == "config.management.publish")
        .unwrap();
    assert_eq!(publish.flag, Some("--publish"));
    assert_eq!(publish.groups, ["config", "management"]);
    assert!(matches!(publish.editor, Editor::List { choices: None }));
    let arch = specs
        .iter()
        .find(|s| s.id == "config.management.platform.arch")
        .unwrap();
    assert_eq!(
        arch.editor,
        Editor::Text {
            required: false,
            choices: Some(&["arm64", "amd64"])
        }
    );

    let set = |cmd: &mut Command, id: &str, v: FieldValue| cmd.set(id, v).unwrap();
    set(&mut cmd, "image", FieldValue::Text("nginx".into())).unwrap();
    set(&mut cmd, "config.management.rm", FieldValue::Bool(true)).unwrap();
    set(
        &mut cmd,
        "config.management.publish",
        FieldValue::List(vec!["8080:80".into(), " ".into()]),
    )
    .unwrap();
    set(
        &mut cmd,
        "config.management.platform.arch",
        FieldValue::Text("amd64".into()),
    )
    .unwrap();
    assert_eq!(
        cmd.argv(),
        [
            "run",
            "--arch",
            "amd64",
            "--publish",
            "8080:80",
            "--rm",
            "nginx"
        ]
    );

    // Bad values are rejected with a reason, and leave the command as it was.
    let err = set(
        &mut cmd,
        "config.management.publish",
        FieldValue::List(vec!["80".into()]),
    );
    assert!(err.unwrap_err().contains("80"));
    let err = set(
        &mut cmd,
        "config.management.platform.arch",
        FieldValue::Text("sparc".into()),
    );
    assert!(err.is_err());
    assert_eq!(cmd.argv()[1..3], ["--arch", "amd64"]);

    // Clearing an optional field unsets it.
    set(
        &mut cmd,
        "config.management.platform.arch",
        FieldValue::Text(String::new()),
    )
    .unwrap();
    assert!(!cmd.argv().contains(&"--arch".to_string()));
}

#[test]
fn special_fields() {
    let mut start = Command::from_path(&["system", "start"]).unwrap();
    start
        .set("kernel_install.mode", FieldValue::Text("enable".into()))
        .unwrap()
        .unwrap();
    assert_eq!(start.argv(), ["system", "start", "--enable-kernel-install"]);

    let mut cp = Command::from_path(&["copy"]).unwrap();
    cp.set("source", FieldValue::Text("web:/etc/hosts".into()))
        .unwrap()
        .unwrap();
    cp.set("destination", FieldValue::Text("/tmp/hosts".into()))
        .unwrap()
        .unwrap();
    assert_eq!(cp.argv(), ["copy", "web:/etc/hosts", "/tmp/hosts"]);

    let mut set = Command::from_path(&["machine", "set"]).unwrap();
    set.set(
        "settings",
        FieldValue::List(vec!["cpus=4".into(), "kernel=".into()]),
    )
    .unwrap()
    .unwrap();
    assert_eq!(set.argv(), ["machine", "set", "cpus=4", "kernel="]);
    assert!(
        set.set("settings", FieldValue::List(vec!["wat=1".into()]))
            .unwrap()
            .is_err()
    );

    let mut inspect = Command::from_path(&["image", "inspect"]).unwrap();
    inspect
        .set("targets", FieldValue::List(vec!["alpine".into()]))
        .unwrap()
        .unwrap();
    assert_eq!(inspect.argv(), ["image", "inspect", "alpine"]);
}
