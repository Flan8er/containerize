//! The main window: sidebar, pages, the command sheet, and notifications.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use container_cli::form::{Editable, FieldValue, FromPath};
use container_cli::Command;
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight, KeyBinding, PromptLevel,
    ScrollHandle, SharedString, Subscription, Window, actions, div, prelude::*, px,
};

use crate::catalog::{self, Kind};
use crate::jobs::{JobStatus, Launch};
use crate::store::{Phase, ProblemKind, Store, StoreEvent, UpdateStep};
use crate::theme::{Theme, theme};
use crate::ui::progress::{ProgressCard, progress_card};
use crate::ui::{InputEvent, TextInput, Tone, button, dot, icon_button};
use crate::recreate::{ImageDefaults, run_from_container};
use crate::store::Step;
use crate::views::sheet::{CommandSheet, SheetEvent, SheetIntent};
use crate::views::util::normalize_ref;

actions!(
    containerize,
    [
        Quit,
        NewContainer,
        PullImage,
        BuildImage,
        Refresh,
        ShowContainers,
        ShowImages,
        ShowNetworks,
        ShowVolumes,
        ShowBuilder,
        ShowRegistries,
        ShowMachines,
        ShowSystem,
        ShowActivity,
        ShowCommands,
        ShowSettings,
        StartServices,
        StopServices,
        RestartServices,
        OpenDocs,
        Dismiss,
        FocusNext,
        FocusPrev,
    ]
);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-n", NewContainer, None),
        KeyBinding::new("cmd-shift-p", PullImage, None),
        KeyBinding::new("cmd-shift-b", BuildImage, None),
        KeyBinding::new("cmd-r", Refresh, None),
        KeyBinding::new("cmd-1", ShowContainers, None),
        KeyBinding::new("cmd-2", ShowImages, None),
        KeyBinding::new("cmd-3", ShowNetworks, None),
        KeyBinding::new("cmd-4", ShowVolumes, None),
        KeyBinding::new("cmd-5", ShowBuilder, None),
        KeyBinding::new("cmd-6", ShowRegistries, None),
        KeyBinding::new("cmd-7", ShowMachines, None),
        KeyBinding::new("cmd-8", ShowSystem, None),
        KeyBinding::new("cmd-9", ShowActivity, None),
        KeyBinding::new("cmd-k", ShowCommands, None),
        KeyBinding::new("cmd-,", ShowSettings, None),
        KeyBinding::new("escape", Dismiss, None),
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrev, None),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Containers,
    Images,
    Networks,
    Volumes,
    Builder,
    Registries,
    Machines,
    System,
    Activity,
    Commands,
    Settings,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Containers => "Containers",
            Page::Images => "Images",
            Page::Networks => "Networks",
            Page::Volumes => "Volumes",
            Page::Builder => "Image builder",
            Page::Registries => "Registries",
            Page::Machines => "Machines",
            Page::System => "System",
            Page::Activity => "Activity",
            Page::Commands => "All commands",
            Page::Settings => "Settings",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Page::Containers => "▣",
            Page::Images => "◈",
            Page::Networks => "⇄",
            Page::Volumes => "▤",
            Page::Builder => "⚒",
            Page::Registries => "☁",
            Page::Machines => "▭",
            Page::System => "◎",
            Page::Activity => "≡",
            Page::Commands => "⌘",
            Page::Settings => "⚙",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailTab {
    Overview,
    Logs,
    Inspect,
}

/// Sizes that depend on the window, recomputed every frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    /// The sidebar shows icons only.
    pub compact_sidebar: bool,
    /// Width right of the sidebar.
    pub content_width: f32,
    pub detail_width: f32,
    /// The detail panel slides over the list instead of sitting beside it,
    /// when beside it would leave the list too narrow.
    pub detail_overlay: bool,
    /// Page headers put their buttons on a row under the title.
    pub stack_headers: bool,
}

impl Layout {
    pub const SIDEBAR: f32 = 228.0;
    pub const RAIL: f32 = 60.0;
    /// The narrowest a list may get with a detail panel beside it.
    const MIN_LIST: f32 = 460.0;
    /// Each breakpoint switches this far apart going up and coming down, so
    /// dragging the window edge across one can't make the layout flicker.
    const BAND: f32 = 24.0;

    pub fn new(width: f32, height: f32) -> Self {
        Self::compute(width, height, width < 1000.0, None, None)
    }

    /// The layout for a new window size, keeping the current arrangement
    /// until a breakpoint is clearly crossed.
    pub fn resized(self, width: f32, height: f32) -> Self {
        if (width - self.width).abs() < 0.5 && (height - self.height).abs() < 0.5 {
            return self;
        }
        let compact = if self.compact_sidebar {
            width < 1000.0 + Self::BAND
        } else {
            width < 1000.0 - Self::BAND
        };
        Self::compute(width, height, compact, Some(self.detail_overlay), Some(self.stack_headers))
    }

    fn compute(width: f32, height: f32, compact: bool, overlay: Option<bool>, stacked: Option<bool>) -> Self {
        let content_width = width - if compact { Self::RAIL } else { Self::SIDEBAR };
        // Grows smoothly with the window instead of jumping between fixed sizes.
        let detail_width = (content_width * 0.36).clamp(340.0, 600.0).min(content_width - 24.0);
        let room = content_width - detail_width;
        let detail_overlay = match overlay {
            Some(true) => room < Self::MIN_LIST + Self::BAND,
            _ => room < Self::MIN_LIST - if overlay.is_some() { Self::BAND } else { 0.0 },
        };
        let stack_headers = match stacked {
            Some(true) => content_width < 900.0 + Self::BAND,
            Some(false) => content_width < 900.0 - Self::BAND,
            None => content_width < 900.0,
        };
        Self { width, height, compact_sidebar: compact, content_width, detail_width, detail_overlay, stack_headers }
    }

    /// How wide a page's list is, given whether a detail panel is open.
    pub fn list_width(&self, detail_open: bool) -> f32 {
        if detail_open && !self.detail_overlay {
            self.content_width - self.detail_width
        } else {
            self.content_width
        }
    }
}

impl Default for Layout {
    fn default() -> Self {
        Self::new(1240.0, 800.0)
    }
}

