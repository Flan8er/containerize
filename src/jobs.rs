//! Running commands in the background with live output.
//!
//! Each job runs on its own thread; output is collected into a shared
//! buffer the store polls. Progress lines that redraw with `\r` replace the
//! previous line, and ANSI color codes are stripped.

use std::io::{self, Read};
use std::path::Path;
use std::process::{Command as Process, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use container_cli::args::shell_join;
use container_cli::{Command, ContainerCli};

const MAX_LINES: usize = 5_000;
/// A running job that has printed nothing for this long might be stuck.
pub const STALL_AFTER: Duration = Duration::from_secs(45);
/// After the process exits, how long to wait for its last output. Helpers it
/// started can keep the pipes open long after, so don't wait for them.
const DRAIN_GRACE: Duration = Duration::from_secs(2);

/// How a command is run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    /// Directly, capturing output.
    Direct,
    /// Through macOS's administrator password prompt.
    Admin,
    /// In a new Terminal window, for interactive commands.
    Terminal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputLine {
    pub text: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobStatus {
    Running,
    Succeeded,
    Failed(String),
    Cancelled,
}

impl JobStatus {
    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running)
    }
}

#[derive(Default)]
struct Shared {
    lines: Vec<OutputLine>,
    /// Bumped on every change, so pollers can tell when to redraw.
    generation: u64,
    /// The last stdout/stderr line ended with `\r`: the next text replaces it.
    replace_last: [bool; 2],
    end: Option<JobStatus>,
}

/// A running or finished command.
pub struct Job {
    pub id: usize,
    pub title: String,
    pub command_line: String,
    pub command: Command,
    pub launch: Launch,
    pub started: Instant,
    pub finished: Option<Instant>,
    pub status: JobStatus,
    /// Background jobs (log followers, refreshes) stay out of the activity list.
    pub quiet: bool,
    /// Cancel was pressed; the process is being stopped.
    pub cancelling: bool,
    /// When output last arrived (or the job started).
    pub last_output: Instant,
    seen_generation: u64,
    shared: Arc<Mutex<Shared>>,
    cancel: Arc<AtomicBool>,
}

impl Job {
    pub fn start(
        id: usize,
        title: impl Into<String>,
        cli: &ContainerCli,
        command: Command,
        launch: Launch,
        stdin: Option<String>,
        quiet: bool,
    ) -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let cancel = Arc::new(AtomicBool::new(false));
        let command_line = cli.display(&command);

        let process = match launch {
            Launch::Direct => cli.check(&command).map_err(|e| e.to_string()).map(|()| {
                let mut p = cli.process(&command);
                p.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
                p
            }),
            Launch::Admin => {
                let program = cli
                    .resolved_program()
                    .unwrap_or_else(|| cli.program_path().to_path_buf());
                let line = format!("{} {}", quote(&program.to_string_lossy()), shell_join(cli.argv(&command)));
                let mut p = Process::new("/usr/bin/osascript");
                p.arg("-e").arg(format!(
                    "do shell script \"{}\" with administrator privileges",
                    applescript_escape(&line)
                ));
                p.stdin(Stdio::null());
                Ok(p)
            }
            Launch::Terminal => {
                let program = cli
                    .resolved_program()
                    .unwrap_or_else(|| cli.program_path().to_path_buf());
                let line = format!("{} {}", quote(&program.to_string_lossy()), shell_join(cli.argv(&command)));
                let mut p = Process::new("/usr/bin/osascript");
                p.arg("-e")
                    .arg(format!(
                        "tell application \"Terminal\" to do script \"{}\"",
                        applescript_escape(&line)
                    ))
                    .arg("-e")
                    .arg("tell application \"Terminal\" to activate");
                p.stdin(Stdio::null());
                Ok(p)
            }
        };

        let job = Self {
            id,
            title: title.into(),
            command_line,
            command,
            launch,
            started: Instant::now(),
            finished: None,
            status: JobStatus::Running,
            quiet,
            cancelling: false,
            last_output: Instant::now(),
            seen_generation: 0,
            shared: shared.clone(),
            cancel: cancel.clone(),
        };

