//! Runs a few read-only commands against the installed `container` binary.
//!
//!     cargo run -p container-cli --example status

use container_cli::prelude::*;

fn main() {
    let cli = match ContainerCli::new().detect() {
        Ok(cli) => cli,
        Err(err) => return eprintln!("error: {err}"),
    };
    if let Some(version) = cli.capabilities().and_then(|c| c.version()) {
        println!("container {version}\n");
    }
    let json = || ListOutput {
        format: Some(Format::Json),
        quiet: false,
    };

    let commands: Vec<Command> = vec![
        SystemVersion::default().into(),
        SystemStatus::default().into(),
        List {
            all: true,
            output: json(),
            ..Default::default()
        }
        .into(),
        // `--label` is newer than 1.7.1: refused before anything runs.
        List {
            labels: vec![KeyValue::new("app", "web")],
            ..Default::default()
        }
        .into(),
        ImageList {
            output: json(),
            ..Default::default()
        }
        .into(),
        NetworkList { output: json() }.into(),
        VolumeList { output: json() }.into(),
    ];

    for cmd in &commands {
        println!("$ {cmd}");
        match cli.run(cmd) {
            Ok(out) => println!("{}\n", out.stdout.trim()),
            Err(err) => println!("error: {err}\n"),
        }
    }
}
