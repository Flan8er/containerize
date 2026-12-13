//! Everything the app knows about the container system, and the work it runs.
//!
//! * Startup: read what the installed CLI can do, make sure the services are
//!   running (starting them if not), then load every list.
//! * Lists refresh after any command that changes them, and on a timer.
//! * Commands run as [`Job`]s with live output.
//! * On quit, the services are stopped (if the setting is on).

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use container_cli::output::*;
use container_cli::prelude::*;
use gpui::{Context, EventEmitter, Task};
use serde_json::Value;

use crate::catalog::{self, Kind};
use crate::jobs::{Job, JobStatus, Launch};
use crate::settings::{Session, Settings};

/// Lists load with this; a stuck CLI can't hang the app.
const LIST_TIMEOUT: Duration = Duration::from_secs(60);
const START_TIMEOUT: Duration = Duration::from_secs(300);
const STOP_TIMEOUT: Duration = Duration::from_secs(90);
/// How much usage history to keep.
pub const HISTORY: Duration = Duration::from_secs(15 * 60);

/// One stats sample for a container. Rates are per second since the
/// previous sample; `None` until there are two samples to compare.
#[derive(Debug, Clone, Copy)]
pub struct UsageSample {
    pub at: Instant,
    /// Percent of the CPUs the container was given (0–100).
    pub cpu: Option<f64>,
    pub memory: Option<u64>,
    pub net_in: Option<f64>,
    pub net_out: Option<f64>,
    pub disk_read: Option<f64>,
    pub disk_write: Option<f64>,
}

/// All running containers together.
#[derive(Debug, Clone, Copy)]
pub struct TotalSample {
    pub at: Instant,
    /// Percent of this Mac's CPUs.
    pub cpu: f64,
    pub memory: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// Reading the installed CLI.
    Detecting,
    /// Starting the container services.
    Starting,
    Ready,
    /// Something needs the user's attention before the app is useful.
    Problem(Problem),
    /// Stopping services before quitting.
    Quitting,
    /// Updating the container tool. Nothing else touches the services meanwhile.
    Updating(UpdateStep),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStep {
    StoppingServices,
    Installing,
}

/// The newest release of the container tool.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub published: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub kind: ProblemKind,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemKind {
    NotInstalled,
    WontStart,
    UpdateFailed,
}

/// One loaded list (or value), with its last error.
#[derive(Debug, Clone, Default)]
pub struct Res<T> {
    pub data: T,
    pub error: Option<String>,
    pub loaded: bool,
}

#[derive(Debug, Clone)]
pub enum StoreEvent {
    JobFinished { id: usize },
}

pub struct Store {
    pub settings: Settings,
    pub cli: ContainerCli,
    pub phase: Phase,
    /// When the current phase began.
    pub phase_since: Instant,
    pub latest_release: Option<Release>,
    pub release_checked: Option<Instant>,
    pub release_error: Option<String>,
    /// Where the running update writes its output.
    pub update_log: Option<std::path::PathBuf>,
    _update_checker: Option<Task<()>>,
    pub status: Res<Option<SystemStatusInfo>>,
    pub containers: Res<Vec<WithRaw<ContainerInfo>>>,
    pub stats: HashMap<String, ContainerStats>,
    /// Usage over time, per container, newest last.
    pub usage: HashMap<String, VecDeque<UsageSample>>,
    pub totals: VecDeque<TotalSample>,
    last_stats_at: Option<Instant>,
    pub images: Res<Vec<WithRaw<ImageInfo>>>,
    pub networks: Res<Vec<WithRaw<NetworkInfo>>>,
    pub volumes: Res<Vec<WithRaw<VolumeInfo>>>,
    /// Bytes each volume actually takes on disk. Volume images are sparse
    /// files: `sizeInBytes` is their maximum, not what they use.
    pub volume_usage: HashMap<String, u64>,
    pub registries: Res<Vec<WithRaw<RegistryInfo>>>,
    pub machines: Res<Vec<WithRaw<MachineInfo>>>,
    pub builder: Res<Vec<WithRaw<ContainerInfo>>>,
    pub dns: Res<Vec<String>>,
    pub disk: Res<Option<DiskUsage>>,
    pub properties: Res<Option<Value>>,
    pub jobs: Vec<Job>,
    /// The containers page is showing, so live stats are worth sampling.
    pub stats_wanted: bool,
    next_job: usize,
    /// Steps to run after a job succeeds (e.g. restart = stop, then start).
    then: HashMap<usize, Vec<Step>>,
    /// For a step that failed: the command that undoes the steps before it
    /// (e.g. recreate the container a failed edit deleted).
    restore: HashMap<usize, (String, Command)>,
    loading: HashSet<Kind>,
    poller: Option<Task<()>>,
    _refresher: Option<Task<()>>,
    services_stopped: bool,
    /// Containers to start again once the list loads (see `restart_containers`).
    pending_restart: Vec<String>,
    /// Restart jobs in progress: job id → container. Still "pending" until
    /// they succeed, so quitting mid-restart doesn't forget them.
    restarting: HashMap<usize, String>,
}

impl EventEmitter<StoreEvent> for Store {}