pub struct Toast {
    pub id: usize,
    pub title: String,
    pub detail: Option<String>,
    pub tone: Tone,
    pub job: Option<usize>,
    pub action: Option<ToastAction>,
}

/// A one-click fix offered with a failure.
#[derive(Clone)]
pub enum ToastAction {
    /// Run this command, e.g. recreate a container as it was.
    Restore { label: String, title: String, cmd: Command },
    /// Open the edit form for a container.
    Recreate { container: String },
}

pub struct LogFollow {
    pub container: String,
    pub job: usize,
    pub scroll: ScrollHandle,
    pub seen_lines: usize,
}

pub struct Workspace {
    pub store: Entity<Store>,
    pub page: Page,
    pub focus: FocusHandle,
    pub search: Entity<TextInput>,
    pub selected: HashMap<Page, String>,
    pub detail_tab: DetailTab,
    pub sheet: Option<Entity<CommandSheet>>,
    pub toasts: Vec<Toast>,
    pub expanded_jobs: HashSet<usize>,
    pub logs: Option<LogFollow>,
    pub show_stopped: bool,
    /// The chart under the pointer, and how far across it (0–1).
    pub chart_hover: Option<(SharedString, f32)>,
    /// How much history charts show.
    pub chart_window: Duration,
    pub layout: Layout,
    /// Re-renders once a second while anything is in progress, so elapsed
    /// times and quiet warnings stay current.
    _ticker: Option<gpui::Task<()>>,
    next_toast: usize,
    _subs: Vec<Subscription>,
}

