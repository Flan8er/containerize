//! Running commands against the real binary.
//!
//! Everything here blocks. From GPUI, call it inside
//! `cx.background_spawn(...)` and send the result back to the view.
//!
//! ```no_run
//! use container_cli::prelude::*;
//!
//! // At startup: read what the installed CLI supports.
//! let cli = ContainerCli::new().detect()?;
//! println!("container {}", cli.capabilities().and_then(|c| c.version()).unwrap_or("?"));
//!
//! // Later: unsupported commands fail before anything is spawned.
//! let out = cli.run(&Command::from(SystemVersion::default()))?;
//! # Ok::<(), CliError>(())
//! ```

use std::env;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command as Process, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::args::{ToArgs, shell_join};

use crate::capabilities::{Capabilities, Unsupported};
use crate::command::Command;
use crate::system::SystemVersion;
use crate::types::Format;

const DUMP_HELP: &str = "--experimental-dump-help";

/// Something that can run a [`Command`]. The app talks to this trait, so a
/// fake can stand in for the CLI in UI tests.
pub trait Runner: Send + Sync {
    fn run(&self, cmd: &Command) -> Result<CommandOutput, CliError>;
}

/// The `container` binary, the global options applied to every call, and,
/// once detected, what the installed version supports.
///
/// Methods take a [`Command`], not a bare leaf such as `ImagePull`: only the
/// root knows the full subcommand path. Convert with `.into()`.
#[derive(Debug, Clone)]
pub struct ContainerCli {
    program: PathBuf,
    debug: bool,
    timeout: Option<Duration>,
    capabilities: Option<Arc<Capabilities>>,
}

impl Default for ContainerCli {
    fn default() -> Self {
        Self {
            program: PathBuf::from("container"),
            debug: false,
            timeout: None,
            capabilities: None,
        }
    }
}

impl ContainerCli {
    pub fn new() -> Self {
        Self::default()
    }

    /// Uses this binary instead of `container` from `PATH`.
    pub fn program(mut self, program: impl Into<PathBuf>) -> Self {
        self.program = program.into();
        self
    }

    /// Adds `--debug` to every command.
    pub fn debug(mut self, debug: bool) -> Self {
        self.debug = debug;
        self
    }

    /// Kills [`output`](Self::output) calls that run longer than this.
    pub fn timeout(mut self, timeout: Option<Duration>) -> Self {
        self.timeout = timeout;
        self
    }

    /// The binary this runs, as configured (`container` unless changed).
    pub fn program_path(&self) -> &Path {
        &self.program
    }

    /// The binary's full path: as given, found on `PATH`, or found in a
    /// standard install location (see [`resolve_program`]).
    pub fn resolved_program(&self) -> Option<PathBuf> {
        resolve_program(&self.program)
    }

    /// What actually gets spawned: the resolved full path when there is
    /// one, so running doesn't depend on the caller's `PATH`.
    fn executable(&self) -> PathBuf {
        self.resolved_program().unwrap_or_else(|| self.program.clone())
    }

    /// Checks every command against these capabilities before running it.
    pub fn with_capabilities(mut self, capabilities: Capabilities) -> Self {
        self.capabilities = Some(Arc::new(capabilities));
        self
    }

    /// Reads the installed CLI's capabilities and checks every later command
    /// against them. Call once at startup.
    pub fn detect(self) -> Result<Self, CliError> {
        let capabilities = self.read_capabilities()?;
        Ok(self.with_capabilities(capabilities))
    }

    /// The capabilities in use, if detected.
    pub fn capabilities(&self) -> Option<&Capabilities> {
        self.capabilities.as_deref()
    }

    /// Asks the installed CLI, and each CLI plugin next to it, for its
    /// command tree, and its version.
    ///
    /// A plugin that can't be described is marked unverified rather than
    /// failing the whole read, so its commands stay usable.
    pub fn read_capabilities(&self) -> Result<Capabilities, CliError> {
        let root = self.run_words(&self.executable(), &[DUMP_HELP])?;
        let mut caps = Capabilities::from_dump(&root).map_err(|e| CliError::Parse {
            what: "the container help dump",
            message: e.to_string(),
        })?;

        if let Ok(version) = self.version() {
            caps.set_version(version);
        }

        for (name, binary) in self.cli_plugins() {
            if caps.command(&[name.as_str()]).is_some() {
                continue; // a built-in command wins over a plugin of the same name
            }
            let described = self
                .run_words(&binary, &[DUMP_HELP])
                .ok()
                .and_then(|json| caps.add_plugin_dump(&name, &json).ok());
            if described.is_none() {
                caps.mark_unverified(name);
            }
        }
        Ok(caps)
    }

