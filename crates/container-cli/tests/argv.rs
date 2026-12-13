use container_cli::prelude::*;

fn argv(cmd: impl Into<Command>) -> Vec<String> {
    cmd.into().argv()
}

#[test]
fn run_puts_flags_before_image_and_args() {
    let mut run = Run::new("alpine");
    let m = &mut run.config.management;
    m.name = Some("web".into());
    m.rm = true;
    m.detach = true;
    m.publish = vec![PortMapping::new(8080, 80), "8443:443/tcp".parse().unwrap()];
    m.platform.arch = Some(Arch::Arm64);
    m.dns.nameservers = vec!["1.1.1.1".into()];
    run.config.process.env = vec![KeyValue::new("A", "b"), KeyValue::bare("HOME")];
    run.config.process.tty = true;
    run.config.resources.memory = Some("2G".into());
    run.progress.progress = Some(Progress::Plain);
    run.args = vec!["echo".into(), "--not-a-flag".into()];

    assert_eq!(
        argv(run),
        [
            "run",
            "--env",
            "A=b",
            "--env",
            "HOME",
            "--tty",
            "--memory",
            "2G",
            "--arch",
            "arm64",
            "--dns",
            "1.1.1.1",
            "--detach",
            "--name",
            "web",
            "--publish",
            "8080:80",
            "--publish",
            "8443:443/tcp",
            "--rm",
            "--progress",
            "plain",
            "alpine",
            "echo",
            "--not-a-flag",
        ]
    );
}

#[test]
fn extra_words_pass_through_among_the_flags() {
    let mut create = Create::new("alpine");
    create.config.extra = vec!["--some-new-flag".into(), "x".into()];
    assert_eq!(argv(create), ["create", "--some-new-flag", "x", "alpine"]);
}

#[test]
fn leaves_convert_straight_to_command() {
    let cmd: Command = DnsCreate {
        localhost: Some("127.0.0.1".into()),
        domain: "test".into(),
    }
    .into();
    assert_eq!(cmd.path(), ["system", "dns", "create"]);
    assert_eq!(
        cmd.argv(),
        [
            "system",
            "dns",
            "create",
            "--localhost",
            "127.0.0.1",
            "test"
        ]
    );

    let cmd: Command = KernelSet {
        recommended: true,
        ..Default::default()
    }
    .into();
    assert_eq!(cmd.argv(), ["system", "kernel", "set", "--recommended"]);
}

#[test]
fn generic_resource_commands() {
    assert_eq!(
        argv(Inspect::<Container>::new(["a", "b"])),
        ["inspect", "a", "b"]
    );
    assert_eq!(
        argv(Inspect::<Image>::new(["alpine"])),
        ["image", "inspect", "alpine"]
    );
    assert_eq!(argv(Prune::<Network>::new()), ["network", "prune"]);
    assert_eq!(argv(Prune::<Volume>::new()), ["volume", "prune"]);
    assert_eq!(argv(Prune::<Container>::new()), ["prune"]);
}

#[test]
fn image_commands() {
    let mut pull = ImagePull::new("ghcr.io/org/app:1");
    pull.registry.scheme = Some(Scheme::Http);
    pull.platform.platform = Some("linux/amd64".into());
    pull.fetch.max_concurrent_downloads = Some(6);
    assert_eq!(
        argv(pull),
        [
            "image",
            "pull",
            "--scheme",
            "http",
            "--max-concurrent-downloads",
            "6",
            "--platform",
            "linux/amd64",
            "ghcr.io/org/app:1",
        ]
    );

    let save = ImageSave {
        output: "out.tar".into(),
        references: vec!["a".into(), "b".into()],
        ..Default::default()
    };
    assert_eq!(
        argv(save),
        ["image", "save", "--output", "out.tar", "a", "b"]
    );

    let list = ImageList {
        output: ListOutput {
            format: Some(Format::Json),
            quiet: false,
        },
        verbose: true,
    };
    assert_eq!(
        argv(list),
        ["image", "list", "--format", "json", "--verbose"]
    );
}