impl Workspace {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextInput::new(cx).placeholder("Search"));
        let subs = vec![
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.subscribe_in(&store, window, Self::on_store_event),
            cx.subscribe_in(&search, window, |_, _, _: &InputEvent, _, cx| cx.notify()),
            // The theme follows the Appearance setting; render applies it.
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
        ];

        // The close button stops the services first, like Quit.
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |this, cx| this.request_quit(window, cx)).ok();
            false
        });

        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            store,
            page: Page::Containers,
            focus,
            search,
            selected: HashMap::new(),
            detail_tab: DetailTab::Overview,
            sheet: None,
            toasts: Vec::new(),
            expanded_jobs: HashSet::new(),
            logs: None,
            show_stopped: true,
            chart_hover: None,
            chart_window: Duration::from_secs(5 * 60),
            layout: Layout::default(),
            _ticker: None,
            next_toast: 0,
            _subs: subs,
        }
    }

    fn is_busy(&self, cx: &App) -> bool {
        let store = self.store.read(cx);
        store.phase != Phase::Ready || store.running_jobs() > 0 || self.logs.is_some()
    }

    fn ensure_ticker(&mut self, cx: &mut Context<Self>) {
        if self._ticker.is_some() {
            return;
        }
        self._ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let keep = this
                    .update(cx, |this, cx| {
                        let busy = this.is_busy(cx);
                        if busy {
                            cx.notify();
                        } else {
                            this._ticker = None;
                        }
                        busy
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        }));
    }

    pub fn request_quit(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.sheet = None;
        self.store.update(cx, |store, cx| store.quit(cx));
    }

    // -----------------------------------------------------------------
    // Navigation

    pub fn set_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            self.search.update(cx, |s, cx| s.set_text("", cx));
            self.detail_tab = DetailTab::Overview;
            self.stop_logs(cx);
        }
        self.store.update(cx, |store, cx| {
            store.stats_wanted = page == Page::Containers;
            let kinds: &[Kind] = match page {
                Page::Containers => &[Kind::Containers, Kind::Stats],
                Page::Images => &[Kind::Images],
                Page::Networks => &[Kind::Networks, Kind::Containers],
                Page::Volumes => &[Kind::Volumes, Kind::Containers],
                Page::Builder => &[Kind::Builder],
                Page::Registries => &[Kind::Registries],
                Page::Machines => &[Kind::Machines],
                Page::System => &[Kind::Status, Kind::Disk, Kind::Dns, Kind::Properties],
                _ => &[],
            };
            if store.phase == Phase::Ready {
                store.refresh(kinds, cx);
            }
        });
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub fn select(&mut self, id: String, cx: &mut Context<Self>) {
        if self.selected.get(&self.page) != Some(&id) {
            self.stop_logs(cx);
            if self.detail_tab == DetailTab::Logs && self.page != Page::Containers {
                self.detail_tab = DetailTab::Overview;
            }
        }
        self.selected.insert(self.page, id);
        cx.notify();
    }

    pub fn search_text(&self, cx: &App) -> String {
        self.search.read(cx).text().trim().to_lowercase()
    }

    // -----------------------------------------------------------------
    // Commands

    /// Opens the form for a command.
    pub fn open_command(&mut self, cmd: Command, window: &mut Window, cx: &mut Context<Self>) {
        self.open_sheet(cmd, SheetIntent::Run, window, cx);
    }

    fn open_sheet(&mut self, cmd: Command, intent: SheetIntent, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let sheet = cx.new(|cx| CommandSheet::new(cmd, intent, store, window, cx));
        self._subs.push(cx.subscribe_in(&sheet, window, |this, _, event: &SheetEvent, window, cx| {
            match event {
                SheetEvent::Cancel => this.close_sheet(window, cx),
                SheetEvent::Submit { cmd, stdin, intent } => {
                    let (cmd, stdin, intent) = (cmd.clone(), stdin.clone(), intent.clone());
                    this.close_sheet(window, cx);
                    match intent {
                        SheetIntent::Edit { container, original, .. } => {
                            this.recreate(container, original, cmd, window, cx)
                        }
                        SheetIntent::Run | SheetIntent::Duplicate { .. } => {
                            this.submit(cmd, stdin, true, window, cx)
                        }
                    }
                }
            }
        }));
        sheet.update(cx, |sheet, cx| sheet.focus_first(window, cx));
        self.sheet = Some(sheet);
        cx.notify();
    }

    /// Opens the form for the command at `path`, with some fields filled in.
    pub fn open_path(
        &mut self,
        path: &[&str],
        values: &[(&str, FieldValue)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut cmd) = Command::from_path(path) else { return };
        catalog::apply_defaults(&mut cmd);
        for (id, value) in values {
            let _ = cmd.set(id, value.clone());
        }
        self.open_command(cmd, window, cx);
    }

    /// Opens the `run` form filled in from an existing container, to edit
    /// (recreate) it or to make a copy.
    pub fn open_edit(&mut self, container: &str, duplicate: bool, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.read(cx);
        let Some(c) = store.containers.data.iter().find(|c| c.id == container) else { return };
        let image_key = normalize_ref(&c.configuration.image.reference);
        let defaults = store
            .images
            .data
            .iter()
            .find(|i| normalize_ref(i.reference()) == image_key)
            .and_then(|i| ImageDefaults::from_image(&i.raw, &c.configuration.platform.architecture));
        let mut notes = Vec::new();
        if defaults.is_none() {
            notes.push(
                "the image isn't on this Mac, so its environment, user and command are copied exactly".to_owned(),
            );
        }
        let recreated = run_from_container(&c.raw, defaults.as_ref());
        notes.extend(recreated.skipped);
        let mut cmd = recreated.cmd;
        catalog::apply_defaults(&mut cmd);

        if duplicate {
            let taken: HashSet<&str> = store.containers.data.iter().map(|c| c.id.as_str()).collect();
            let name = (1..)
                .map(|n| if n == 1 { format!("{container}-copy") } else { format!("{container}-copy-{n}") })
                .find(|n| !taken.contains(n.as_str()))
                .unwrap_or_default();
            let _ = cmd.set("config.management.name", FieldValue::Text(name));
            let intent = SheetIntent::Duplicate { source: container.to_owned(), notes };
            self.open_sheet(cmd, intent, window, cx);
        } else {
            let intent = SheetIntent::Edit { container: container.to_owned(), original: cmd.clone(), notes };
            self.open_sheet(cmd, intent, window, cx);
        }
    }

    /// Replaces a container: removes it, then runs the new settings. If that
    /// fails, the failure offers to recreate the original.
    fn recreate(&mut self, container: String, original: Command, new: Command, window: &mut Window, cx: &mut Context<Self>) {
        let new_name = new
            .get("config.management.name")
            .map(|v| v.as_text().to_owned())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| container.clone());
        let message = format!("Replace “{container}” with the new settings?");
        let detail = "It's removed and created again, then started. Volumes are kept; anything \
                      saved inside the container outside a volume is lost."
            .to_owned();
        self.confirm(&message, &detail, "Replace", window, cx, move |this, _, cx| {
            let delete = container_cli::container::Delete {
                ids: vec![container.clone().into()],
                force: true,
                ..Default::default()
            };
            let steps = vec![
                Step::new(format!("Remove the old {container}"), delete),
                Step::new(format!("Recreate {new_name}"), new)
                    .restore_with(format!("Restore the previous {container}"), original),
            ];
            this.store.update(cx, |s, cx| s.run_sequence(steps, cx));
            this.selected.insert(Page::Containers, new_name.clone());
            cx.notify();
        });
    }

    pub fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sheet = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Runs a command, asking first when it's destructive.
    pub fn submit(
        &mut self,
        cmd: Command,
        stdin: Option<String>,
        from_form: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = cmd.path();
        let info = catalog::command_info(&path);
        let confirm = info.destructive && self.store.read(cx).settings.confirm_destructive;
        if confirm {
            let line = self.store.read(cx).cli.display(&cmd);
            let message = format!("{}?", catalog::command_title(&path));
            let detail = format!("This will run:\n{line}");
            self.confirm(&message, &detail, info.verb, window, cx, move |this, window, cx| {
                this.execute(cmd, stdin, from_form, window, cx)
            });
        } else {
            self.execute(cmd, stdin, from_form, window, cx);
        }
    }

    fn execute(
        &mut self,
        cmd: Command,
        stdin: Option<String>,
        from_form: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = cmd.path();
        let info = catalog::command_info(&path);
        let launch = if catalog::needs_terminal(&cmd) {
            Launch::Terminal
        } else if info.admin {
            Launch::Admin
        } else {
            Launch::Direct
        };
        let title = catalog::command_title(&path);
        let shows_output = catalog::refresh_after(&path).is_empty() && launch == Launch::Direct;
        let id = self.store.update(cx, |store, cx| store.run(title, cmd, launch, stdin, cx));
        // Commands that only print something: show what they printed.
        if shows_output && from_form {
            self.expanded_jobs.insert(id);
            self.set_page(Page::Activity, window, cx);
        }
    }

    /// Runs a command right away (with a confirmation if `confirm` is set).
    pub fn run_now(
        &mut self,
        title: impl Into<String>,
        cmd: impl Into<Command>,
        confirm: Option<(String, String, &'static str)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = title.into();
        let cmd = cmd.into();
        let go = move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
            this.store.update(cx, |store, cx| store.run(title, cmd, Launch::Direct, None, cx));
        };
        match confirm {
            Some((message, detail, verb)) if self.store.read(cx).settings.confirm_destructive => {
                self.confirm(&message, &detail, verb, window, cx, go)
            }
            _ => go(self, window, cx),
        }
    }

    pub fn run_in_terminal(&mut self, title: &str, cmd: impl Into<Command>, cx: &mut Context<Self>) {
        let cmd = cmd.into();
        let title = title.to_owned();
        self.store.update(cx, |store, cx| store.run(title, cmd, Launch::Terminal, None, cx));
    }

    /// A native confirmation dialog.
    pub fn confirm(
        &mut self,
        message: &str,
        detail: &str,
        verb: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let rx = window.prompt(PromptLevel::Warning, message, Some(detail), &[verb, "Cancel"], cx);
        cx.spawn_in(window, async move |this, cx| {
            if rx.await == Ok(0) {
                this.update_in(cx, |this, window, cx| then(this, window, cx)).ok();
            }
        })
        .detach();
    }

    // -----------------------------------------------------------------
    // Logs

    /// Follows a container's logs while its Logs tab is open.
    pub fn ensure_logs(&mut self, container: &str, cx: &mut Context<Self>) {
        if self.logs.as_ref().is_some_and(|l| l.container == container) {
            return;
        }
        self.stop_logs(cx);
        let cmd = Command::from(container_cli::container::Logs {
            follow: true,
            lines: Some(500),
            id: container.into(),
            ..Default::default()
        });
        let job = self.store.update(cx, |store, cx| store.run_quiet(cmd, cx));
        self.logs = Some(LogFollow {
            container: container.to_owned(),
            job,
            scroll: ScrollHandle::new(),
            seen_lines: 0,
        });
    }

    pub fn stop_logs(&mut self, cx: &mut Context<Self>) {
        if let Some(logs) = self.logs.take() {
            self.store.update(cx, |store, _| store.cancel_job(logs.job));
        }
    }

    // -----------------------------------------------------------------
    // Notifications

    fn on_store_event(&mut self, _: &Entity<Store>, event: &StoreEvent, _: &mut Window, cx: &mut Context<Self>) {
        let StoreEvent::JobFinished { id } = event;
        let store = self.store.read(cx);
        let Some(job) = store.job(*id) else { return };
        let action = match &job.status {
            JobStatus::Failed(reason) => match store.restore_for(*id) {
                Some((title, cmd)) => Some(ToastAction::Restore {
                    label: "Restore previous version".into(),
                    title: title.clone(),
                    cmd: cmd.clone(),
                }),
                // A container made by an older version of the container tool
                // can't start under a newer one: recreating it fixes that.
                None if job.command.path() == ["start"]
                    && (reason.contains("keyNotFound") || reason.contains("expected to be in booted state")) =>
                {
                    job.command.get("id").map(|id| ToastAction::Recreate { container: id.as_text().to_owned() })
                }
                None => None,
            },
            _ => None,
        };
        let (title, detail, tone) = match &job.status {
            JobStatus::Succeeded if job.launch == Launch::Terminal => {
                (format!("Opened in Terminal: {}", job.title), None, Tone::Success)
            }
            JobStatus::Succeeded => (format!("Done: {}", job.title), None, Tone::Success),
            JobStatus::Failed(reason) => (format!("Couldn't finish: {}", job.title), Some(reason.clone()), Tone::Danger),
            JobStatus::Cancelled => (format!("Cancelled: {}", job.title), None, Tone::Neutral),
            JobStatus::Running => return,
        };
        let toast = self.toast(title, detail, tone, Some(*id), cx);
        if let Some(t) = self.toasts.iter_mut().find(|t| t.id == toast) {
            t.action = action;
        }
    }

    pub fn toast(
        &mut self,
        title: String,
        detail: Option<String>,
        tone: Tone,
        job: Option<usize>,
        cx: &mut Context<Self>,
    ) -> usize {
        let id = self.next_toast;
        self.next_toast += 1;
        self.toasts.push(Toast { id, title, detail, tone, job, action: None });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        // Errors stay until dismissed; everything else fades after a moment.
        if tone != Tone::Danger {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(4)).await;
                this.update(cx, |this, cx| {
                    this.toasts.retain(|t| t.id != id);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
        id
    }

    // -----------------------------------------------------------------
    // Shared pieces for pages

    pub fn page_header(
        &self,
        title: impl Into<SharedString>,
        subtitle: Option<String>,
        actions: Vec<AnyElement>,
        cx: &App,
    ) -> AnyElement {
        let t = theme(cx);
        // Narrow windows put the buttons on their own row under the title
        // (at a fixed breakpoint, so they don't hop around while resizing).
        let stacked = self.layout.stack_headers;
        div()
            .flex()
            .when(stacked, |d| d.flex_col().items_start())
            .when(!stacked, |d| d.items_center().justify_between())
            .flex_shrink_0()
            .gap_x_4()
            .gap_y_2()
            .px_6()
            .py_3()
            .min_h(px(64.))
            .border_b_1()
            .border_color(t.border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .when(!stacked, |d| d.flex_1())
                    .min_w(px(200.))
                    .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).text_color(t.text).child(title.into()))
                    .when_some(subtitle, |d, s| d.child(div().text_xs().text_color(t.text_muted).child(s))),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .when(!stacked, |d| d.justify_end())
                    .gap_2()
                    .children(actions),
            )
            .into_any_element()
    }

    pub fn search_box(&self, _cx: &App) -> AnyElement {
        let width = if self.layout.content_width < 900.0 { 160. } else { 220. };
        div().w(px(width)).child(self.search.clone()).into_any_element()
    }

    /// An error from loading a list, with a retry.
    pub fn load_error(&self, error: &str, kinds: &'static [Kind], cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        div()
            .m_4()
            .p_4()
            .flex()
            .items_start()
            .gap_3()
            .rounded_lg()
            .bg(t.danger_soft)
            .child(div().text_color(t.danger).child("⚠"))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(t.text).child("Couldn't load this list"))
                    .child(div().text_xs().text_color(t.text_muted).child(error.to_owned()))
                    .child(div().flex().child(button("retry", "Try again").small().on_click(cx.listener(
                        move |this, _, _, cx| this.store.update(cx, |s, cx| s.refresh(kinds, cx)),
                    )))),
            )
            .into_any_element()
    }

    /// A detail panel on the right of a list, with a close button. What's
    /// selected is remembered per page until it's closed.
    pub fn detail_panel(&self, content: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let layout = self.layout;
        div()
            .id("detail")
            .relative()
            .overflow_hidden()
            .w(px(layout.detail_width))
            .flex_shrink_0()
            .h_full()
            .border_l_1()
            .border_color(t.border)
            .bg(t.surface_alt)
            // Over the list (pinned right, with a shadow) when there's no room beside it.
            .when(layout.detail_overlay, |d| {
                d.absolute().top_0().right_0().bottom_0().occlude().shadow_2xl().border_color(t.border_strong)
            })
            .flex()
            .flex_col()
            .min_h_0()
            .child(
                div().absolute().top_2().right_2().child(
                    icon_button("close-detail", "✕")
                        .tooltip("Close (Esc)")
                        .on_click(cx.listener(|this, _, _, cx| this.close_detail(cx))),
                ),
            )
            .child(div().pr_8().flex().flex_col().flex_1().min_h_0().min_w_0().child(content))
            .into_any_element()
    }

    pub fn close_detail(&mut self, cx: &mut Context<Self>) {
        self.selected.remove(&self.page);
        self.stop_logs(cx);
        self.detail_tab = DetailTab::Overview;
        cx.notify();
    }

    /// Tabs above a detail panel.
    pub fn detail_tabs(&self, tabs: &[DetailTab], cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let current = self.detail_tab;
        div()
            .flex()
            .gap_1()
            .px_4()
            .pt_3()
            .border_b_1()
            .border_color(t.border)
            .children(tabs.iter().map(|&tab| {
                let active = tab == current;
                let label = match tab {
                    DetailTab::Overview => "Overview",
                    DetailTab::Logs => "Logs",
                    DetailTab::Inspect => "Inspect",
                };
                div()
                    .id(label)
                    .px_3()
                    .pb_2()
                    .text_sm()
                    .cursor_pointer()
                    .border_b_2()
                    .border_color(if active { t.accent } else { gpui::transparent_black() })
                    .text_color(if active { t.text } else { t.text_muted })
                    .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.detail_tab = tab;
                        if tab != DetailTab::Logs {
                            this.stop_logs(cx);
                        }
                        cx.notify();
                    }))
            }))
            .into_any_element()
    }

    /// Pretty JSON with a copy button.
    pub fn json_view(&self, value: &serde_json::Value, cx: &App) -> AnyElement {
        let t = theme(cx);
        let text = crate::views::util::pretty_json(value);
        let copy = text.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .child(div().flex().justify_end().child(
                button("copy-json", "Copy JSON")
                    .small()
                    .on_click(move |_, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()))),
            ))
            .child(
                // Long values scroll sideways rather than spill out of the panel.
                div()
                    .id("json-scroll")
                    .w_full()
                    .overflow_x_scroll()
                    .rounded_md()
                    .bg(t.code_bg)
                    .border_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .p_3()
                            .flex()
                            .flex_col()
                            .font_family(crate::theme::MONO)
                            .text_xs()
                            .text_color(t.text)
                            .children(text.lines().map(|l| div().whitespace_nowrap().child(l.to_owned())).collect::<Vec<_>>()),
                    ),
            )
            .into_any_element()
    }

    // -----------------------------------------------------------------
    // Rendering

    fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let running_panel = (!self.layout.compact_sidebar).then(|| self.running_panel(cx)).flatten();
        let store = self.store.read(cx);
        let running = store.containers.data.iter().filter(|c| c.is_running()).count();
        let count = |n: usize| (n > 0).then(|| n.to_string());
        let jobs = store.running_jobs();
        let groups: [&[(Page, Option<String>)]; 3] = [
            &[
                (Page::Containers, (running > 0).then(|| format!("{running} running"))),
                (Page::Images, count(store.images.data.len())),
                (Page::Networks, count(store.networks.data.len())),
                (Page::Volumes, count(store.volumes.data.len())),
            ],
            &[
                (Page::Builder, None),
                (Page::Registries, count(store.registries.data.len())),
                (Page::Machines, count(store.machines.data.len())),
                (Page::System, None),
            ],
            &[
                (Page::Activity, (jobs > 0).then(|| format!("{jobs} working"))),
                (Page::Commands, None),
                (Page::Settings, None),
            ],
        ];
        let page = self.page;
        let hover = t.hover;
        let compact = self.layout.compact_sidebar;

        let nav = groups.into_iter().enumerate().map(|(g, items)| {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .when(g > 0, |d| d.mt_3().pt_3().border_t_1().border_color(t.border))
                .children(items.iter().map(|(p, badge)| {
                    let p = *p;
                    let active = p == page;
                    let title = p.title();
                    let tip = match &badge {
                        Some(b) => format!("{title} ({b})"),
                        None => title.to_owned(),
                    };
                    div()
                        .id(p.title())
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .px_2p5()
                        .h(px(30.))
                        .rounded_md()
                        .text_sm()
                        .cursor_pointer()
                        .when(compact, |d| d.justify_center().px_0())
                        .when(active, |d| d.bg(t.selected).text_color(t.accent).font_weight(FontWeight::MEDIUM))
                        .when(!active, |d| d.text_color(t.text).hover(move |s| s.bg(hover)))
                        .child(div().w(px(16.)).text_center().text_color(if active { t.accent } else { t.text_muted }).child(p.icon()))
                        .when(!compact, |d| {
                            d.child(div().flex_1().child(title))
                                .when_some(badge.clone(), |d, b| d.child(div().text_xs().text_color(t.text_faint).child(b)))
                        })
                        // In the icon rail: the name on hover, and a dot for activity.
                        .when(compact, |d| {
                            d.relative()
                                .tooltip(move |_, cx| crate::ui::tooltip(tip.clone().into(), cx))
                                .when(badge.is_some() && p == Page::Activity, |d| {
                                    d.child(div().absolute().top_1().right_2().child(dot(t.accent)))
                                })
                        })
                        .on_click(cx.listener(move |this, _, window, cx| this.set_page(p, window, cx)))
                }))
        });

        let services = store.services_running();
        let version = store.version().map(|v| format!("container {v}")).unwrap_or_default();
        let update = store.update_available().map(|r| r.version.clone());
        let status_text = if store.status.loaded {
            if services { "Services running" } else { "Services stopped" }
        } else {
            "Checking…"
        };
        if compact {
            return div()
                .w(px(Layout::RAIL))
                .flex_shrink_0()
                .h_full()
                .flex()
                .flex_col()
                .bg(t.sidebar)
                .border_r_1()
                .border_color(t.border)
                .child(div().h(px(44.)).flex_shrink_0())
                .child(div().id("nav").flex_1().min_h_0().overflow_y_scroll().px_2().children(nav))
                .child(
                    div()
                        .id("service-status-compact")
                        .m_2()
                        .h(px(36.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_lg()
                        .bg(t.surface)
                        .border_1()
                        .border_color(t.border)
                        .cursor_pointer()
                        .child(dot(if services { t.success } else { t.text_faint }))
                        .tooltip(move |_, cx| {
                            let text = if services { "Services running. Click to manage." } else { "Services stopped. Click to manage." };
                            crate::ui::tooltip(text.into(), cx)
                        })
                        .on_click(cx.listener(|this, _, window, cx| this.set_page(Page::System, window, cx))),
                )
                .into_any_element();
        }
        div()
            .w(px(Layout::SIDEBAR))
            .flex_shrink_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(t.sidebar)
            .border_r_1()
            .border_color(t.border)
            .child(div().h(px(44.)).flex_shrink_0())
            .child(
                div()
                    .px_4()
                    .pb_4()
                    .flex()
                    .flex_col()
                    .child(div().text_base().font_weight(FontWeight::BOLD).text_color(t.text).child("Containerize"))
                    .child(div().text_xs().text_color(t.text_faint).child("for Apple container")),
            )
            .child(div().id("nav").flex_1().min_h_0().overflow_y_scroll().px_2().children(nav))
            .children(running_panel)
            .child(
                div()
                    .id("service-status")
                    .m_2()
                    .p_3()
                    .rounded_lg()
                    .bg(t.surface)
                    .border_1()
                    .border_color(t.border)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(dot(if services { t.success } else { t.text_faint }))
                            .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(t.text).child(status_text)),
                    )
                    .when(!version.is_empty(), |d| d.child(div().text_xs().text_color(t.text_faint).child(version)))
                    .when_some(update, |d, v| {
                        d.child(
                            div()
                                .id("update-available")
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(t.accent_soft)
                                .text_xs()
                                .text_color(t.text)
                                .cursor_pointer()
                                .child(dot(t.accent))
                                .child(format!("Update available: {v}"))
                                .tooltip(|_, cx| crate::ui::tooltip("Update the container tool".into(), cx))
                                .on_click(cx.listener(|this, _, window, cx| this.begin_update(window, cx))),
                        )
                    })
                    .child(div().flex().gap_1().child(if services {
                        button("svc-stop", "Stop")
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| this.stop_services(window, cx)))
                            .into_any_element()
                    } else {
                        button("svc-start", "Start")
                            .small()
                            .primary()
                            .on_click(cx.listener(|this, _, window, cx| this.start_services(window, cx)))
                            .into_any_element()
                    })
                    .child(
                        button("svc-restart", "Restart")
                            .small()
                            .ghost()
                            .on_click(cx.listener(|this, _, _, cx| this.store.update(cx, |s, cx| s.restart_services(cx)))),
                    )),
            )
            .into_any_element()
    }

    /// What's running right now, in the sidebar: how long each command has
    /// been going, its latest output, a warning if it's gone quiet, and Cancel.
    fn running_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = theme(cx);
        let store = self.store.read(cx);
        let jobs: Vec<_> = store
            .active_jobs()
            .map(|j| (j.id, j.title.clone(), j.duration(), j.last_line(), j.quiet_for(), j.cancelling))
            .collect();
        if jobs.is_empty() {
            return None;
        }
        let more = jobs.len().saturating_sub(3);
        let rows = jobs.into_iter().take(3).map(|(id, title, took, last, quiet, cancelling)| {
            div()
                .id(("running", id))
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .rounded_md()
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.expanded_jobs.insert(id);
                    this.set_page(Page::Activity, window, cx);
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w_0().text_xs().font_weight(FontWeight::MEDIUM).truncate().child(title))
                        .child(div().text_xs().text_color(t.text_faint).child(crate::ui::progress::elapsed(took)))
                        .child(
                            icon_button(("running-cancel", id), if cancelling { "…" } else { "✕" })
                                .tooltip(if cancelling { "Cancelling…" } else { "Cancel" })
                                .disabled(cancelling)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.store.update(cx, |s, cx| {
                                        s.cancel_job(id);
                                        cx.notify();
                                    })
                                })),
                        ),
                )
                .child(crate::ui::progress::activity_bar(("running-bar", id), cx))
                .when_some(last, |d, line| {
                    d.child(div().font_family(crate::theme::MONO).text_xs().text_color(t.text_muted).truncate().child(line))
                })
                .when(quiet.is_some(), |d| {
                    d.child(div().text_xs().text_color(t.warning).child(format!(
                        "No output for {}",
                        crate::ui::progress::elapsed(quiet.unwrap_or_default())
                    )))
                })
        });
        Some(
            div()
                .mx_2()
                .mt_2()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(div().px_2().pb_1().child(crate::ui::section_label("Running now", cx)))
                .children(rows)
                .when(more > 0, |d| {
                    d.child(div().px_2().text_xs().text_color(t.text_faint).child(format!("and {more} more in Activity")))
                })
                .into_any_element(),
        )
    }

    /// The theme from the Appearance setting (or the system's, for "System").
    fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::settings::Appearance;
        let wanted = match self.store.read(cx).settings.appearance {
            Appearance::System => Theme::for_appearance(window.appearance()),
            Appearance::Light => Theme::light(),
            Appearance::Dark => Theme::dark(),
        };
        if theme(cx).dark != wanted.dark {
            cx.set_global(wanted);
        }
    }

    pub fn start_services(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cmd = container_cli::system::SystemStart {
            kernel_install: Some(container_cli::types::KernelInstall::Enable),
            ..Default::default()
        };
        self.run_now("Start container services", cmd, None, window, cx);
    }

    pub fn stop_services(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let running = self.store.read(cx).containers.data.iter().filter(|c| c.is_running()).count();
        let detail = if running > 0 {
            format!("{running} running container(s) will stop too.")
        } else {
            "No containers are running.".into()
        };
        self.run_now(
            "Stop container services",
            container_cli::system::SystemStop::default(),
            Some(("Stop container services?".into(), detail, "Stop")),
            window,
            cx,
        );
    }

    /// The full-window progress screen: startup, updating, quitting, and
    /// problems that need an answer before the app is useful.
    fn render_startup(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let store = self.store.read(cx);
        let phase = store.phase.clone();
        let waited = store.phase_since.elapsed();
        let long = |secs: u64| waited >= Duration::from_secs(secs);
        let restart = |label: &'static str, primary: bool, cx: &mut Context<Self>| {
            let b = button(SharedString::from(format!("restart-{label}")), label);
            let b = if primary { b.primary() } else { b };
            b.on_click(cx.listener(|this, _, _, cx| this.store.update(cx, |s, cx| s.restart_services(cx))))
                .into_any_element()
        };

        let card = match phase {
            Phase::Detecting => ProgressCard {
                id: "detecting".into(),
                icon: "◎",
                title: "Looking for the container tool…".into(),
                detail: None,
                working: true,
                elapsed: long(3).then_some(waited),
                last_line: None,
                warning: long(30).then(|| "This usually takes a second. The container tool may not be responding.".into()),
                actions: if long(30) {
                    vec![button("retry-detect", "Try again")
                        .on_click(cx.listener(|this, _, _, cx| this.store.update(cx, |s, cx| s.boot(cx))))
                        .into_any_element()]
                } else {
                    vec![]
                },
            },
            Phase::Starting => ProgressCard {
                id: "starting".into(),
                icon: "◎",
                title: "Starting container services…".into(),
                detail: Some("This can take a minute the first time, while the Linux kernel downloads.".into()),
                working: true,
                elapsed: Some(waited),
                last_line: None,
                warning: long(120).then(|| {
                    "This is taking longer than usual. A slow download can do this, or the services may be stuck; restarting them usually helps.".into()
                }),
                actions: if long(120) { vec![restart("Restart services", false, cx)] } else { vec![] },
            },
            Phase::Quitting => ProgressCard {
                id: "quitting".into(),
                icon: "◎",
                title: "Stopping container services…".into(),
                detail: Some("Your containers are being shut down cleanly. The app closes when it's done.".into()),
                working: true,
                elapsed: Some(waited),
                last_line: None,
                warning: long(45).then(|| "Some containers take a while to stop. You can quit now; they'll keep stopping on their own.".into()),
                actions: vec![button("quit-now", "Quit now").ghost().on_click(|_, _, cx| cx.quit()).into_any_element()],
            },
            Phase::Updating(step) => {
                let output = store.update_output();
                let (title, detail) = match step {
                    UpdateStep::StoppingServices => (
                        "Stopping services for the update…",
                        "Apple's updater only runs while the services are stopped.",
                    ),
                    UpdateStep::Installing => (
                        "Updating the container tool…",
                        "Enter your password if macOS asks. Downloading and installing can take a few minutes; \
                         the services start again when it's done.",
                    ),
                };
                ProgressCard {
                    id: "updating".into(),
                    icon: "◎",
                    title: title.into(),
                    detail: Some(detail.into()),
                    working: true,
                    elapsed: Some(waited),
                    last_line: output.last().cloned(),
                    warning: long(600).then(|| {
                        "This is taking a long time. If nothing is happening, quit the app; the installer stops on its own.".into()
                    }),
                    actions: vec![],
                }
            }
            Phase::Problem(problem) => {
                let mut actions = vec![];
                match problem.kind {
                    ProblemKind::WontStart => {
                        actions.push(restart("Restart services", true, cx));
                        actions.push(button("retry", "Try again")
                            .on_click(cx.listener(|this, _, _, cx| this.store.update(cx, |s, cx| s.boot(cx))))
                            .into_any_element());
                        actions.push(button("continue", "Continue anyway")
                            .ghost()
                            .on_click(cx.listener(|this, _, _, cx| this.store.update(cx, |s, cx| s.continue_anyway(cx))))
                            .into_any_element());
                    }
                    ProblemKind::NotInstalled => {
                        actions.push(button("get", "Get the container tool")
                            .primary()
                            .on_click(|_, _, cx| cx.open_url("https://github.com/apple/container/releases"))
                            .into_any_element());
                        actions.push(button("retry", "Check again")
                            .on_click(cx.listener(|this, _, _, cx| this.store.update(cx, |s, cx| s.boot(cx))))
                            .into_any_element());
                        actions.push(button("settings", "Settings")
                            .ghost()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.store.update(cx, |s, cx| s.continue_anyway(cx));
                                this.set_page(Page::Settings, window, cx);
                            }))
                            .into_any_element());
                    }
                    ProblemKind::UpdateFailed => {
                        actions.push(button("start-after-update", "Start services")
                            .primary()
                            .on_click(cx.listener(|this, _, _, cx| this.store.update(cx, |s, cx| s.boot(cx))))
                            .into_any_element());
                        actions.push(button("retry-update", "Try the update again")
                            .on_click(cx.listener(|this, _, window, cx| this.begin_update(window, cx)))
                            .into_any_element());
                        if let Some(log) = store.update_log.clone() {
                            actions.push(button("update-log", "Show the log")
                                .ghost()
                                .on_click(move |_, _, cx| cx.reveal_path(&log))
                                .into_any_element());
                        }
                    }
                }
                ProgressCard {
                    id: "problem".into(),
                    icon: "⚠",
                    title: problem.title,
                    detail: Some(problem.detail),
                    working: false,
                    elapsed: None,
                    last_line: None,
                    warning: None,
                    actions,
                }
            }
            Phase::Ready => unreachable!(),
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .bg(t.bg)
            .child(progress_card(card, cx))
            .into_any_element()
    }

    /// Asks, then updates the container tool.
    pub fn begin_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.read(cx);
        let target = store.update_available().map(|r| r.version.clone());
        let running = store.containers.data.iter().filter(|c| c.is_running()).count();
        let message = match &target {
            Some(v) => format!("Update the container tool to {v}?"),
            None => "Run Apple's container updater?".to_owned(),
        };
        let detail = format!(
            "The services are stopped first{}, then Apple's updater downloads and installs the new version \
             (macOS asks for your password). The services start again when it's done.",
            if running > 0 { format!(", which stops {running} running container(s)") } else { String::new() }
        );
        self.confirm(&message, &detail, "Update", window, cx, |this, _, cx| {
            this.sheet = None;
            let result = this.store.update(cx, |s, cx| s.start_update(cx));
            if let Err(e) = result {
                this.toast("Couldn't start the update".into(), Some(e), Tone::Danger, None, cx);
            }
        });
    }

    fn render_toasts(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        div()
            .absolute()
            .bottom_4()
            .right_4()
            .w(px(360.))
            .flex()
            .flex_col()
            .gap_2()
            .children(self.toasts.iter().map(|toast| {
                let (_, fg) = toast.tone.colors(&t);
                let id = toast.id;
                let job = toast.job;
                div()
                    .id(("toast", id))
                    .occlude()
                    .flex()
                    .items_start()
                    .gap_3()
                    .p_3()
                    .rounded_lg()
                    .bg(t.surface)
                    .border_1()
                    .border_color(t.border_strong)
                    .shadow_lg()
                    .child(div().pt_0p5().child(dot(fg)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(t.text).child(toast.title.clone()))
                            .when_some(toast.detail.clone(), |d, detail| {
                                d.child(div().text_xs().text_color(t.text_muted).line_clamp(3).child(detail))
                            })
                            .when_some(toast.action.clone(), |d, action| {
                                let label = match &action {
                                    ToastAction::Restore { label, .. } => label.clone(),
                                    ToastAction::Recreate { .. } => "Edit and recreate…".to_owned(),
                                };
                                d.child(div().flex().child(
                                    button(SharedString::from(format!("toast-action-{id}")), label).small().primary().on_click(
                                        cx.listener(move |this, _, window, cx| {
                                            this.toasts.retain(|t| t.id != id);
                                            match action.clone() {
                                                ToastAction::Restore { title, cmd, .. } => {
                                                    this.store.update(cx, |s, cx| s.run(title, cmd, Launch::Direct, None, cx));
                                                }
                                                ToastAction::Recreate { container } => {
                                                    this.open_edit(&container, false, window, cx)
                                                }
                                            }
                                            cx.notify();
                                        }),
                                    ),
                                ))
                            })
                            .when_some(job, |d, job| {
                                d.child(div().flex().child(
                                    button(("toast-details", id), "Show details").small().ghost().on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            this.expanded_jobs.insert(job);
                                            this.toasts.retain(|t| t.id != id);
                                            this.set_page(Page::Activity, window, cx);
                                        },
                                    )),
                                ))
                            }),
                    )
                    .child(icon_button(("toast-close", id), "✕").on_click(cx.listener(move |this, _, _, cx| {
                        this.toasts.retain(|t| t.id != id);
                        cx.notify();
                    })))
            }))
            .into_any_element()
    }

    fn render_services_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = theme(cx);
        let store = self.store.read(cx);
        if let Some((client, server)) = store.services_outdated().filter(|_| store.services_running()) {
            return Some(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_6()
                    .py_2()
                    .bg(t.warning_soft)
                    .border_b_1()
                    .border_color(t.border)
                    .child(div().text_color(t.warning).child("⚠"))
                    .child(div().flex_1().text_sm().text_color(t.text).child(format!(
                        "The services are still running version {server}, but the container tool is {client}. Restart them to finish updating."
                    )))
                    .child(
                        button("banner-restart", "Restart services")
                            .small()
                            .primary()
                            .on_click(cx.listener(|this, _, _, cx| this.store.update(cx, |s, cx| s.restart_services(cx)))),
                    )
                    .into_any_element(),
            );
        }
        if !store.status.loaded || store.services_running() {
            return None;
        }
        Some(
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_6()
                .py_2()
                .bg(t.warning_soft)
                .border_b_1()
                .border_color(t.border)
                .child(div().text_color(t.warning).child("⚠"))
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .text_color(t.text)
                        .child("Container services are stopped. Start them to see and run containers."),
                )
                .child(
                    button("banner-start", "Start services")
                        .small()
                        .primary()
                        .on_click(cx.listener(|this, _, window, cx| this.start_services(window, cx))),
                )
                .into_any_element(),
        )
    }

    fn render_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.page {
            Page::Containers => self.render_containers(window, cx),
            Page::Images => self.render_images(window, cx),
            Page::Networks => self.render_networks(window, cx),
            Page::Volumes => self.render_volumes(window, cx),
            Page::Builder => self.render_builder(window, cx),
            Page::Registries => self.render_registries(window, cx),
            Page::Machines => self.render_machines(window, cx),
            Page::System => self.render_system(window, cx),
            Page::Activity => self.render_activity(window, cx),
            Page::Commands => self.render_commands(window, cx),
            Page::Settings => self.render_settings(window, cx),
        }
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let viewport = window.viewport_size();
        self.layout = self.layout.resized(viewport.width / px(1.), viewport.height / px(1.));
        self.apply_theme(window, cx);
        if self.is_busy(cx) {
            self.ensure_ticker(cx);
        }
        let phase = self.store.read(cx).phase.clone();
        let ready = phase == Phase::Ready;

        let content = if ready {
            let banner = self.render_services_banner(cx);
            let page = self.render_page(window, cx);
            div()
                .size_full()
                .flex()
                .child(self.render_sidebar(cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .flex_col()
                        .child(div().h(px(28.)).flex_shrink_0())
                        .children(banner)
                        .child(div().flex_1().min_h_0().flex().flex_col().child(page)),
                )
                .into_any_element()
        } else {
            self.render_startup(cx)
        };

        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Quit, window, cx| this.request_quit(window, cx)))
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| {
                if this.sheet.is_some() {
                    this.close_sheet(window, cx);
                } else if this.selected.contains_key(&this.page) {
                    this.close_detail(cx);
                }
            }))
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrev, window, cx| window.focus_prev(cx)))
            .size_full()
            .relative()
            .bg(t.bg)
            .text_color(t.text)
            .child(content)
            .when_some(self.sheet.clone(), |d, sheet| {
                d.child(
                    div()
                        .id("sheet-backdrop")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(t.backdrop)
                        .flex()
                        .items_center()
                        .justify_center()
                        .p_6()
                        .child(sheet),
                )
            })
            .child(self.render_toasts(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::Layout;

    #[test]
    fn layout_adapts_to_window_size() {
        // The minimum window: icon rail, detail slides over the list.
        let small = Layout::new(720.0, 480.0);
        assert!(small.compact_sidebar);
        assert!(small.detail_overlay);
        assert!(small.detail_width <= small.content_width - 24.0);
        assert_eq!(small.list_width(true), small.content_width);

        // A typical window: full sidebar, detail beside a usable list.
        let medium = Layout::new(1240.0, 800.0);
        assert!(!medium.compact_sidebar);
        assert!(!medium.detail_overlay);
        assert!(medium.list_width(true) >= 460.0);

        // Just above the rail breakpoint: full sidebar, detail still fits beside.
        let mid = Layout::new(1050.0, 700.0);
        assert!(!mid.compact_sidebar && !mid.detail_overlay);
        assert!(mid.list_width(true) >= 460.0);

        // Below ~860 px the list would get too narrow, so the detail slides over.
        assert!(Layout::new(840.0, 600.0).detail_overlay);
        assert!(!Layout::new(900.0, 600.0).detail_overlay);

        // Wide: the detail panel grows, but not past its maximum.
        let wide = Layout::new(2400.0, 1400.0);
        assert_eq!(wide.detail_width, 600.0);
        assert!(!wide.detail_overlay);
    }
}