    /// The CLI's version, from `container system version --format json`.
    pub fn version(&self) -> Result<String, CliError> {
        let cmd = Command::from(SystemVersion {
            format: Some(Format::Json),
        });
        let json = self.run_words(&self.executable(), &self.argv(&cmd))?;
        let parse_error = |message: String| CliError::Parse {
            what: "`container system version` output",
            message,
        };
        let entries: Vec<serde_json::Value> =
            serde_json::from_str(&json).map_err(|e| parse_error(e.to_string()))?;
        entries
            .iter()
            .find(|e| e["appName"] == "container")
            .and_then(|e| e["version"].as_str())
            .map(str::to_owned)
            .ok_or_else(|| parse_error("no entry for the container CLI".to_owned()))
    }

    /// Runs a `--format json` command and parses its output.
    pub fn json<T: serde::de::DeserializeOwned>(&self, cmd: &Command) -> Result<T, CliError> {
        let out = self.output(cmd)?;
        crate::output::parse(&out.stdout).map_err(|e| CliError::Parse {
            what: "command output",
            message: e.to_string(),
        })
    }

    /// Like [`json`](Self::json), for lists: keeps each item's raw JSON.
    pub fn json_list<T: serde::de::DeserializeOwned>(
        &self,
        cmd: &Command,
    ) -> Result<Vec<crate::output::WithRaw<T>>, CliError> {
        let out = self.output(cmd)?;
        crate::output::parse_list(&out.stdout).map_err(|e| CliError::Parse {
            what: "command output",
            message: e.to_string(),
        })
    }

    /// `system status`, which exits non-zero (but still prints JSON) when
    /// the services aren't running.
    pub fn system_status(&self) -> Result<crate::output::SystemStatusInfo, CliError> {
        let cmd = Command::from(crate::system::SystemStatus {
            format: Some(Format::Json),
            ..Default::default()
        });
        let stdout = match self.output(&cmd) {
            Ok(out) => out.stdout,
            Err(CliError::Failed { stdout, .. }) if stdout.trim_start().starts_with('{') => stdout,
            Err(CliError::Failed { stdout, stderr, .. }) => {
                // Older CLIs print plain text such as "apiserver is not running".
                let text = if stdout.trim().is_empty() {
                    stderr
                } else {
                    stdout
                };
                return Ok(crate::output::SystemStatusInfo {
                    status: if text.contains("not running") {
                        "not running".into()
                    } else {
                        text.trim().to_owned()
                    },
                    ..Default::default()
                });
            }
            Err(e) => return Err(e),
        };
        crate::output::parse(&stdout).map_err(|e| CliError::Parse {
            what: "`system status` output",
            message: e.to_string(),
        })
    }

    /// The argv after the program name, global options included.
    pub fn argv(&self, cmd: &Command) -> Vec<String> {
        let global: &[&str] = if self.debug { &["--debug"] } else { &[] };
        cmd.to_arg_list().to_argv(global)
    }

    /// The command as a shell line, for display.
    pub fn display(&self, cmd: &Command) -> String {
        let program = self.program.to_string_lossy();
        let argv = self.argv(cmd);
        if argv.is_empty() {
            program.into_owned()
        } else {
            format!("{program} {}", shell_join(argv))
        }
    }

    /// Whether the detected CLI accepts this command. Always `Ok` before
    /// [`detect`](Self::detect).
    pub fn check(&self, cmd: &Command) -> Result<(), Unsupported> {
        match &self.capabilities {
            Some(caps) => caps.check(cmd),
            None => Ok(()),
        }
    }

    /// A process ready to configure and spawn. Not checked against the
    /// capabilities; [`output`](Self::output) and [`spawn`](Self::spawn) are.
    pub fn process(&self, cmd: &Command) -> Process {
        let mut process = Process::new(self.executable());
        process.args(self.argv(cmd));
        process
    }

