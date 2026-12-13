# container-cli

A typed Rust model of Apple's [`container`](https://github.com/apple/container) CLI: every command
and flag as plain structs and enums, rendered to argv, checked against the CLI that's actually
installed, and editable field by field for generated forms. It has no UI dependencies.

```rust
use container_cli::prelude::*;

let cli = ContainerCli::new().detect()?;          // learns what the installed CLI supports

let mut run = Run::new("nginx:latest");
run.config.management.detach = true;
run.config.management.publish.push(PortMapping::new(8080, 80));

let cmd: Command = run.into();
println!("{cmd}");                                // container run --detach --publish 8080:80 nginx:latest
cli.run(&cmd)?;                                   // refused up front if the CLI can't do it
```

| Module | Purpose |
|---|---|
| `container`, `image`, `network`, `machine`, `system`, `resource` | The commands, one struct each, grouped into enums under `Command` |
| `options`, `types` | Shared option groups; typed values (`ContainerId`, `PortMapping`, `Format`…) |
| `args`, `macros` | How fields become argv; the `cli_args!` / `command_group!` / `value_enum!` / `newtype!` macros |
| `exec` | `ContainerCli`: run with timeouts, stream, parse JSON, detect capabilities |
| `capabilities` | The installed CLI's command tree (from `--experimental-dump-help`): `check`, `supports_flag`, help text, `audit` |
| `schema`, `form` | A static description of every command; field access by ID for UIs |
| `output` | Lenient typed models of `--format json` output |

```bash
cargo test -p container-cli                       # unit, argv, form and schema tests
cargo run  -p container-cli --example audit       # how the model differs from your installed CLI
```

See the [project README](../../README.md#the-command-crate-container-cli) for the full design,
and for how to add flags, commands and new CLI versions.