impl Store {
    pub fn new(settings: Settings, cx: &mut Context<Self>) -> Self {
        let cli = make_cli(&settings);
        let mut this = Self {
            settings,
            cli,
            phase: Phase::Detecting,
            phase_since: Instant::now(),
            latest_release: None,
            release_checked: None,
            release_error: None,
            update_log: None,
            _update_checker: None,
            status: Res::default(),
            containers: Res::default(),
            stats: HashMap::new(),
            usage: HashMap::new(),
            totals: VecDeque::new(),
            last_stats_at: None,
            images: Res::default(),
            networks: Res::default(),
            volumes: Res::default(),
            volume_usage: HashMap::new(),
            registries: Res::default(),
            machines: Res::default(),
            builder: Res::default(),
            dns: Res::default(),
            disk: Res::default(),
            properties: Res::default(),
            jobs: Vec::new(),
            stats_wanted: false,
            next_job: 0,
            then: HashMap::new(),
            restore: HashMap::new(),
            loading: HashSet::new(),
            poller: None,
            _refresher: None,
            services_stopped: false,
            pending_restart: Vec::new(),
            restarting: HashMap::new(),
        };
        this.start_refresh_timer(cx);
        this.start_update_checker(cx);
        this
    }

    pub fn capabilities(&self) -> Option<&Capabilities> {
        self.cli.capabilities()
    }

    pub fn version(&self) -> Option<&str> {
        self.capabilities().and_then(|c| c.version())
    }

    pub fn supports(&self, path: &[&str]) -> bool {
        self.capabilities().is_none_or(|c| c.supports(path))
    }

    pub fn services_running(&self) -> bool {
        self.status.data.as_ref().is_some_and(|s| s.is_running())
    }

    pub fn update_settings(&mut self, f: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let before = self.settings.clone();
        f(&mut self.settings);
        self.settings.save();
        if before.program != self.settings.program || before.debug != self.settings.debug {
            let caps = self.cli.capabilities().cloned();
            self.cli = make_cli(&self.settings);
            if let Some(caps) = caps
                && before.program == self.settings.program
            {
                self.cli = self.cli.clone().with_capabilities(caps);
            }
        }
        if before.refresh_seconds != self.settings.refresh_seconds {
            self.start_refresh_timer(cx);
        }
        cx.notify();
    }

    // -----------------------------------------------------------------
    // Startup

    /// Detects the CLI, starts the services if needed, and loads everything.
    pub fn boot(&mut self, cx: &mut Context<Self>) {
        self.set_phase(Phase::Detecting, cx);
        // The saved list is used once: take it, then clear it on disk. Merge
        // rather than replace, so booting again ("Try again") before the
        // restarts happened doesn't lose them.
        let mut session = Session::load();
        let saved = std::mem::take(&mut session.running_at_quit);
        session.save();
        if self.settings.restart_containers {
            for id in saved {
                if !self.pending_restart.contains(&id) {
                    self.pending_restart.push(id);
                }
            }
        } else {
            self.pending_restart.clear();
        }
        let cli = make_cli(&self.settings);
        cx.spawn(async move |this, cx| {
            let detect = cli.clone();
            let caps = cx
                .background_executor()
                .spawn(async move { detect.read_capabilities() })
                .await;
            let cli = match caps {
                Ok(caps) => cli.with_capabilities(caps),
                Err(CliError::Spawn { source, .. }) => {
                    let detail = format!(
                        "Containerize couldn't run `{}` ({source}). Install Apple's container tool, \
                         or set its location in Settings.",
                        cli.program_path().display()
                    );
                    this.update(cx, |this, cx| {
                        this.set_phase(
                            Phase::Problem(Problem {
                                kind: ProblemKind::NotInstalled,
                                title: "The container tool isn't installed".into(),
                                detail,
                            }),
                            cx,
                        )
                    })
                    .ok();
                    return;
                }
                // Without a help dump nothing is gated, but everything still works.
                Err(_) => cli,
            };
            this.update(cx, |this, cx| {
                this.cli = cli.clone();
                cx.notify();
            })
            .ok();
            Self::ensure_running(this, cli, false, cx).await;
        })
        .detach();
    }

    /// Stops and starts the services: the fix for a stale or wedged apiserver.
    pub fn restart_services(&mut self, cx: &mut Context<Self>) {
        let cli = self.cli.clone();
        cx.spawn(async move |this, cx| Self::ensure_running(this, cli, true, cx).await)
            .detach();
    }

    /// Skips past a startup problem; lists will show their own errors.
    pub fn continue_anyway(&mut self, cx: &mut Context<Self>) {
        self.set_phase(Phase::Ready, cx);
        self.refresh(&Kind::ALL, cx);
    }