    /// Runs to completion and collects the output. A non-zero exit is an error.
    pub fn output(&self, cmd: &Command) -> Result<CommandOutput, CliError> {
        self.check(cmd)?;
        let argv = self.argv(cmd);
        let mut process = self.process(cmd);
        let (code, stdout, stderr) = self.finish(&mut process, &argv)?;
        if code == Some(0) {
            Ok(CommandOutput { stdout, stderr })
        } else {
            Err(CliError::Failed {
                argv,
                code,
                stdout,
                stderr,
            })
        }
    }

    /// Starts with piped stdio and returns at once, for streaming commands
    /// (`logs --follow`, `stats`, attached `run`) and `registry login
    /// --password-stdin`.
    pub fn spawn(&self, cmd: &Command) -> Result<Child, CliError> {
        self.check(cmd)?;
        self.process(cmd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|source| CliError::Spawn {
                argv: self.argv(cmd),
                source,
            })
    }

    /// Runs any binary with these words and returns its stdout.
    fn run_words(&self, program: &Path, words: &[impl AsRef<OsStr>]) -> Result<String, CliError> {
        let argv: Vec<String> = words
            .iter()
            .map(|w| w.as_ref().to_string_lossy().into_owned())
            .collect();
        let mut process = Process::new(program);
        process.args(words);
        let (code, stdout, stderr) = self.finish(&mut process, &argv)?;
        if code == Some(0) {
            Ok(stdout)
        } else {
            Err(CliError::Failed {
                argv,
                code,
                stdout,
                stderr,
            })
        }
    }

    /// Runs a prepared process under this CLI's timeout.
    fn finish(
        &self,
        process: &mut Process,
        argv: &[String],
    ) -> Result<(Option<i32>, String, String), CliError> {
        run_with_timeout(process, self.timeout)
            .map_err(|source| CliError::Spawn {
                argv: argv.to_vec(),
                source,
            })?
            .ok_or_else(|| CliError::TimedOut {
                argv: argv.to_vec(),
                after: self.timeout.unwrap_or_default(),
            })
    }

    /// CLI plugins installed next to the binary, as `(name, executable)`.
    ///
    /// Plugins live in `<prefix>/libexec/container/plugins/<name>/`, where
    /// `<prefix>/bin/container` is the binary. Service plugins (those whose
    /// `config.toml` has a `[servicesConfig]` section) aren't commands and
    /// are skipped.
    fn cli_plugins(&self) -> Vec<(String, PathBuf)> {
        let Some(binary) = resolve_program(&self.program) else {
            return Vec::new();
        };
        let Some(prefix) = binary.parent().and_then(Path::parent) else {
            return Vec::new();
        };
        let Ok(entries) = fs::read_dir(prefix.join("libexec/container/plugins")) else {
            return Vec::new();
        };

        let mut plugins: Vec<(String, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let dir = entry.path();
                let config = fs::read_to_string(dir.join("config.toml")).ok()?;
                let is_service = config
                    .lines()
                    .any(|l| l.trim_start().starts_with("[servicesConfig"));
                let executable = dir.join("bin").join(&name);
                (!is_service && executable.is_file()).then_some((name, executable))
            })
            .collect();
        plugins.sort();
        plugins
    }
}

/// Runs to completion, or kills the process after `timeout`. Returns the
/// exit code (None if killed by a signal) and output, or `None` on timeout.
fn run_with_timeout(
    process: &mut Process,
    timeout: Option<Duration>,
) -> io::Result<Option<(Option<i32>, String, String)>> {
    use std::io::Read;

    let mut child = process
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // Drain both pipes on threads so a chatty process can't block on a full pipe.
    fn drain(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
        thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut buf);
            }
            String::from_utf8_lossy(&buf).into_owned()
        })
    }
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());

    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if timeout.is_some_and(|t| started.elapsed() >= t) {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(15));
    };
    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();
    Ok(Some((status.code(), stdout, stderr)))
}

/// Finds the program on `PATH` if it's a bare name, and follows symlinks.
/// Finds a bare program name on `PATH`, then in standard install
/// locations, and follows symlinks.
///
/// The fallback matters for GUI apps: launched from Finder or `open`, a Mac
/// app gets a minimal `PATH` (`/usr/bin:/bin:/usr/sbin:/sbin`) without
/// `/usr/local/bin`, where Apple's installer puts `container`.
fn resolve_program(program: &Path) -> Option<PathBuf> {
    resolve_in(program, env::var_os("PATH"), &fallback_dirs())
}