        match process {
            Ok(process) => {
                thread::spawn(move || run(process, stdin, shared, cancel));
            }
            Err(message) => {
                let mut s = shared.lock().unwrap();
                s.end = Some(JobStatus::Failed(message));
                s.generation += 1;
            }
        }
        job
    }

    pub fn cancel(&mut self) {
        if self.status.is_running() {
            self.cancelling = true;
            self.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// How long it's been running without printing anything, once that's
    /// long enough to be worth mentioning.
    pub fn quiet_for(&self) -> Option<Duration> {
        let quiet = self.last_output.elapsed();
        (self.status.is_running() && quiet >= STALL_AFTER).then_some(quiet)
    }

    /// The most recent non-empty output line.
    pub fn last_line(&self) -> Option<String> {
        let s = self.shared.lock().unwrap();
        s.lines.iter().rev().find(|l| !l.text.trim().is_empty()).map(|l| l.text.trim().to_owned())
    }

    /// Picks up new output and the exit status. Returns true if anything changed.
    pub fn poll(&mut self) -> bool {
        let shared = self.shared.lock().unwrap();
        let changed = shared.generation != self.seen_generation;
        if changed {
            self.last_output = Instant::now();
        }
        self.seen_generation = shared.generation;
        if let Some(end) = &shared.end
            && self.status.is_running()
        {
            self.status = end.clone();
            self.finished = Some(Instant::now());
        }
        changed
    }

    pub fn lines(&self) -> Vec<OutputLine> {
        self.shared.lock().unwrap().lines.clone()
    }

    pub fn duration(&self) -> Duration {
        self.finished.unwrap_or_else(Instant::now) - self.started
    }
}

fn run(mut process: Process, stdin: Option<String>, shared: Arc<Mutex<Shared>>, cancel: Arc<AtomicBool>) {
    use std::os::unix::process::CommandExt;
    process.stdout(Stdio::piped()).stderr(Stdio::piped());
    // Its own process group, so Cancel can stop the helpers it starts too.
    process.process_group(0);
    let mut child = match process.spawn() {
        Ok(child) => child,
        Err(e) => {
            finish(&shared, JobStatus::Failed(format!("couldn't start: {e}")));
            return;
        }
    };
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        thread::spawn(move || {
            use std::io::Write;
            let _ = pipe.write_all(text.as_bytes());
        });
    }
    let readers = [
        child.stdout.take().map(|p| spawn_reader(p, 0, shared.clone())),
        child.stderr.take().map(|p| spawn_reader(p, 1, shared.clone())),
    ];

    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            stop_group(&mut child);
            // Report it right away; stray output pipes don't hold it up.
            finish(&shared, JobStatus::Cancelled);
            return;
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break JobStatus::Succeeded,
            Ok(Some(status)) => {
                let code = status.code().map_or_else(|| "a signal".to_owned(), |c| format!("code {c}"));
                break JobStatus::Failed(format!("exited with {code}"));
            }
            Ok(None) => thread::sleep(Duration::from_millis(40)),
            Err(e) => break JobStatus::Failed(e.to_string()),
        }
    };
    // Give the readers a moment for the last lines, but don't wait on
    // helpers that inherited the pipes and are still running.
    let deadline = Instant::now() + DRAIN_GRACE;
    while readers.iter().flatten().any(|r| !r.is_finished()) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    // A failure's most useful message is usually its last error line.
    let status = match status {
        JobStatus::Failed(fallback) => {
            let s = shared.lock().unwrap();
            let reason = s
                .lines
                .iter()
                .rev()
                .find(|l| l.is_error && !l.text.trim().is_empty())
                .or_else(|| s.lines.iter().rev().find(|l| !l.text.trim().is_empty()))
                .map(|l| l.text.trim().trim_start_matches("Error: ").to_owned());
            JobStatus::Failed(reason.unwrap_or(fallback))
        }
        other => other,
    };
    finish(&shared, status);
}

/// Asks the process group to stop (SIGTERM), then forces it (SIGKILL).
fn stop_group(child: &mut std::process::Child) {
    let group = format!("-{}", child.id());
    let _ = Process::new("/bin/kill").args(["-TERM", "--", &group]).status();
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        thread::sleep(Duration::from_millis(40));
    }
    let _ = Process::new("/bin/kill").args(["-KILL", "--", &group]).status();
    let _ = child.kill();
    let _ = child.wait();
}

fn finish(shared: &Mutex<Shared>, status: JobStatus) {
    let mut s = shared.lock().unwrap();
    s.end = Some(status);
    s.generation += 1;
}