    async fn ensure_running(
        this: gpui::WeakEntity<Self>,
        cli: ContainerCli,
        restart: bool,
        cx: &mut gpui::AsyncApp,
    ) {
        let background = cx.background_executor().clone();
        let check = cli.clone().timeout(Some(LIST_TIMEOUT));
        let status = background.spawn(async move { check.system_status() }).await;
        let running = status.as_ref().is_ok_and(|s| s.is_running());

        if running && !restart {
            this.update(cx, |this, cx| {
                this.status = loaded(status.map(Some).map_err(err));
                this.set_phase(Phase::Ready, cx);
                this.refresh(&Kind::ALL, cx);
            })
            .ok();
            return;
        }

        this.update(cx, |this, cx| this.set_phase(Phase::Starting, cx)).ok();
        let starter = cli.clone().timeout(Some(START_TIMEOUT));
        let result = background
            .spawn(async move {
                if restart {
                    let stop = Command::from(SystemStop::default());
                    let _ = starter.clone().timeout(Some(STOP_TIMEOUT)).output(&stop);
                }
                let start = Command::from(SystemStart {
                    kernel_install: Some(KernelInstall::Enable),
                    ..Default::default()
                });
                let started = starter.output(&start);
                let status = starter.clone().timeout(Some(LIST_TIMEOUT)).system_status();
                (started, status)
            })
            .await;

        this.update(cx, |this, cx| {
            let (started, status) = result;
            let running = status.as_ref().is_ok_and(|s| s.is_running());
            this.status = loaded(status.map(Some).map_err(err));
            if running {
                this.services_stopped = false;
                this.set_phase(Phase::Ready, cx);
                this.refresh(&Kind::ALL, cx);
            } else {
                let detail = match started {
                    Err(e) => e.to_string(),
                    Ok(_) => "The services started but aren't answering. This usually means \
                              an older version is still running after an update. Restarting \
                              them fixes it."
                        .into(),
                };
                this.set_phase(
                    Phase::Problem(Problem {
                        kind: ProblemKind::WontStart,
                        title: "Container services aren't running".into(),
                        detail,
                    }),
                    cx,
                );
            }
        })
        .ok();
    }

    fn set_phase(&mut self, phase: Phase, cx: &mut Context<Self>) {
        if std::mem::discriminant(&self.phase) != std::mem::discriminant(&phase) {
            self.phase_since = Instant::now();
        }
        self.phase = phase;
        cx.notify();
    }

    // -----------------------------------------------------------------
    // Updates

    fn start_update_checker(&mut self, cx: &mut Context<Self>) {
        self._update_checker = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            loop {
                let alive = this.update(cx, |this, cx| {
                    if this.settings.check_for_updates {
                        this.check_for_updates(cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
                cx.background_executor().timer(Duration::from_secs(6 * 60 * 60)).await;
            }
        }));
    }

    /// Asks GitHub for the newest release (no personal data is sent).
    pub fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { fetch_latest_release() }).await;
            this.update(cx, |this, cx| {
                this.release_checked = Some(Instant::now());
                match result {
                    Ok(release) => {
                        this.latest_release = Some(release);
                        this.release_error = None;
                    }
                    Err(e) => this.release_error = Some(e),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The newest release, if it's newer than what's installed.
    pub fn update_available(&self) -> Option<&Release> {
        let installed = self.version()?;
        self.latest_release.as_ref().filter(|r| version_newer(&r.version, installed))
    }

    /// The services still run an older version than the CLI (e.g. right
    /// after an update, before they're restarted).
    pub fn services_outdated(&self) -> Option<(String, String)> {
        let status = self.status.data.as_ref()?;
        let client = status.client.as_ref()?.version.clone();
        let server = status.server.as_ref()?.version.clone();
        (!client.is_empty() && !server.is_empty() && client != server).then_some((client, server))
    }

    /// Updates the container tool with Apple's `update-container.sh`:
    /// stop the services (the script refuses while they run), run the
    /// script as administrator, then detect the new version and start the
    /// services again. Nothing else starts the services meanwhile.
    pub fn start_update(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let binary = self.cli.resolved_program().ok_or("The container tool wasn't found.")?;
        let script = binary.with_file_name("update-container.sh");
        if !script.is_file() {
            return Err(format!("Apple's update script wasn't found at {}.", script.display()));
        }
        let log = std::env::temp_dir().join(format!("containerize-update-{}.log", std::process::id()));
        let _ = std::fs::write(&log, "");
        self.update_log = Some(log.clone());
        self.cancel_all_jobs();
        self.set_phase(Phase::Updating(UpdateStep::StoppingServices), cx);
        let cli = self.cli.clone().timeout(Some(STOP_TIMEOUT));
        cx.spawn(async move |this, cx| {
            let background = cx.background_executor().clone();
            background
                .spawn(async move {
                    let _ = cli.output(&Command::from(SystemStop::default()));
                })
                .await;
            this.update(cx, |this, cx| {
                this.services_stopped = true;
                this.set_phase(Phase::Updating(UpdateStep::Installing), cx);
            })
            .ok();
            let result = background.spawn(async move { run_update_script(&script, &log) }).await;
            this.update(cx, |this, cx| match result {
                // Detect the new version and start the services again.
                Ok(()) => this.boot(cx),
                Err(detail) => this.set_phase(
                    Phase::Problem(Problem {
                        kind: ProblemKind::UpdateFailed,
                        title: "The update didn't finish".into(),
                        detail,
                    }),
                    cx,
                ),
            })
            .ok();
        })
        .detach();
        Ok(())
    }

    /// The last lines the update script printed.
    pub fn update_output(&self) -> Vec<String> {
        let Some(text) = self.update_log.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) else {
            return Vec::new();
        };
        let lines: Vec<String> = text.lines().filter(|l| !l.trim().is_empty()).map(str::to_owned).collect();
        lines[lines.len().saturating_sub(6)..].to_vec()
    }

    fn cancel_all_jobs(&mut self) {
        for job in &mut self.jobs {
            if job.status.is_running() && job.launch == Launch::Direct {
                job.cancel();
            }
        }
    }

    // -----------------------------------------------------------------
    // Quitting

    /// Stops the services (if the setting is on), then quits.
    pub fn quit(&mut self, cx: &mut Context<Self>) {
        if self.phase == Phase::Quitting {
            return;
        }
        // Mid-update the services are already stopped, and the installer
        // carries on by itself.
        if matches!(self.phase, Phase::Updating(_)) {
            cx.quit();
            return;
        }
        let should_stop = self.settings.stop_services_on_quit
            && !self.services_stopped
            && !matches!(self.phase, Phase::Problem(Problem { kind: ProblemKind::NotInstalled, .. }));
        for job in &mut self.jobs {
            if job.status.is_running() && job.launch == Launch::Direct {
                job.cancel();
            }
        }
        if !should_stop {
            cx.quit();
            return;
        }
        self.set_phase(Phase::Quitting, cx);
        let cli = self.cli.clone();
        let cached = self.containers.data.clone();
        let pending = self.unfinished_restarts();
        let remember = self.settings.restart_containers;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .spawn(async move {
                    // The list can be a few seconds old: read it again, so a
                    // container started just before quitting is included.
                    if remember {
                        let list = Command::from(List { all: true, output: json_output(), ..Default::default() });
                        let fresh = cli
                            .clone()
                            .timeout(Some(Duration::from_secs(15)))
                            .json_list::<ContainerInfo>(&list)
                            .unwrap_or(cached);
                        Session { running_at_quit: containers_to_remember(&fresh, &pending) }.save();
                    } else {
                        Session::default().save();
                    }
                    let stop = cli.timeout(Some(STOP_TIMEOUT));
                    let _ = stop.output(&Command::from(SystemStop::default()));
                })
                .await;
            this.update(cx, |this, cx| {
                this.services_stopped = true;
                cx.quit();
            })
            .ok();
        })
        .detach();
    }