fn fallback_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/usr/local/bin"), PathBuf::from("/opt/homebrew/bin")];
    if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        dirs.push(home.join(".local/bin"));
        dirs.push(home.join("bin"));
    }
    dirs
}

fn resolve_in(program: &Path, path: Option<std::ffi::OsString>, fallbacks: &[PathBuf]) -> Option<PathBuf> {
    let found = if program.components().count() > 1 {
        program.to_path_buf()
    } else {
        let on_path = path.map(|p| env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
        on_path
            .iter()
            .chain(fallbacks)
            .map(|dir| dir.join(program))
            .find(|p| p.is_file())?
    };
    found.canonicalize().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("container-cli-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_the_binary_outside_a_minimal_path() {
        // A GUI app's PATH doesn't include the install location.
        let install = temp_dir("install");
        fs::write(install.join("container"), "").unwrap();
        let found = resolve_in(
            Path::new("container"),
            Some("/usr/bin:/bin:/usr/sbin:/sbin".into()),
            std::slice::from_ref(&install),
        );
        assert_eq!(found, install.join("container").canonicalize().ok());
    }

    #[test]
    fn path_wins_over_fallbacks_and_paths_are_used_as_given() {
        let on_path = temp_dir("path");
        let fallback = temp_dir("fallback");
        for dir in [&on_path, &fallback] {
            fs::write(dir.join("container"), "").unwrap();
        }
        let found = resolve_in(Path::new("container"), Some(on_path.clone().into_os_string()), &[fallback]);
        assert_eq!(found, on_path.join("container").canonicalize().ok());

        let explicit = on_path.join("container");
        assert_eq!(resolve_in(&explicit, None, &[]), explicit.canonicalize().ok());
        assert_eq!(resolve_in(Path::new("nope"), Some("/usr/bin".into()), &[]), None);
    }
}

impl Runner for ContainerCli {
    fn run(&self, cmd: &Command) -> Result<CommandOutput, CliError> {
        self.output(cmd)
    }
}

/// What a successful command printed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug)]
pub enum CliError {
    /// The installed CLI doesn't support this command or one of its flags.
    /// Nothing was run.
    Unsupported(Unsupported),
    /// The binary couldn't be started (not installed, not executable, …).
    Spawn {
        argv: Vec<String>,
        source: io::Error,
    },
    /// The command ran and exited non-zero. Some commands report through
    /// stdout here (`system status` prints "apiserver is not running").
    Failed {
        argv: Vec<String>,
        code: Option<i32>,
        stdout: String,
        stderr: String,
    },
    /// The command didn't finish in time and was stopped.
    TimedOut { argv: Vec<String>, after: Duration },
    /// The CLI's output wasn't in the expected shape.
    Parse { what: &'static str, message: String },
}

impl From<Unsupported> for CliError {
    fn from(e: Unsupported) -> Self {
        Self::Unsupported(e)
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(e) => e.fmt(f),
            Self::Spawn { argv, source } => {
                write!(
                    f,
                    "could not start `container {}`: {source}",
                    shell_join(argv)
                )
            }
            Self::Failed {
                argv,
                code,
                stdout,
                stderr,
            } => {
                let code = code.map_or_else(|| "a signal".to_owned(), |c| format!("code {c}"));
                write!(f, "`container {}` exited with {code}", shell_join(argv))?;
                let reason = match stderr.trim() {
                    "" => stdout.trim(),
                    s => s,
                };
                if !reason.is_empty() {
                    write!(f, ": {reason}")?;
                }
                Ok(())
            }
            Self::TimedOut { argv, after } => write!(
                f,
                "`container {}` didn't finish within {}s",
                shell_join(argv),
                after.as_secs()
            ),
            Self::Parse { what, message } => write!(f, "could not read {what}: {message}"),
        }
    }
}

impl std::error::Error for CliError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unsupported(e) => Some(e),
            Self::Spawn { source, .. } => Some(source),
            Self::Failed { .. } | Self::TimedOut { .. } | Self::Parse { .. } => None,
        }
    }
}
