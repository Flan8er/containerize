<p align="center">
  <img src="assets/icon-1024.png" width="128" alt="Containerize icon">
</p>

<h1 align="center">Containerize</h1>

<p align="center">
  A native macOS app for Apple's <a href="https://github.com/apple/container"><code>container</code></a> tool,
  built in Rust with <a href="https://www.gpui.rs">GPUI</a>.<br>
  Every command and every option the CLI offers, as a form, with no Terminal required.
</p>

---

## Contents

- [What it does](#what-it-does)
- [Requirements](#requirements)
- [Quick start](#quick-start)
- [Repository layout](#repository-layout)
- [Architecture](#architecture)
- [The command crate: `container-cli`](#the-command-crate-container-cli)
  - [Commands as data](#commands-as-data)
  - [The macros](#the-macros)
  - [Traits and how a field renders](#traits-and-how-a-field-renders)
  - [Running commands: `ContainerCli`](#running-commands-containercli)
  - [Capabilities: what the installed CLI supports](#capabilities-what-the-installed-cli-supports)
  - [Typed output](#typed-output)
  - [The form layer](#the-form-layer)
- [The app](#the-app)
  - [Module map](#module-map)
  - [Startup, refresh and shutdown](#startup-refresh-and-shutdown)
  - [The store](#the-store)
  - [Jobs](#jobs)
  - [The catalog: plain-language presentation](#the-catalog-plain-language-presentation)
  - [Command forms](#command-forms)
  - [Editing and duplicating containers](#editing-and-duplicating-containers)
  - [Pages](#pages)
  - [Progress and loading](#progress-and-loading)
  - [Updating the container tool](#updating-the-container-tool)
  - [Charts](#charts)
  - [Responsive layout](#responsive-layout)
  - [UI components](#ui-components)
  - [Theme](#theme)
  - [Menus and keyboard shortcuts](#menus-and-keyboard-shortcuts)
  - [Settings and saved state](#settings-and-saved-state)
- [Testing](#testing)
- [Tools](#tools)
- [Keeping up with new CLI versions](#keeping-up-with-new-cli-versions)
- [Troubleshooting](#troubleshooting)
- [Design decisions](#design-decisions)
- [Known limitations](#known-limitations)

---

## What it does

- **Manages everything the CLI manages:** containers, images, networks, volumes, the image builder,
  registry sign-ins, machines, local DNS domains, the Linux kernel and the container services.
- **Covers every command.** Each one, with all of its options, is a form generated from a typed
  model of the CLI. Help text comes from the installed CLI itself, and a live preview shows the
  exact command that will run. The *All commands* page lists every one.
- **Adapts to the installed version.** At startup it reads the CLI's own command tree, then hides or
  blocks anything the installed version doesn't have, so nothing fails halfway.
- **Manages the services for you.** It starts them if they're down, offers a one-click restart when
  they're wedged, and stops them cleanly on quit (optional). It can also start your containers
  again next time.
- **Keeps itself up to date.** Lists refresh after every change and on a timer. CPU, memory,
  network and disk usage are charted over time.
- **Recovers safely.** You can edit or duplicate a container: since the CLI can't change a
  container in place, it's recreated, and you can restore the old one if the new settings fail.
- **Feels native.** Light and dark mode follow the system. It uses native confirmation dialogs
  and file pickers, opens shells in Terminal, asks for administrator rights through macOS's own
  password prompt, and has a proper app icon and bundle.

## Requirements

| | |
|---|---|
| Mac | Apple silicon |
| Container tool | Apple's [`container`](https://github.com/apple/container/releases). Developed and tested against **1.7.1**; other versions work through [capability detection](#capabilities-what-the-installed-cli-supports) |
| Rust | Edition 2024 (developed with rustc 1.100) |
| Swift | Only to regenerate the app icon (`swift` ships with the Xcode command-line tools) |

## Quick start

```bash
# Run the app against your installed `container`
cargo run

# Run the app against the mock CLI: no real containers are touched, no settings are saved
CONTAINERIZE_CLI="$PWD/tools/mock-cli/bin/container" cargo run

# Build Containerize.app (release build, icon, Info.plist, ad-hoc signature)
scripts/bundle.sh
open target/release/Containerize.app

# Run every test
cargo test --workspace
```

`cargo run` shows a generic Dock icon; the bundle built by `scripts/bundle.sh` has the real one.

---

## Repository layout

```
containerize/
├── Cargo.toml                    App package + workspace root
├── README.md
├── assets/
│   ├── Containerize.icns         App icon, every size macOS uses (generated)
│   └── icon-1024.png             1024 px preview of the icon (generated)
├── crates/
│   └── container-cli/            The typed model of the `container` CLI (no UI)
│       ├── src/
│       │   ├── lib.rs            Crate docs, module list, prelude
│       │   ├── macros.rs         cli_args!, command_group!, value_enum!, newtype!
│       │   ├── args.rs           ArgList and the ToArgs / ArgValue / FlagValue / PositionalValue traits
│       │   ├── types.rs          Newtypes (ContainerId, ImageRef…), value enums, KeyValue, PortMapping…
│       │   ├── options.rs        Option groups shared between commands
│       │   ├── resource.rs       Generic commands: Inspect<R>, Prune<R>
│       │   ├── container.rs      run, create, build, start, stop, kill, delete, list, exec, logs…
│       │   ├── image.rs          image …, builder …
│       │   ├── network.rs        network …, volume …, registry …
│       │   ├── machine.rs        machine …
│       │   ├── system.rs         system … (incl. dns, kernel, property), cluster …
│       │   ├── command.rs        The root `Command` enum, RawArgs
│       │   ├── schema.rs         Static description of every command (for audits)
│       │   ├── form.rs           Generic field access (for UI forms)
│       │   ├── capabilities.rs   What the installed CLI supports; check and audit
│       │   ├── exec.rs           ContainerCli: running commands, timeouts, detection
│       │   └── output.rs         Typed `--format json` output
│       ├── tests/
│       │   ├── argv.rs           Exact command lines produced
│       │   ├── form.rs           Every command's fields can be read and written
│       │   ├── schema.rs         The model audited against real CLIs
│       │   └── fixtures/
│       │       ├── save.sh       Saves the installed CLI's help dumps as a fixture
│       │       └── 1.7.1/        container.json + build/builder/cluster plugin dumps
│       └── examples/
│           ├── status.rs         Runs a few read-only commands against the real CLI
│           └── audit.rs          Prints how the model differs from the installed CLI
├── src/                          The GPUI app
│   ├── main.rs                   App setup, menus, shortcuts, window, quit hooks
│   ├── store.rs                  App state: startup, lists, refresh, jobs, usage history, quit
│   ├── jobs.rs                   Background commands with live output
│   ├── catalog.rs                Plain-language titles, labels, examples, defaults
│   ├── recreate.rs               Container → `run` command (edit / duplicate)
│   ├── settings.rs               Preferences and saved session
│   ├── theme.rs                  Light/dark colors, chart palette
│   ├── ui/                       Reusable components
│   │   ├── input.rs              Text field
│   │   ├── select.rs             Dropdown
│   │   ├── list_input.rs         Editable list of values
│   │   └── widgets.rs            Buttons, switches, badges, cards, tooltips…
│   └── views/                    Screens
│       ├── workspace.rs          Window root: sidebar, pages, sheet, toasts, layout
│       ├── sheet.rs              The generated command form
│       ├── containers.rs         Containers page and detail
│       ├── images.rs             Images page and detail
│       ├── resources.rs          Networks, Volumes, Registries, Machines, Image builder
│       ├── system.rs             System and Settings pages
│       ├── activity.rs           Activity log and All commands
│       ├── charts.rs             Line charts, sparklines, segmented bar
│       └── util.rs               Time, JSON and reference formatting
├── scripts/
│   └── bundle.sh                 Builds Containerize.app
└── tools/
    ├── icon/make_icon.swift      Draws the icon with Core Graphics
    └── mock-cli/                 A fake `container` for development
        ├── bin/container
        ├── data/*.json           Synthetic sample output
        └── libexec/container/plugins/{build,builder,cluster}/
```

---

## Architecture

```mermaid
flowchart TB
    subgraph App["containerize (GPUI app)"]
        direction TB
        Views["views/*<br/>pages, sheet, charts"]
        WS["Workspace<br/>navigation, sheet, toasts, layout"]
        Store["Store<br/>phase, lists, history, jobs"]
        Jobs["jobs.rs<br/>threads + live output"]
        Catalog["catalog.rs<br/>titles, labels, defaults"]
        Recreate["recreate.rs<br/>container → run command"]
        Views --> WS --> Store
        Store --> Jobs
        Views -.uses.-> Catalog
        WS -.uses.-> Recreate
    end

    subgraph Crate["container-cli (library)"]
        direction TB
        Model["Command tree<br/>structs + enums from macros"]
        Form["form.rs<br/>fields by id"]
        Schema["schema.rs<br/>static description"]
        Caps["capabilities.rs<br/>check + audit"]
        Exec["exec.rs<br/>ContainerCli"]
        Output["output.rs<br/>typed JSON"]
        Model --> Form
        Model --> Schema
        Schema --> Caps
        Model --> Exec
        Exec --> Caps
    end

    Store --> Exec
    Store --> Output
    Views --> Form
    Exec --> CLI["container binary<br/>+ CLI plugins"]
    Caps -. "--experimental-dump-help" .-> CLI
```

The command layer knows nothing about the UI. The UI never builds a command line by hand: it
edits a `Command` value and lets the crate render it. The same `Command` value drives the form,
the preview, the capability check, the job and the Activity log.

---

## The command crate: `container-cli`

### Commands as data

Each CLI command is a plain struct. Its fields are its flags and positionals:

```rust
cli_args! {
    /// `container logs [options] <container-id>`
    pub struct Logs {
        pub boot: bool = "--boot",
        pub follow: bool = "--follow",
        pub lines: Option<u32> = "-n",
        pub id: ContainerId = positional,
    }
}
```

Subcommands are grouped into enums, nested into one tree rooted at `Command`:

```
Command
├── Run(Run) … Prune(Prune<Container>)        top-level container commands
├── Image(ImageCommand)    list, pull, push, save, load, tag, delete, prune, inspect
├── Builder(BuilderCommand)   start, status, stop, delete
├── Network(NetworkCommand)   create, delete, prune, list, inspect
├── Volume(VolumeCommand)     create, delete, prune, list, inspect
├── Registry(RegistryCommand) login, logout, list
├── Machine(MachineCommand)   create, run, list, inspect, set, set-default, logs, stop, delete
├── System(SystemCommand)     start, stop, status, version, logs, df,
│                             Dns(create, delete, list), Kernel(set), Property(list)
├── Cluster(ClusterCommand)   create, delete, list, write-config
└── Raw(RawArgs)              anything not modeled yet, passed through as-is
```

Any leaf converts straight into the root, however deep:

```rust
use container_cli::prelude::*;

let mut run = Run::new("nginx:latest");
run.config.management.rm = true;
run.config.management.publish.push(PortMapping::new(8080, 80));

let cmd: Command = run.into();
assert_eq!(cmd.to_string(), "container run --publish 8080:80 --rm nginx:latest");

let dns: Command = DnsCreate { localhost: None, domain: "test".into() }.into();
assert_eq!(dns.path(), ["system", "dns", "create"]);
```

**Option groups.** Flags shared by several commands are written once in `options.rs` and embedded
as a field. The flags of `ProcessOptions` (env, user, workdir, ulimits…) render wherever
`process: ProcessOptions` appears, in `run`, `create`, `exec` and `machine run`. The groups are
`ProcessOptions`, `ResourceOptions`, `DnsOptions`, `PlatformOptions`, `RegistryOptions`,
`ProgressOptions`, `FetchOptions`, `ListOutput`, `ManagementOptions`, and `ContainerConfig` (the
whole of `run`/`create`).

**Typed values.**
- **Identifiers** are newtypes: `ContainerId`, `ImageRef`, `NetworkName`, `VolumeName`,
  `MachineId`, `RegistryServer`, `DomainName`, `Platform`, `MemorySize`, `Signal`.
- **Closed sets of flag values** are enums with an `ALL` list for pickers: `Format`, `Scheme`,
  `Progress`, `BuildProgress`, `Arch`, `HomeMount`, `Protocol`, `MachineListFormat`,
  `PropertyFormat`.
- **Structured values:** `KeyValue` (`key=value`, or a bare key), `PortMapping`
  (`[ip:]host:container[/proto]`), `CopyPath` (host path, or `container:/path`), `MachineSetting`
  (`cpus=4`…).

**Generics.** Commands that work the same on every resource are written once over a marker
type: `Inspect<Image>`, `Prune<Network>`. The `Resource` trait gives each marker its ID type and a
display name.

### The macros

| Macro | Declares | Generates |
|---|---|---|
| `cli_args!` | A struct of flags, positionals and option groups | `Debug, Clone, Default, PartialEq`, `ToArgs`, `Describe` + `CommandTree` (schema), `Form` + `Editable` (field access), `FromPath` |
| `command_group!` | An enum of subcommands, `Variant(Type) = "word"` | `ToArgs` (adds the word), `CommandTree`, `Editable` and `FromPath` (dispatch), and `From<Leaf>` for the enum and up to two parent enums (`in SystemCommand::Dns, Command::System`) |
| `value_enum!` | An enum of accepted flag values, `Variant = "word"` | `ALL`, `as_str`, `Display`, `FromStr`, argument and form traits, `CHOICES` for dropdowns |
| `newtype!` | `String` newtypes | Constructors, `From<&str>`/`From<String>`, `Display`, argument and form traits |

Field forms in `cli_args!`. The field's type decides how it renders:

| Field | Renders as |
|---|---|
| `rm: bool = "--rm"` | `--rm` when true |
| `name: Option<T> = "--name"` | `--name <v>` when set |
| `env: Vec<T> = "--env"` | `--env <v>` once per item |
| `output: T = "--output"` | `--output <v>` always |
| `image: T = positional` | `<v>`, after every flag, in field order |
| `extra: Vec<String> = raw` | the words as given, among the flags |
| `process: ProcessOptions` (no `=`) | the nested group's own arguments |

Flags always come before positionals, so `run alpine echo --x` can never be misread.

### Traits and how a field renders

| Trait | Role |
|---|---|
| `ToArgs` | Writes words into an `ArgList`. Implemented by every command, group and enum |
| `ArgList` | The subcommand path (`["image","pull"]`) kept apart from the arguments, plus an `ArgItem` record of what each word is (switch, option, positional, raw). The capability check reads it without re-parsing argv |
| `ArgValue` | One value as one word |
| `FlagValue` | A field behind a flag: `bool` is a switch, `Option` renders when set, `Vec` repeats, a scalar always renders. Carries a `KIND` for the schema |
| `PositionalValue` | A positional: scalar, `Option`, `Vec`. Carries an `ARITY` |
| `Describe` / `CommandTree` | The static schema: every leaf command's path, flags (switch / value / repeating) and positionals |
| `Form` / `Editable` / `FromPath` | Field access by dotted ID, and building a default command from its path; see [the form layer](#the-form-layer) |

### Running commands: `ContainerCli`

```rust
let cli = ContainerCli::new()          // `container` from PATH
    .timeout(Some(Duration::from_secs(60)))
    .detect()?;                        // read capabilities; checks every later command

let images: Vec<WithRaw<ImageInfo>> =
    cli.json_list(&ImageList { output: ListOutput { format: Some(Format::Json), quiet: false }, ..Default::default() }.into())?;
```

| Method | Does |
|---|---|
| `program`, `debug`, `timeout` | Which binary, `--debug` on every call, a per-call time limit |
| `detect` / `read_capabilities` / `with_capabilities` | Learn what the installed CLI supports (see below) |
| `argv`, `display`, `process` | The words, a shell-quoted preview, or a prepared `std::process::Command` |
| `check` | Is this command supported? Nothing runs |
| `output` | Run to completion. A non-zero exit is an error, with stdout and stderr kept |
| `spawn` | Start with piped stdio, for streaming |
| `json`, `json_list` | Run a `--format json` command and parse the result |
| `system_status` | Status that tolerates the "not running" exit code |
| `version`, `resolved_program` | CLI version, and the binary's real path |

Methods take a `Command`, never a bare leaf, because only the root knows the full subcommand
path. `CliError` distinguishes `Unsupported` (refused before running), `Spawn`, `Failed`
(exit code with stdout and stderr), `TimedOut` and `Parse`. A `Runner` trait lets a fake CLI
stand in for the real one.

### Capabilities: what the installed CLI supports

Swift Argument Parser CLIs can describe themselves. `container --experimental-dump-help` prints
the full command tree as JSON: every subcommand, flag, value, default and help text. The commands
`build`, `builder` and `cluster` are **plugins**, and each describes itself the same way. Detection
finds them next to the binary (`<prefix>/libexec/container/plugins/<name>/bin/<name>`, skipping
service plugins whose `config.toml` has `[servicesConfig]`) and merges their trees in.

From that, `Capabilities` provides:

- **`check(&cmd)`**: whether this exact command will be accepted. Only the flags the command
  actually sets count. Example error: ``"`list` doesn't accept --label in container 1.7.1"``.
- **`supports(path)` / `supports_flag(path, flag)`**: for hiding or greying out UI.
- **`command(path)`, `option(path, flag)`, `positional(path, i)`**: the CLI's own help text,
  default values, and whether a value is a file path.
- **`audit(&Command::schema())`**: a comparison of the whole model with the CLI, in three groups:

| Audit group | Meaning | In tests |
|---|---|---|
| **Mismatches** | Something both sides have has the wrong shape (switch vs value, repeating, positionals) | Fail: a model bug |
| **Gaps** | The CLI has a flag or command the model doesn't | Fail: time to add a field |
| **Missing** | The model has something this CLI lacks | Expected for older CLIs; blocked at run time |

A plugin that can't describe itself is marked *unverified*, and its commands pass every check
rather than being blocked.

### Typed output

`output.rs` models what `--format json` prints, following the CLI's own Codable types (apple/container
1.7.1). `ContainerInfo`, `ImageInfo`, `NetworkInfo`, `VolumeInfo`, `RegistryInfo`, `MachineInfo`,
`ContainerStats`, `SystemStatusInfo` and `DiskUsage`.

Parsing is deliberately lenient:
- Every field has a default, and unknown fields are ignored.
- An array element that doesn't fit is skipped instead of failing the whole list.
- Each item keeps its raw JSON (`WithRaw<T>`), shown in the app's *Inspect* tabs.

### The form layer

`form.rs` lets a UI build a form for any command with no per-command code:

```rust
let mut cmd = Command::from_path(&["run"]).unwrap();
for spec in cmd.field_specs() {
    // spec.id:       "config.management.publish"
    // spec.flag:     Some("--publish")
    // spec.groups:   ["config", "management"]
    // spec.editor:   Editor::List { choices: None }
}
cmd.set("image", FieldValue::Text("nginx".into()));
cmd.set("config.management.publish", FieldValue::List(vec!["8080:80".into()]));
cmd.set("config.management.platform.arch", FieldValue::Text("sparc".into())); // → Some(Err("invalid Arch…"))
```

Every field reads and writes as text and is validated by its own type's parser. The editor kind
comes from the type: `bool` → `Toggle`, `Option<T>` → `Text { required: false }`, `Vec<T>` →
`List`, value enums → `choices`. Tests confirm that every command can be built from its path and
that every field round-trips.

---

## The app

### Module map

| Module | Responsibility |
|---|---|
| `main.rs` | Creates the store and the window, registers menus, shortcuts and global actions, and adds the last-resort quit hook |
| `store.rs` | The model. Startup phases, every loaded list, auto-refresh, jobs and sequences, usage history, quit and restart logic |
| `jobs.rs` | Runs one command on its own thread. Streams stdout and stderr, handles `\r` progress redraws and ANSI codes, and supports cancel, admin rights and Terminal |
| `catalog.rs` | Presentation only: titles, button verbs, essential fields, labels, placeholders, pre-filled defaults, which commands are destructive or need admin rights, what to refresh afterwards |
| `recreate.rs` | Rebuilds the `run` command for an existing container, copying only what differs from its image |
| `settings.rs` | `Settings` (preferences) and `Session` (state between launches), as JSON |
| `theme.rs` | Light and dark palettes and the chart series colors |
| `ui/` | Reusable components |
| `views/` | Screens; each page is an `impl Workspace` block in its own file |

### Startup, refresh and shutdown

```mermaid
stateDiagram-v2
    [*] --> Detecting: launch
    Detecting --> Problem: binary not found
    Detecting --> Ready: services running
    Detecting --> Starting: services not running
    Starting --> Ready: system start OK
    Starting --> Problem: still not answering
    Problem --> Starting: Restart services / Try again
    Problem --> Ready: Continue anyway
    Ready --> Quitting: Quit / close window
    Quitting --> [*]: system stop done (or Quit now)
```

1. **Detecting.** Reads the help dumps (CLI and plugins) and the version. If the binary is
   missing, the startup screen shows a link to the releases page and the Settings page.
2. **Starting.** Runs `system start --enable-kernel-install` (up to 5 minutes, because the first
   start downloads a Linux kernel), then checks status again. If the services still don't answer,
   typically because an old apiserver is still running after an update, it offers **Restart
   services** (`system stop` then `start`).
3. **Ready.** Loads every list. Then:
   - Every *refresh interval* (5 s by default): status, containers and stats.
   - About every 30 s: images, networks, volumes, the builder, machines and disk usage.
   - After any command: whatever it changed (`catalog::refresh_after`).
4. **Quitting.** If *Stop container services when quitting* is on, it shows a "Stopping…" screen,
   saves which containers are running, runs `system stop`, then quits. A last-resort `on_app_quit`
   hook starts a detached `system stop` if the app quits some other way. If the setting is off,
   the app just quits and everything keeps running.

**Restarting containers.**

| Stop on quit | Restart on open | Behavior |
|---|---|---|
| On | On | The containers running at quit are saved, then started again once the next launch's services are up and the list has loaded |
| On | Off | Everything stops; nothing is saved |
| Off | – | Nothing stops, so there's nothing to restart (the setting is greyed out) |

Edge cases, covered by `store::tests`:
- The list is re-read right before stopping, so recent starts are included.
- Restarts still waiting (services down) or in progress (quit mid-start) carry over to the next
  launch.
- The image builder is never restarted.
- Deleted and `--rm` containers, and ones already running, are skipped.
- Containers you stopped yourself stay stopped.
- The saved list is used once.

### The store

`Store` is a GPUI entity. Views observe it and re-render when it changes.

| Data | Loaded by |
|---|---|
| `status` | `system status --format json` |
| `containers`, `stats` | `list --all --format json`, `stats --format json --no-stream` |
| `images`, `networks`, `volumes`, `registries`, `machines`, `builder`, `dns` | the matching `… list --format json` / `builder status` |
| `disk`, `properties` | `system df`, `system property list` |
| `volume_usage` | Real on-disk size of each volume image (volumes are sparse files; their `sizeInBytes` is the maximum) |
| `usage`, `totals` | 15 minutes of per-container and overall usage, built from successive stats samples (rates are computed from counter differences) |

Each list is a `Res<T>` holding its data, its last error, and whether it has loaded. A command the
installed CLI doesn't support produces a plain error instead of a call. Lists use a 60 s timeout,
`system start` 5 min, and `system stop` 90 s.

**Jobs and sequences.**
- `run(title, cmd, launch, stdin)` starts a job.
- `run_sequence(steps)` runs steps one after another and stops at the first failure. A step can
  carry a **restore** command, which is offered if that step fails.
- `run_quiet(cmd)` runs a job that stays out of Activity, such as a log follower.
- Finished jobs emit `StoreEvent::JobFinished`, which the workspace turns into notifications.

### Jobs

A `Job` owns a thread that runs one process and fills a shared buffer, which the store polls
every 120 ms while anything is running.

| Launch | How | Used for |
|---|---|---|
| `Direct` | The binary, with output captured. Checked against capabilities first | Almost everything |
| `Admin` | `osascript … with administrator privileges` (macOS password prompt) | `system dns create/delete` |
| `Terminal` | `osascript` → Terminal.app `do script` | Interactive commands (`-i`, `-t`, `--attach`, `machine run`), *Open terminal* |

Output handling:
- `\r` redraws the current line, so pull and build progress stays one line instead of hundreds.
- ANSI escape codes are stripped.
- Output is capped at 5,000 lines.
- A failure's message is its last error line.

Commands that need a password receive it on stdin, never as an argument.

### The catalog: plain-language presentation

The form generator works without the catalog; the catalog only makes it friendlier. For each
command it gives a title ("Run a container"), a button verb ("Run"), the **essential** fields
shown first, whether to confirm (`destructive`), and whether it needs administrator rights. For
each field it gives a label ("Remove when stopped") and an example ("host:container, e.g.
8080:80").

It also provides:
- **Pre-filled defaults:** `run` runs in the background with plain progress output, `logs` shows
  500 lines.
- **Option-group section titles.**
- **`needs_terminal`:** whether a command should open in Terminal.
- **`refresh_after`:** what to reload after a command.

Tests check that every essential field and default exists and every command has a title.

### Command forms

`views/sheet.rs` turns any `Command` into a form:

1. **Fields.** The form lists the command's fields (`Editable::field_specs`) and drops hidden ones
   (e.g. `--password-stdin`, which the form handles itself).
2. **Editors by type.** Each field gets a switch, a dropdown (with a "Default (x)" entry when
   optional), a text field, or a list editor.
3. **Help text** comes from the installed CLI's own description and default. Fields with paths get
   **Choose…** or **Save as…**, using the native panel.
4. **Support:** fields the installed CLI lacks are hidden and listed as "Not available in
   container X".
5. **Layout:** essential fields come first. The rest sit under **More options**, grouped by option
   group (Process, Container, CPU & memory, DNS…), with *Advanced* (raw extra arguments) last.
6. **Validation** happens on every keystroke by the field's own parser. Required fields are checked
   on submit.
7. **Preview:** the exact shell command, with a Copy button.
8. **Submit:**
   - Destructive commands ask first, with a native dialog.
   - Then the command runs as Direct, Admin or Terminal.
   - Commands that only print something open Activity, showing the output.

`registry login` adds a masked password field, sent on stdin.

### Editing and duplicating containers

The CLI has no command to change a container in place. **Edit…** recreates it:

1. `recreate::run_from_container` rebuilds a `run` command from the container's JSON. Using the
   image's own defaults (from the image list), it copies only the differences:
   - environment variables the image doesn't already set;
   - the user and working directory, when they differ from the image's;
   - the command and entrypoint, relative to the image's `Entrypoint` + `Cmd`.
   
   It also copies ports, volumes, bind mounts and tmpfs, labels, networks, DNS, CPUs and memory,
   architecture, runtime, switches, capabilities and paths. Anything with no flag (sysctls, stop
   signal, port ranges, a TTY, ulimits) is listed as *Not carried over*.
2. The `run` form opens pre-filled, with a note about what will happen.
3. On save, after confirmation, it runs the sequence `delete --force <old>` → `run <new>`. The run
   step carries a restore: if it fails, the error notification offers **Restore previous version**.
4. **Duplicate…** opens the same form under a free name (`x-copy`) and leaves the original alone.

When a container made by an older CLI version can't start (`keyNotFound "inheritable"`, or
`expected to be in booted state`), the error notification offers **Edit and recreate…**.

### Pages

| Page | Shows | Actions |
|---|---|---|
| **Containers** | Status, image, clickable ports, CPU (share of its own CPUs) with a 5-min sparkline, memory | Start, stop, restart, delete per row. The detail panel has Overview (usage charts, details, networking, storage, environment, labels), Logs (live follow), Inspect (JSON), and Open terminal, Stop…, Kill…, Run command…, Usage, Edit…, Duplicate…, Copy files…, Save as image…, Export…, Delete… |
| **Images** | Reference, platforms, "running in N" / "used by N stopped", size, age | Pull, build, load, clean up; per image: run, tag, push, save, delete, inspect |
| **Networks** | Mode, subnet, gateway, attached containers | Create, clean up, delete, inspect |
| **Volumes** | Real disk use vs maximum size, format, "in use", anonymous | Create, clean up, delete, inspect, show in Finder |
| **Image builder** | Builder status and resources | Build, start with options, stop, delete |
| **Registries** | Sign-ins | Sign in (with password), sign out |
| **Machines** | Status, default, IP, CPUs, memory | Create, open shell, settings, logs, make default, stop, delete |
| **System** | Services, versions, host, data folder, usage over time, disk usage, local domains, configuration | Start, stop, restart (with options), service logs, clean up, add or remove domains, change kernel |
| **Activity** | Every command run: status, duration, output | Cancel, copy command, edit and run again, clear finished |
| **All commands** | Every command in the model, grouped, searchable, with CLI help; unsupported ones dimmed | Open any command's form |
| **Settings** | Preferences | See [settings](#settings-and-saved-state) |

### Progress and loading

Everything that takes time looks the same (`ui/progress.rs`), and says honestly how it's going:

- **Full-window waits:** startup, starting services, updating, quitting and problems all use one
  progress card, with a pulsing icon, an activity bar and elapsed time. A plain-language note
  appears when a step runs longer than usual, with what to do about it.
- **Running now:** the sidebar lists every command in progress, with how long it's been running,
  an activity bar, its latest output line and a Cancel button. Click one to open it in Activity.
- **In place:**
  - Container rows show a pulsing dot and elapsed time while a command works on them.
  - The Image builder card shows its start or build, with live output.
  - The Logs tab shows "Reading logs…" while connecting.
  - Lists show a loading state until their first load.
- **Hangs vs. slow work:**
  - Each job records when it last printed something. After 45 s of silence it says so (*No
    output for…*), which separates a stuck command from a slow one. Nothing is killed
    automatically, because some legitimate work is quiet for a while.
  - Cancel stops the command's whole process group (SIGTERM, then SIGKILL after 2 s) and reports
    straight away.
  - A finished command never waits on helper processes that inherited its output pipes; the old
    runner did, which made some jobs look stuck.

### Updating the container tool

The app checks GitHub for the newest release at launch and every 6 hours (Settings → *Check for
updates*), using macOS's own `curl`; nothing about you is sent. When a newer version exists, the
sidebar and System page say so.

**Update…** uses Apple's own `update-container.sh`, installed next to `container`:

1. **Stop the services.** The script refuses to run while they're up, and never stops them itself.
2. **Run the script as administrator** (macOS asks for your password). `PATH` is set explicitly,
   because an admin shell's `PATH` is minimal and the script calls `container` and `jq` by name.
   Its output goes to a log file, which the update screen follows.
3. **Detect the new version and start the services again.** While the update runs, the app's
   phase is *Updating*: nothing else starts the services, the auto-refresh is paused, and quitting
   leaves the installer to finish on its own.

If it fails, or you dismiss the password prompt, a screen explains what happened, with *Start
services*, *Try the update again* and *Show the log*. If the services are left running an older
version than the CLI, a banner offers to restart them.

With the mock CLI, `MOCK_CONTAINER_VERSION=1.7.0` makes an update appear, and
`tools/mock-cli/bin/update-container.sh` rehearses the whole flow, without a password prompt.

### Charts

GPUI has no chart widgets. `views/charts.rs` draws with `canvas` and `PathBuilder`, following these
rules:

- **One value axis per chart.** Two measures means two charts, never a second axis.
- **Marks:** 2 px lines with a 10% area wash, hairline gridlines, round y-axis maxima (1, 2, 2.5, 5
  × 10ⁿ), and an end dot ringed in the surface color.
- **Hover:** a crosshair snaps to the nearest sample, with a tooltip listing every series at that
  moment.
- **Labels:** values are printed in text colors next to a colored key, never in the series color.
  A legend appears once there are two series.
- **Colors:** series are blue, orange and aqua, in a fixed order, validated for color-vision
  deficiency on both the light and dark surfaces.

| Component | Used in |
|---|---|
| `line_chart` | Container detail (CPU, memory, network in/out, disk read/write); System (total CPU, total memory) |
| `sparkline` | Containers list (CPU trend) |
| `segmented_bar` | System → disk usage (images / containers / volumes) |

The time window is 5 or 15 minutes. History is kept in memory for the session only.

### Responsive layout

`views::workspace::Layout` is recomputed from the window size on every frame. Every breakpoint
has **hysteresis**: it switches at a slightly different width going up than coming down (±24 px),
so dragging the window edge across one can't make the layout flicker.

| Window width | Sidebar | Detail panel | Lists |
|---|---|---|---|
| < 860 px | Icon rail (names on hover) | Slides over the list | Full width |
| 860–1000 px | Icon rail | Beside the list | Narrower columns |
| ≥ 1000 px | Full sidebar | Beside, 36% of the content (340–600 px) | All columns when they fit |

Other adaptations:
- **List columns** step aside as space shrinks. Containers drop the CPU trend line, then memory,
  then ports; Images drop the created date, then the size; Volumes drop the disk usage.
- **Page headers** move their buttons onto their own row below 900 px of content, at a fixed point
  rather than wrapping unpredictably.
- **Forms** grow with the window (half its width, 560–720 px) and never exceed it.
- **All commands** uses 1, 2 or 3 columns. **System's** cards flow into as many columns as fit, each
  at least ~380 px. Settings and Image builder content is centred, with a readable maximum width.

The minimum window is 720 × 480.

### UI components

| Component | Notes |
|---|---|
| `TextInput` | Built from GPUI's input example, with placeholder, password masking, horizontal scrolling, IME, clipboard and `Changed`/`Submit` events |
| `Select` | Dropdown in a deferred, anchored overlay, with an optional "empty" choice |
| `ListInput` | One field per value (text or choice), with add and remove |
| `button`, `icon_button` | Primary, secondary, ghost and danger styles; small; disabled; tooltips |
| `switch` | On/off toggle with a disabled state |
| `badge`, `dot`, `card`, `card_header`, `section_label`, `property`, `list_row`, `empty_state`, `tooltip` | Small building blocks |

### Theme

`Theme` is a GPUI global, set from the *Appearance* setting: System (follows macOS and updates
when it switches), Light or Dark. It defines surfaces, borders, text tiers, accent, status colors
(success, warning, danger, each with a soft background), and the three chart series colors. Text
uses the macOS system font; code and paths use Menlo.

### Menus and keyboard shortcuts

Menus: **Containerize** (Settings, Services, Quit), **File** (New Container, Pull Image, Build
Image, All Commands), **Edit** (Cut, Copy, Paste, Select All), **View** (every page, Refresh),
**Services** (Start, Stop, Restart), **Help** (container documentation).

| Shortcut | Action |
|---|---|
| ⌘N | New container |
| ⌘⇧P | Pull image |
| ⌘⇧B | Build image |
| ⌘R | Refresh everything |
| ⌘1 … ⌘9 | Containers, Images, Networks, Volumes, Image builder, Registries, Machines, System, Activity |
| ⌘K | All commands |
| ⌘, | Settings |
| Esc | Close the form, or else the detail panel |
| Tab / ⇧Tab | Next / previous field |
| ⌘Q | Quit (stopping services first, if set) |

### Settings and saved state

Both files live in `~/Library/Application Support/Containerize/`.

**`settings.json`** (preferences):

| Key | Default | Meaning |
|---|---|---|
| `stop_services_on_quit` | `true` | Run `container system stop` when quitting |
| `restart_containers` | `true` | Start again the containers that were running when quitting stopped them |
| `confirm_destructive` | `true` | Ask before deleting, cleaning up, killing or stopping services |
| `refresh_seconds` | `5` | Auto-refresh interval; `0` turns it (and usage history) off |
| `debug` | `false` | Add `--debug` to every command |
| `check_for_updates` | `true` | Look for new container tool releases every few hours |
| `appearance` | `"system"` | `"system"`, `"light"` or `"dark"` |
| `program` | `""` | Path to the `container` binary. Empty means `PATH`, then `/usr/local/bin`, `/opt/homebrew/bin`, `~/.local/bin`, `~/bin`. The fallbacks matter because apps opened from Finder get a minimal `PATH` without `/usr/local/bin` |

**`session.json`** (state): `running_at_quit`, the containers to restart. It's read once at
launch and then cleared.

**Environment variables:**

| Variable | Effect |
|---|---|
| `CONTAINERIZE_CLI` | Use this binary instead of the setting. While set, nothing is saved to either file, so development against the mock never touches your real preferences |
| `MOCK_CONTAINER_LOG` | Only read by the mock CLI: appends every invocation to this file |
| `MOCK_CONTAINER_VERSION` | Only read by the mock CLI: the version it reports (default `1.7.1`) |

---

## Testing

```bash
cargo test --workspace                          # everything
cargo test -p container-cli                     # the command crate only (no GPUI build)
cargo test -p container-cli --test schema       # audits against saved and installed CLIs
cargo run  -p container-cli --example audit     # print model vs installed CLI differences
cargo run  -p container-cli --example status    # read-only commands against the real CLI
```

| Suite | Tests | Covers |
|---|---|---|
| `container-cli` unit | 9 | Shell quoting; global flags after the path; port mapping, key=value and value-enum parsing; lenient JSON parsing; sizes; **finding the binary outside a minimal `PATH`** |
| `tests/argv.rs` | 11 | Exact argv for commands in every group: flag order, positionals after flags, extra words, generic resources, nested conversions, display, `--debug`, a missing binary |
| `tests/form.rs` | 4 | **Every** command builds from its path; **every** field of every command round-trips through its editor; editing produces the right argv; validation rejects bad values; special fields |
| `tests/schema.rs` | 9 | The whole model **audited** against the saved 1.7.1 help dumps **and the installed CLI** (if there is one); unique paths; `check` allows, names missing flags, rejects missing commands, trusts unverified plugins; support queries; raw commands; the runner refuses before spawning |
| App unit (`src/`) | 21 | Catalog completeness; job output (`\r`, ANSI); **Cancel stops helpers and reports promptly; jobs finish even when a helper holds their output**; restart decisions; version comparison; recreate mapping; chart axis maxima; dates, references; layout breakpoints and **resize hysteresis** |
| Doc tests | 2 | Crate examples |

**Schema tests** are what keep the model honest. They fail when a flag has the wrong shape, or
when the CLI has something the model can't produce. Missing items, where the CLI is older than the
model, are printed but don't fail. `model_fits_installed_cli` skips itself when there's no
`container` on `PATH`.

**UI testing.** There are no automated UI tests. To try the UI safely, run against the [mock
CLI](#tools), whose stats change over time so the charts move. Things worth checking by hand:
- light and dark mode;
- resizing past each breakpoint;
- the Escape key;
- a destructive action's confirmation;
- an edit that fails, then "Restore previous version";
- quitting with stop on and off.

## Tools

**Mock CLI** (`tools/mock-cli`): a bash stand-in for `container`.
- Answers `--experimental-dump-help` from the 1.7.1 fixture, and its three plugins do the same.
- Every list and status command returns synthetic sample data from `data/`. Stats change on every
  call.
- `logs --follow` streams lines, and `image pull` prints `\r` progress.
- `image delete …missing…` fails, for testing errors. Anything else prints `ok: …`.
- Nothing it does touches real containers.

```bash
MOCK_CONTAINER_LOG=/tmp/mock.log CONTAINERIZE_CLI="$PWD/tools/mock-cli/bin/container" cargo run
```

**Icon** (`tools/icon/make_icon.swift`): draws the icon with Core Graphics on Apple's macOS icon
grid (1024 canvas, 824 superellipse body, drop shadow) and writes an `.iconset`. Corrugation
details drop out below 64 px.

```bash
scripts/bundle.sh --icon          # redraw the icon, then build the app
```

**Bundle** (`scripts/bundle.sh`):
1. Builds a release.
2. Assembles `target/release/Containerize.app`, with an `Info.plist` and the icon.
3. Signs it ad hoc.

**Fixtures** (`crates/container-cli/tests/fixtures/save.sh`): saves the installed CLI's help dumps
(the CLI and its `build`, `builder` and `cluster` plugins) as `tests/fixtures/<version>/`.

## Keeping up with new CLI versions

| The CLI gained… | Change |
|---|---|
| A flag on one command | One field in its `cli_args!` struct: `pub quiet: bool = "--quiet",` |
| A flag on several commands | One field in the shared group in `options.rs` |
| A subcommand | A `cli_args!` struct, plus one line in its group: `Prune(ImagePrune) = "prune",` |
| A command group | A `command_group!` enum `in Command::Foo`, plus a variant on `Command` |
| A new value type | `newtype!` or `value_enum!` in `types.rs` |
| Something you need *today* | The `extra` field on `run`/`create`/`build`, or `Command::Raw` |

The form, preview, schema, audit and capability checks all follow automatically. To pin a release,
run `tests/fixtures/save.sh` and add its version to `fixture_versions()` in `tests/schema.rs`. Then
`cargo test -p container-cli --test schema` lists every gap and mismatch. Optionally, add a title,
essential fields and labels to `catalog.rs`.

## Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| "Container services aren't running", even though they seem to be | An older apiserver is still running after a CLI update; the health check can't decode it. The CLI then reports "Plugins are unavailable" | **Restart services** on the startup screen |
| `failed to start process … keyNotFound "inheritable"`, then `expected to be in booted state` | The container was created by an older CLI version, whose saved settings the new one can't read | **Edit and recreate…** in the error notification (volumes are kept) |
| A container starts, then stops at once (`EACCES … lost+found`) | The image runs as a non-root user that can't read the volume's root-only `lost+found` | Edit the container: **More options → Process → User** = `root` |
| A volume says hundreds of GB | Volumes are sparse files: that's their maximum | The app shows real disk use next to the maximum |
| A port shows nothing | The container stopped (check Logs), or the app listens on another port | The Logs tab; check the port mapping |
| Something isn't available | The installed CLI is older than the model | Update `container`; the form lists what your version lacks |

## Design decisions

- **A separate crate for the CLI model.** It has no GPUI dependency, so its tests build in
  seconds, and it could also drive a CLI tool or a different UI.
- **Runtime capabilities, not `cfg!`.** `cfg!` is decided when the app is compiled. The installed
  CLI version is only known on the user's Mac, and it changes with updates.
- **The CLI describes itself.** The help dump is the source of truth for what's supported, the help
  text and the defaults. There's no hand-maintained version table.
- **Typed model, generic forms.** Types catch mistakes and validate input. Macros generate rendering,
  schema and field access from one declaration, so they can't drift apart.
- **Lenient output parsing.** A newer CLI that adds or moves fields still loads, and raw JSON is
  kept for inspection.
- **Plain GPUI.** `gpui-component` targets `gpui-pre`, a separate prerelease crate whose types don't
  mix with `gpui` 0.3. The small component set here is enough.

## Known limitations

- **macOS and Apple silicon only.** That's what `container` itself supports.
- **No built-in terminal.** Interactive sessions open in Terminal.app.
- **Usage history isn't saved** between launches.
- **Output types follow the 1.7.1 source.** `cluster list` JSON isn't typed yet (the Clusters
  commands are in All commands).
- **Values are passed as separate words** (`--name web`). A value starting with `-` could be read
  as a flag by the CLI.
- **No automated UI tests.** The command layer and app logic are unit-tested; views are checked by
  hand against the mock CLI.
- **`--experimental-dump-help` is experimental** in Swift Argument Parser. If a future CLI drops it,
  detection fails gracefully: nothing is gated, and errors come from the CLI itself.