#[test]
fn container_lifecycle_commands() {
    let stop = Stop {
        signal: Some("SIGINT".into()),
        time: Some(10),
        ids: vec!["web".into()],
        ..Default::default()
    };
    assert_eq!(
        argv(stop),
        ["stop", "--signal", "SIGINT", "--time", "10", "web"]
    );

    let logs = Logs {
        follow: true,
        lines: Some(50),
        id: "web".into(),
        ..Default::default()
    };
    assert_eq!(argv(logs), ["logs", "--follow", "-n", "50", "web"]);

    let exec = Exec {
        process: ProcessOptions {
            interactive: true,
            tty: true,
            ..Default::default()
        },
        id: "web".into(),
        args: vec!["sh".into()],
        ..Default::default()
    };
    assert_eq!(argv(exec), ["exec", "--interactive", "--tty", "web", "sh"]);

    let cp = CopyFiles {
        source: CopyPath::container("web", "/etc/hosts"),
        destination: CopyPath::host("./hosts"),
    };
    assert_eq!(argv(cp), ["copy", "web:/etc/hosts", "./hosts"]);
}

#[test]
fn build_defaults_to_no_context_word() {
    let build = Build {
        tags: vec!["app:dev".into()],
        build_args: vec![KeyValue::new("VERSION", "1")],
        no_cache: true,
        ..Default::default()
    };
    assert_eq!(
        argv(build),
        [
            "build",
            "--build-arg",
            "VERSION=1",
            "--no-cache",
            "--tag",
            "app:dev"
        ]
    );
}

#[test]
fn network_volume_registry() {
    let net = NetworkCreate {
        subnet: Some("192.168.100.0/24".into()),
        labels: vec![KeyValue::new("env", "dev")],
        name: "backend".into(),
        ..Default::default()
    };
    assert_eq!(
        argv(net),
        [
            "network",
            "create",
            "--label",
            "env=dev",
            "--subnet",
            "192.168.100.0/24",
            "backend"
        ]
    );

    let vol = VolumeCreate {
        size: Some("10G".into()),
        name: "data".into(),
        ..Default::default()
    };
    assert_eq!(argv(vol), ["volume", "create", "-s", "10G", "data"]);

    let login = RegistryLogin {
        password_stdin: true,
        username: Some("me".into()),
        server: "ghcr.io".into(),
        ..Default::default()
    };
    assert_eq!(
        argv(login),
        [
            "registry",
            "login",
            "--password-stdin",
            "--username",
            "me",
            "ghcr.io"
        ]
    );
}

#[test]
fn machine_and_system() {
    let set = MachineSet {
        settings: vec![
            MachineSetting::Cpus(4),
            MachineSetting::HomeMount(HomeMount::ReadOnly),
            MachineSetting::Kernel(None),
        ],
        ..Default::default()
    };
    assert_eq!(
        argv(set),
        ["machine", "set", "cpus=4", "home-mount=ro", "kernel="]
    );

    let start = SystemStart {
        kernel_install: Some(KernelInstall::Enable),
        timeout: Some(30),
        ..Default::default()
    };
    assert_eq!(
        argv(start),
        [
            "system",
            "start",
            "--enable-kernel-install",
            "--timeout",
            "30"
        ]
    );
    assert_eq!(argv(SystemStart::default()), ["system", "start"]);
}

#[test]
fn display_and_debug_flag() {
    let mut run = Run::new("alpine");
    run.args = vec!["sh".into(), "-c".into(), "echo hi".into()];
    let cmd: Command = run.into();
    assert_eq!(cmd.to_string(), "container run alpine sh -c 'echo hi'");

    let cli = ContainerCli::new().debug(true);
    assert_eq!(
        cli.argv(&cmd),
        ["run", "--debug", "alpine", "sh", "-c", "echo hi"]
    );

    let raw = Command::Raw(RawArgs::new(["future", "thing"]));
    assert_eq!(cli.argv(&raw), ["future", "thing"]);
}

#[test]
fn missing_binary_is_a_spawn_error() {
    let cli = ContainerCli::new().program("/nonexistent/container");
    let err = cli
        .run(&Command::from(SystemVersion::default()))
        .unwrap_err();
    assert!(matches!(err, CliError::Spawn { .. }), "{err}");
}