fn spawn_reader(
    mut pipe: impl Read + Send + 'static,
    stream: usize,
    shared: Arc<Mutex<Shared>>,
) -> thread::JoinHandle<io::Result<()>> {
    thread::spawn(move || {
        let mut buf = [0u8; 8192];
        let mut pending = Vec::new();
        loop {
            let n = pipe.read(&mut buf)?;
            if n == 0 {
                if !pending.is_empty() {
                    push_text(&shared, stream, &pending, false);
                }
                return Ok(());
            }
            for &b in &buf[..n] {
                match b {
                    b'\n' | b'\r' => {
                        push_text(&shared, stream, &pending, b == b'\r');
                        pending.clear();
                    }
                    _ => pending.push(b),
                }
            }
        }
    })
}

fn push_text(shared: &Mutex<Shared>, stream: usize, bytes: &[u8], carriage_return: bool) {
    let text = strip_ansi(&String::from_utf8_lossy(bytes));
    let mut s = shared.lock().unwrap();
    // `\r\n` arrives as an empty segment after `\r`: nothing to replace.
    if text.is_empty() && s.replace_last[stream] && !carriage_return {
        s.replace_last[stream] = false;
        return;
    }
    let line = OutputLine { text, is_error: stream == 1 };
    if s.replace_last[stream]
        && let Some(last) = s.lines.iter_mut().rev().find(|l| l.is_error == (stream == 1))
    {
        *last = line;
    } else {
        s.lines.push(line);
        if s.lines.len() > MAX_LINES {
            let excess = s.lines.len() - MAX_LINES;
            s.lines.drain(..excess);
        }
    }
    s.replace_last[stream] = carriage_return;
    s.generation += 1;
}

/// Removes ANSI escape sequences (colors, cursor movement).
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

fn applescript_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn quote(s: &str) -> String {
    shell_join([s])
}

/// Starts `container system stop` and doesn't wait: for when the app is
/// quitting faster than the command can finish.
pub fn spawn_detached(program: &Path, args: &[&str]) {
    let _ = Process::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `sh -c script` the way a job does; returns its shared state.
    fn start(script: &str) -> (Arc<Mutex<Shared>>, Arc<AtomicBool>) {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let cancel = Arc::new(AtomicBool::new(false));
        let mut p = Process::new("/bin/sh");
        p.arg("-c").arg(script).stdin(Stdio::null());
        let (s, c) = (shared.clone(), cancel.clone());
        thread::spawn(move || run(p, None, s, c));
        (shared, cancel)
    }

    fn wait_for_end(shared: &Mutex<Shared>, limit: Duration) -> Option<JobStatus> {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            if let Some(end) = shared.lock().unwrap().end.clone() {
                return Some(end);
            }
            thread::sleep(Duration::from_millis(20));
        }
        None
    }

    #[test]
    fn cancel_stops_helpers_that_hold_the_output_open() {
        // Like `container`, it starts a helper that inherits stdout and outlives it.
        let marker = std::env::temp_dir().join(format!("job-cancel-{}", std::process::id()));
        let script = format!("(sleep 30; touch {}) & sleep 30", marker.display());
        let (shared, cancel) = start(&script);
        thread::sleep(Duration::from_millis(200));
        let asked = Instant::now();
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(wait_for_end(&shared, Duration::from_secs(5)), Some(JobStatus::Cancelled));
        assert!(asked.elapsed() < Duration::from_secs(4), "took {:?}", asked.elapsed());
        // The helper was stopped with the group, so it never gets to run on.
        thread::sleep(Duration::from_millis(300));
        assert!(!marker.exists());
    }

    #[test]
    fn finishes_even_when_a_helper_keeps_the_output_open() {
        let (shared, _) = start("sleep 5 & echo started");
        let end = wait_for_end(&shared, Duration::from_secs(5));
        assert_eq!(end, Some(JobStatus::Succeeded));
        let lines: Vec<String> = shared.lock().unwrap().lines.iter().map(|l| l.text.clone()).collect();
        assert_eq!(lines, ["started"]);
    }

    #[test]
    fn strips_colors() {
        assert_eq!(strip_ansi("\u{1b}[32mok\u{1b}[0m done"), "ok done");
    }

    #[test]
    fn carriage_returns_redraw_the_line() {
        let shared = Mutex::new(Shared::default());
        push_text(&shared, 0, b"10%", true);
        push_text(&shared, 0, b"50%", true);
        push_text(&shared, 0, b"100%", false);
        push_text(&shared, 0, b"done", false);
        let lines: Vec<_> = shared.lock().unwrap().lines.iter().map(|l| l.text.clone()).collect();
        assert_eq!(lines, ["100%", "done"]);
    }
}