    /// Last resort when the app quits without going through [`quit`]
    /// (e.g. logging out): starts `system stop` without waiting for it.
    pub fn stop_services_detached(&mut self) {
        if self.settings.stop_services_on_quit && !self.services_stopped {
            self.remember_running();
            self.services_stopped = true;
            let program = self
                .cli
                .resolved_program()
                .unwrap_or_else(|| self.cli.program_path().to_path_buf());
            crate::jobs::spawn_detached(&program, &["system", "stop"]);
        }
    }

    /// Notes which containers are running, to start them again next launch.
    fn remember_running(&self) {
        let ids = if self.settings.restart_containers {
            containers_to_remember(&self.containers.data, &self.unfinished_restarts())
        } else {
            Vec::new()
        };
        Session { running_at_quit: ids }.save();
    }

    // -----------------------------------------------------------------
    // Loading

    fn start_refresh_timer(&mut self, cx: &mut Context<Self>) {
        let seconds = self.settings.refresh_seconds;
        if seconds == 0 {
            self._refresher = None;
            return;
        }
        self._refresher = Some(cx.spawn(async move |this, cx| {
            let mut tick: u64 = 0;
            loop {
                cx.background_executor().timer(Duration::from_secs(seconds)).await;
                tick += 1;
                let alive = this.update(cx, |this, cx| {
                    if this.phase != Phase::Ready {
                        return;
                    }
                    // Stats are sampled on every tick, whatever page is open,
                    // so usage history is there when someone looks.
                    let kinds = vec![Kind::Status, Kind::Containers, Kind::Stats];
                    let mut kinds = kinds;
                    // Everything else changes rarely: every ~30 seconds.
                    if (tick * seconds).is_multiple_of(30) {
                        kinds.extend([
                            Kind::Images,
                            Kind::Networks,
                            Kind::Volumes,
                            Kind::Builder,
                            Kind::Machines,
                            Kind::Disk,
                        ]);
                    }
                    this.refresh(&kinds, cx);
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    /// Reloads these lists in the background.
    pub fn refresh(&mut self, kinds: &[Kind], cx: &mut Context<Self>) {
        for &kind in kinds {
            if self.loading.contains(&kind) {
                continue;
            }
            if kind == Kind::Stats && !self.containers.data.iter().any(|c| c.is_running()) {
                self.stats.clear();
                continue;
            }
            let Some(fetch) = fetcher(kind) else { continue };
            if !self.supports(fetch.path) {
                self.mark_unsupported(kind, fetch.path);
                continue;
            }
            self.loading.insert(kind);
            let cli = self.cli.clone().timeout(Some(LIST_TIMEOUT));
            cx.spawn(async move |this, cx| {
                let result = cx.background_executor().spawn(async move { (fetch.run)(&cli) }).await;
                this.update(cx, |this, cx| {
                    this.loading.remove(&kind);
                    this.apply(result, cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    fn mark_unsupported(&mut self, kind: Kind, path: &[&str]) {
        let message = format!(
            "`{}` isn't available in container {}",
            path.join(" "),
            self.version().unwrap_or("on this Mac")
        );
        match kind {
            Kind::Machines => self.machines.error = Some(message),
            Kind::Builder => self.builder.error = Some(message),
            Kind::Dns => self.dns.error = Some(message),
            Kind::Registries => self.registries.error = Some(message),
            Kind::Properties => self.properties.error = Some(message),
            Kind::Disk => self.disk.error = Some(message),
            _ => {}
        }
    }

    fn apply(&mut self, payload: Payload, cx: &mut Context<Self>) {
        match payload {
            Payload::Status(r) => self.status = loaded(r.map(Some)),
            Payload::Containers(r) => {
                self.containers = loaded(r);
                let running: HashSet<&str> = self
                    .containers
                    .data
                    .iter()
                    .filter(|c| c.is_running())
                    .map(|c| c.id.as_str())
                    .collect();
                self.stats.retain(|id, _| running.contains(id.as_str()));
                self.restart_pending(cx);
            }
            Payload::Stats(Ok(list)) => {
                let now = Instant::now();
                let new: HashMap<String, ContainerStats> =
                    list.into_iter().map(|s| (s.data.id.clone(), s.data)).collect();
                self.record_usage(now, &new);
                self.stats = new;
                self.last_stats_at = Some(now);
            }
            Payload::Stats(Err(_)) => {}
            Payload::Images(r) => self.images = loaded(r),
            Payload::Networks(r) => self.networks = loaded(r),
            Payload::Volumes(r) => {
                self.volumes = loaded(r);
                self.volume_usage = self
                    .volumes
                    .data
                    .iter()
                    .filter_map(|v| Some((v.id.clone(), disk_usage(&v.configuration.source)?)))
                    .collect();
            }
            Payload::Registries(r) => self.registries = loaded(r),
            Payload::Machines(r) => self.machines = loaded(r),
            Payload::Builder(r) => self.builder = loaded(r),
            Payload::Dns(r) => self.dns = loaded(r),
            Payload::Disk(r) => self.disk = loaded(r.map(Some)),
            Payload::Properties(r) => self.properties = loaded(r.map(Some)),
        }
    }

    /// Adds a sample to each container's history, and to the totals.
    fn record_usage(&mut self, now: Instant, new: &HashMap<String, ContainerStats>) {
        let elapsed = self.last_stats_at.map(|t| (now - t).as_secs_f64()).filter(|s| *s > 0.0);
        let rate = |now: Option<u64>, before: Option<u64>| -> Option<f64> {
            let secs = elapsed?;
            Some(now?.saturating_sub(before?) as f64 / secs)
        };
        let host_cpus = self
            .status
            .data
            .as_ref()
            .and_then(|s| s.host.as_ref())
            .map(|h| h.cpus)
            .filter(|c| *c > 0)
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get() as u32));

        let mut total_cpu = 0.0;
        let mut total_memory = 0;
        for (id, s) in new {
            let before = self.stats.get(id);
            let cpus = self
                .containers
                .data
                .iter()
                .find(|c| &c.id == id)
                .map(|c| c.configuration.resources.cpus)
                .filter(|c| *c > 0)
                .unwrap_or(1);
            total_cpu += s.cpu_utilization.unwrap_or(0.0);
            total_memory += s.memory_usage_bytes.unwrap_or(0);
            let sample = UsageSample {
                at: now,
                cpu: s.cpu_utilization.map(|u| (u / cpus as f64 * 100.0).clamp(0.0, 100.0)),
                memory: s.memory_usage_bytes,
                net_in: rate(s.network_rx_bytes, before.and_then(|b| b.network_rx_bytes)),
                net_out: rate(s.network_tx_bytes, before.and_then(|b| b.network_tx_bytes)),
                disk_read: rate(s.block_read_bytes, before.and_then(|b| b.block_read_bytes)),
                disk_write: rate(s.block_write_bytes, before.and_then(|b| b.block_write_bytes)),
            };
            let history = self.usage.entry(id.clone()).or_default();
            history.push_back(sample);
        }
        self.totals.push_back(TotalSample {
            at: now,
            cpu: (total_cpu / host_cpus as f64 * 100.0).clamp(0.0, 100.0),
            memory: total_memory,
        });
        // Forget what's too old, and containers that are gone.
        let cutoff = now.checked_sub(HISTORY).unwrap_or(now);
        for history in self.usage.values_mut() {
            while history.front().is_some_and(|s| s.at < cutoff) {
                history.pop_front();
            }
        }
        let known: HashSet<String> = self.containers.data.iter().map(|c| c.id.clone()).collect();
        self.usage.retain(|id, h| known.contains(id) && !h.is_empty());
        while self.totals.front().is_some_and(|s| s.at < cutoff) {
            self.totals.pop_front();
        }
    }

    /// Starts the containers that were running when the app last quit,
    /// once the services are up and the list has loaded.
    fn restart_pending(&mut self, cx: &mut Context<Self>) {
        if self.pending_restart.is_empty() || !self.services_running() || self.containers.error.is_some() {
            return;
        }
        let pending = std::mem::take(&mut self.pending_restart);
        for id in containers_to_restart(&pending, &self.containers.data) {
            let cmd = Command::from(Start { id: id.clone().into(), ..Default::default() });
            let job = self.run(format!("Start {id} again"), cmd, Launch::Direct, None, cx);
            self.restarting.insert(job, id);
        }
    }

    /// Restarts not yet done: waiting for the services, or still starting.
    fn unfinished_restarts(&self) -> Vec<String> {
        let mut ids = self.pending_restart.clone();
        ids.extend(self.restarting.values().cloned());
        ids
    }

    // -----------------------------------------------------------------
    // Jobs

    /// Runs a command; returns its job id.
    pub fn run(
        &mut self,
        title: impl Into<String>,
        cmd: Command,
        launch: Launch,
        stdin: Option<String>,
        cx: &mut Context<Self>,
    ) -> usize {
        self.start_job(title.into(), cmd, launch, stdin, false, cx)
    }

    /// Runs steps one after another, stopping at the first failure.
    pub fn run_sequence(&mut self, steps: Vec<Step>, cx: &mut Context<Self>) -> Option<usize> {
        let mut steps = steps.into_iter();
        let first = steps.next()?;
        let id = self.start_step(first, cx);
        let rest: Vec<_> = steps.collect();
        if !rest.is_empty() {
            self.then.insert(id, rest);
        }
        Some(id)
    }

    fn start_step(&mut self, step: Step, cx: &mut Context<Self>) -> usize {
        let id = self.start_job(step.title, step.cmd, Launch::Direct, None, false, cx);
        if let Some(restore) = step.restore {
            self.restore.insert(id, restore);
        }
        id
    }

    /// How to undo what came before a failed step, if there's a way.
    pub fn restore_for(&self, job: usize) -> Option<&(String, Command)> {
        self.restore.get(&job)
    }

    /// A job kept out of the activity list, e.g. a log follower.
    pub fn run_quiet(&mut self, cmd: Command, cx: &mut Context<Self>) -> usize {
        self.start_job(String::new(), cmd, Launch::Direct, None, true, cx)
    }

    pub fn job(&self, id: usize) -> Option<&Job> {
        self.jobs.iter().find(|j| j.id == id)
    }

    pub fn cancel_job(&mut self, id: usize) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
            job.cancel();
        }
    }

    /// The visible jobs still running, oldest first.
    pub fn active_jobs(&self) -> impl Iterator<Item = &Job> {
        self.jobs.iter().filter(|j| !j.quiet && j.status.is_running())
    }

    /// A running job acting on this item (container, image, network…).
    pub fn busy_with(&self, subject: &str) -> Option<&Job> {
        self.active_jobs().find(|j| catalog::job_subjects(&j.command).iter().any(|s| s == subject))
    }

    pub fn running_jobs(&self) -> usize {
        self.jobs.iter().filter(|j| !j.quiet && j.status.is_running()).count()
    }

    pub fn clear_finished_jobs(&mut self, cx: &mut Context<Self>) {
        self.jobs.retain(|j| j.status.is_running());
        cx.notify();
    }

    fn start_job(
        &mut self,
        title: String,
        cmd: Command,
        launch: Launch,
        stdin: Option<String>,
        quiet: bool,
        cx: &mut Context<Self>,
    ) -> usize {
        let id = self.next_job;
        self.next_job += 1;
        let job = Job::start(id, title, &self.cli, cmd, launch, stdin, quiet);
        self.jobs.push(job);
        // Drop the oldest finished jobs beyond a reasonable history.
        while self.jobs.len() > 200 {
            match self.jobs.iter().position(|j| !j.status.is_running()) {
                Some(i) => {
                    self.jobs.remove(i);
                }
                None => break,
            }
        }
        self.ensure_poller(cx);
        cx.notify();
        id
    }

    fn ensure_poller(&mut self, cx: &mut Context<Self>) {
        if self.poller.is_some() {
            return;
        }
        self.poller = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(120)).await;
                let keep_going = this
                    .update(cx, |this, cx| this.poll_jobs(cx))
                    .unwrap_or(false);
                if !keep_going {
                    this.update(cx, |this, _| this.poller = None).ok();
                    break;
                }
            }
        }));
    }

    /// Collects output and handles finished jobs. Returns whether any are still running.
    fn poll_jobs(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        let mut finished = Vec::new();
        for job in &mut self.jobs {
            let was_running = job.status.is_running();
            changed |= job.poll();
            if was_running && !job.status.is_running() {
                finished.push((job.id, job.command.path(), job.status.clone(), job.quiet));
            }
        }
        for (id, path, status, quiet) in finished {
            if status == JobStatus::Succeeded
                && let Some(mut rest) = self.then.remove(&id)
                && !rest.is_empty()
            {
                let next = rest.remove(0);
                let next_id = self.start_step(next, cx);
                if !rest.is_empty() {
                    self.then.insert(next_id, rest);
                }
            } else {
                self.then.remove(&id);
            }
            // A restore is only offered for a failure.
            if status == JobStatus::Succeeded {
                self.restore.remove(&id);
            }
            // A restart that didn't succeed isn't retried; it's done either way.
            self.restarting.remove(&id);
            if path.as_slice() == ["system", "stop"] && status == JobStatus::Succeeded {
                self.services_stopped = true;
            }
            if path.as_slice() == ["system", "start"] && status == JobStatus::Succeeded {
                self.services_stopped = false;
            }
            self.refresh(catalog::refresh_after(&path), cx);
            if !quiet {
                cx.emit(StoreEvent::JobFinished { id });
            }
        }
        if changed {
            cx.notify();
        }
        self.jobs.iter().any(|j| j.status.is_running())
    }
}

/// Space a (possibly sparse) file really occupies.
fn disk_usage(path: &str) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|m| m.blocks() * 512)
}

/// The container `build` runs in. It starts on demand, so it's never
/// restarted along with the user's containers.
pub fn is_builder(c: &ContainerInfo) -> bool {
    c.id == "buildkit" || c.configuration.image.reference.contains("container-builder-shim")
}

/// What to remember when quitting stops the services: the containers
/// running now, plus any from last time still waiting to restart (the app
/// may be quit before it got to them). Never the image builder.
pub fn containers_to_remember(containers: &[WithRaw<ContainerInfo>], pending: &[String]) -> Vec<String> {
    let mut ids: Vec<String> = containers
        .iter()
        .filter(|c| c.is_running() && !is_builder(c))
        .map(|c| c.id.clone())
        .collect();
    for id in pending {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    ids
}

/// Which remembered containers to start: those that still exist and are
/// stopped. Deleted ones (including `--rm` containers removed when the
/// services stopped) and ones already running are skipped.
pub fn containers_to_restart(remembered: &[String], containers: &[WithRaw<ContainerInfo>]) -> Vec<String> {
    let mut ids = Vec::new();
    for id in remembered {
        let stopped = containers.iter().any(|c| &c.id == id && !c.is_running() && !is_builder(c));
        if stopped && !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    ids
}

/// One command in a [`Store::run_sequence`].
pub struct Step {
    pub title: String,
    pub cmd: Command,
    /// Offered if this step fails: a title and the command that undoes the
    /// earlier steps.
    pub restore: Option<(String, Command)>,
}

impl Step {
    pub fn new(title: impl Into<String>, cmd: impl Into<Command>) -> Self {
        Self { title: title.into(), cmd: cmd.into(), restore: None }
    }

    pub fn restore_with(mut self, title: impl Into<String>, cmd: Command) -> Self {
        self.restore = Some((title.into(), cmd));
        self
    }
}

/// Fetches the newest release from GitHub with macOS's own `curl`.
fn fetch_latest_release() -> Result<Release, String> {
    let out = std::process::Command::new("/usr/bin/curl")
        .args([
            "-fsSL",
            "--max-time",
            "15",
            "-H",
            "Accept: application/vnd.github+json",
            "https://api.github.com/repos/apple/container/releases/latest",
        ])
        .output()
        .map_err(|e| format!("couldn't check for updates: {e}"))?;
    if !out.status.success() {
        return Err("couldn't reach GitHub to check for updates".into());
    }
    let json: Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let version = json["tag_name"].as_str().ok_or("no version in the release")?.trim_start_matches('v').to_owned();
    Ok(Release {
        version,
        url: json["html_url"].as_str().unwrap_or("https://github.com/apple/container/releases").to_owned(),
        published: json["published_at"].as_str().map(str::to_owned),
    })
}

/// Runs Apple's update script as administrator (the macOS password prompt),
/// writing its output to `log`.
fn run_update_script(script: &std::path::Path, log: &std::path::Path) -> Result<(), String> {
    // Against the mock CLI, rehearse without the password prompt.
    if std::env::var_os("CONTAINERIZE_CLI").is_some() {
        let file = std::fs::File::create(log).map_err(|e| e.to_string())?;
        let status = std::process::Command::new(script)
            .stdout(file.try_clone().map_err(|e| e.to_string())?)
            .stderr(file)
            .status()
            .map_err(|e| e.to_string())?;
        return if status.success() { Ok(()) } else { Err("The mock update failed.".into()) };
    }
    let quote = |p: &std::path::Path| format!("'{}'", p.display().to_string().replace('\'', r"'\''"));
    // The script calls `container` and `jq` by name; an admin shell's PATH is minimal.
    let shell = format!(
        "export PATH=/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin; {} > {} 2>&1",
        quote(script),
        quote(log)
    );
    let applescript = format!(
        "do shell script \"{}\" with administrator privileges",
        shell.replace('\\', "\\\\").replace('"', "\\\"")
    );
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &applescript])
        .output()
        .map_err(|e| format!("couldn't run the update: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    if stderr.contains("-128") || stderr.contains("User canceled") {
        return Err("The administrator password wasn't entered, so nothing was changed. \
                    Your services are stopped; start them again from here."
            .into());
    }
    let tail = std::fs::read_to_string(log).unwrap_or_default();
    let last: Vec<&str> = tail.lines().filter(|l| !l.trim().is_empty()).collect();
    Err(last[last.len().saturating_sub(3)..].join("\n"))
}

/// Whether version `a` is newer than `b` (`1.10.0` > `1.9.2`).
pub fn version_newer(a: &str, b: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> {
        v.trim_start_matches('v').split(['.', '-']).map_while(|p| p.parse().ok()).collect()
    };
    parse(a) > parse(b)
}

fn make_cli(settings: &Settings) -> ContainerCli {
    ContainerCli::new().program(settings.program()).debug(settings.debug)
}

fn loaded<T: Default>(result: Result<T, String>) -> Res<T> {
    match result {
        Ok(data) => Res { data, error: None, loaded: true },
        Err(error) => Res { data: T::default(), error: Some(error), loaded: true },
    }
}

enum Payload {
    Status(Result<SystemStatusInfo, String>),
    Containers(Result<Vec<WithRaw<ContainerInfo>>, String>),
    Stats(Result<Vec<WithRaw<ContainerStats>>, String>),
    Images(Result<Vec<WithRaw<ImageInfo>>, String>),
    Networks(Result<Vec<WithRaw<NetworkInfo>>, String>),
    Volumes(Result<Vec<WithRaw<VolumeInfo>>, String>),
    Registries(Result<Vec<WithRaw<RegistryInfo>>, String>),
    Machines(Result<Vec<WithRaw<MachineInfo>>, String>),
    Builder(Result<Vec<WithRaw<ContainerInfo>>, String>),
    Dns(Result<Vec<String>, String>),
    Disk(Result<DiskUsage, String>),
    Properties(Result<Value, String>),
}

struct Fetch {
    path: &'static [&'static str],
    run: fn(&ContainerCli) -> Payload,
}

fn json_output() -> ListOutput {
    ListOutput {
        format: Some(Format::Json),
        quiet: false,
    }
}

fn err(e: CliError) -> String {
    e.to_string()
}

/// How each kind of data is loaded.
fn fetcher(kind: Kind) -> Option<Fetch> {
    Some(match kind {
        Kind::Status => Fetch {
            path: &["system", "status"],
            run: |cli| Payload::Status(cli.system_status().map_err(err)),
        },
        Kind::Containers => Fetch {
            path: &["list"],
            run: |cli| {
                let cmd = Command::from(List { all: true, output: json_output(), ..Default::default() });
                Payload::Containers(cli.json_list(&cmd).map_err(err))
            },
        },
        Kind::Stats => Fetch {
            path: &["stats"],
            run: |cli| {
                let cmd = Command::from(Stats { format: Some(Format::Json), no_stream: true, ..Default::default() });
                Payload::Stats(cli.json_list(&cmd).map_err(err))
            },
        },
        Kind::Images => Fetch {
            path: &["image", "list"],
            run: |cli| {
                let cmd = Command::from(ImageList { output: json_output(), ..Default::default() });
                Payload::Images(cli.json_list(&cmd).map_err(err))
            },
        },
        Kind::Networks => Fetch {
            path: &["network", "list"],
            run: |cli| {
                let cmd = Command::from(NetworkList { output: json_output() });
                Payload::Networks(cli.json_list(&cmd).map_err(err))
            },
        },
        Kind::Volumes => Fetch {
            path: &["volume", "list"],
            run: |cli| {
                let cmd = Command::from(VolumeList { output: json_output() });
                Payload::Volumes(cli.json_list(&cmd).map_err(err))
            },
        },
        Kind::Registries => Fetch {
            path: &["registry", "list"],
            run: |cli| {
                let cmd = Command::from(RegistryList { output: json_output() });
                Payload::Registries(cli.json_list(&cmd).map_err(err))
            },
        },
        Kind::Machines => Fetch {
            path: &["machine", "list"],
            run: |cli| {
                let cmd = Command::from(MachineList { format: Some(MachineListFormat::Json), quiet: false });
                Payload::Machines(cli.json_list(&cmd).map_err(err))
            },
        },
        Kind::Builder => Fetch {
            path: &["builder", "status"],
            run: |cli| {
                let cmd = Command::from(BuilderStatus { output: json_output() });
                Payload::Builder(cli.json_list(&cmd).map_err(err))
            },
        },
        Kind::Dns => Fetch {
            path: &["system", "dns", "list"],
            run: |cli| {
                let cmd = Command::from(DnsList { output: json_output() });
                Payload::Dns(cli.json(&cmd).map_err(err))
            },
        },
        Kind::Disk => Fetch {
            path: &["system", "df"],
            run: |cli| {
                let cmd = Command::from(SystemDf { format: Some(Format::Json) });
                Payload::Disk(cli.json(&cmd).map_err(err))
            },
        },
        Kind::Properties => Fetch {
            path: &["system", "property", "list"],
            run: |cli| {
                let cmd = Command::from(PropertyList { format: Some(PropertyFormat::Json) });
                Payload::Properties(cli.json(&cmd).map_err(err))
            },
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn container(id: &str, state: &str) -> WithRaw<ContainerInfo> {
        let mut c = ContainerInfo { id: id.into(), ..Default::default() };
        c.status.state = state.into();
        c.configuration.image.reference = "nginx:latest".into();
        WithRaw { data: c, raw: Value::Null }
    }

    #[test]
    fn remembers_running_containers_and_unfinished_restarts() {
        let list = [
            container("web", "running"),
            container("db", "running"),
            container("old", "stopped"),
            container("buildkit", "running"),
        ];
        // `api` was waiting to restart when the app quit again.
        let ids = containers_to_remember(&list, &["api".into(), "web".into()]);
        assert_eq!(ids, ["web", "db", "api"]);
    }

    #[test]
    fn restarts_only_what_still_exists_and_is_stopped() {
        let list = [
            container("web", "stopped"),
            container("db", "running"),     // already started some other way
            container("buildkit", "stopped"),
        ];
        // `gone` was deleted (or was a --rm container) since.
        let remembered = ["web".into(), "db".into(), "gone".into(), "buildkit".into(), "web".into()];
        assert_eq!(containers_to_restart(&remembered, &list), ["web"]);
    }

    #[test]
    fn compares_versions_numerically() {
        assert!(version_newer("1.10.0", "1.9.2"));
        assert!(version_newer("1.7.2", "1.7.1"));
        assert!(version_newer("v2.0", "1.99.99"));
        assert!(!version_newer("1.7.1", "1.7.1"));
        assert!(!version_newer("1.7.0", "1.7.1"));
    }

    #[test]
    fn nothing_to_do_when_nothing_was_running() {
        let list = [container("web", "stopped")];
        assert!(containers_to_remember(&list, &[]).is_empty());
        assert!(containers_to_restart(&[], &list).is_empty());
    }
}
