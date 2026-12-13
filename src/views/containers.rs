//! The Containers page.

use container_cli::container::{Delete, Exec, Kill, Start, Stop};
use container_cli::form::FieldValue;
use container_cli::options::ProcessOptions;
use container_cli::output::{ContainerInfo, WithRaw, format_bytes};
use gpui::{SharedString, AnyElement, Context, FontWeight, Window, div, prelude::*, px};

use crate::catalog::Kind;
use crate::store::{Step, UsageSample, is_builder};
use crate::views::charts::{self, ChartSeries, ChartSpec};
use crate::theme::{MONO, theme};
use crate::ui::{Tone, badge, button, dot, empty_state, icon_button, list_row, property, section_label, switch};
use crate::views::util::{relative_time, short_id};
use crate::views::workspace::{DetailTab, Workspace};

fn text(s: &str) -> FieldValue {
    FieldValue::Text(s.to_owned())
}

fn list(items: &[&str]) -> FieldValue {
    FieldValue::List(items.iter().map(|s| (*s).to_owned()).collect())
}

/// Which list columns fit. Name, CPU and the actions always show; the rest
/// step aside as the list narrows (they're all in the detail panel too).
#[derive(Debug, Clone, Copy)]
struct Columns {
    ports: bool,
    trend: bool,
    memory: bool,
}

impl Columns {
    fn for_width(width: f32) -> Self {
        Self { ports: width >= 620.0, memory: width >= 700.0, trend: width >= 800.0 }
    }

    fn cpu_width(self) -> f32 {
        if self.trend { 120.0 } else { 56.0 }
    }
}

pub fn state_tone(state: &str) -> Tone {
    match state {
        "running" => Tone::Success,
        "stopping" => Tone::Warning,
        "stopped" => Tone::Neutral,
        _ => Tone::Neutral,
    }
}

impl Workspace {
    pub fn render_containers(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let store = self.store.read(cx);
        let query = self.search_text(cx);
        let all = &store.containers.data;
        let running = all.iter().filter(|c| c.is_running()).count();
        let shown: Vec<WithRaw<ContainerInfo>> = all
            .iter()
            .filter(|c| self.show_stopped || c.is_running())
            .filter(|c| {
                query.is_empty()
                    || c.id.to_lowercase().contains(&query)
                    || c.configuration.image.reference.to_lowercase().contains(&query)
            })
            .cloned()
            .collect();
        let selected_id = self.selected.get(&self.page).cloned();
        let selected = selected_id
            .as_ref()
            .and_then(|id| all.iter().find(|c| &c.id == id).cloned());
        let error = store.containers.error.clone();
        let loaded = store.containers.loaded;
        let stats = store.stats.clone();
        let show_stopped = self.show_stopped;

        let header = self.page_header(
            "Containers",
            Some(format!("{running} running · {} total", all.len())),
            vec![
                self.search_box(cx),
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(t.text_muted)
                    .child(switch("show-stopped", show_stopped).on_toggle(cx.listener(|this, on: &bool, _, cx| {
                        this.show_stopped = *on;
                        cx.notify();
                    })))
                    .child("Show stopped")
                    .into_any_element(),
                button("create-container", "Create…")
                    .tooltip("Set up a container without starting it")
                    .on_click(cx.listener(|this, _, window, cx| this.open_path(&["create"], &[], window, cx)))
                    .into_any_element(),
                button("new-container", "New container")
                    .primary()
                    .icon("+")
                    .on_click(cx.listener(|this, _, window, cx| this.open_path(&["run"], &[], window, cx)))
                    .into_any_element(),
            ],
            cx,
        );

        let body: AnyElement = if let Some(error) = error.filter(|_| all.is_empty()) {
            self.load_error(&error, &[Kind::Containers], cx)
        } else if !loaded {
            crate::ui::progress::loading_panel("containers-loading", "Loading containers…", cx)
        } else if all.is_empty() {
            empty_state(
                "▣",
                "No containers yet",
                "A container runs an app from an image, isolated in its own lightweight Linux VM. \
                 Start one from an image such as nginx or postgres.",
                Some(
                    button("first-container", "Run your first container")
                        .primary()
                        .on_click(cx.listener(|this, _, window, cx| this.open_path(&["run"], &[], window, cx)))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element()
        } else if shown.is_empty() {
            empty_state("⌕", "Nothing matches", "Try a different search, or show stopped containers.", None, cx)
                .into_any_element()
        } else {
            let cols = Columns::for_width(self.layout.list_width(selected.is_some()));
            let rows = shown.iter().map(|c| self.container_row(c, selected_id.as_deref(), &stats, cols, cx));
            div()
                .id("container-list")
                .flex_1()
                .overflow_y_scroll()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .px_4()
                        .h(px(32.))
                        .border_b_1()
                        .border_color(t.border)
                        .text_xs()
                        .text_color(t.text_faint)
                        .child(div().flex_1().child("NAME"))
                        .when(cols.ports, |d| d.child(div().w(px(150.)).child("PORTS")))
                        .child(div().w(px(cols.cpu_width())).child(if cols.trend { "CPU (5 MIN)" } else { "CPU" }))
                        .when(cols.memory, |d| d.child(div().w(px(80.)).child("MEMORY")))
                        .child(div().w(px(96.))),
                )
                .children(rows)
                .into_any_element()
        };

        let detail = selected.map(|c| {
            let content = self.container_detail(&c, cx);
            self.detail_panel(content, cx)
        });

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(div().flex_1().min_w_0().flex().flex_col().child(body))
                    .children(detail),
            )
            .into_any_element()
    }

    fn container_row(
        &self,
        c: &WithRaw<ContainerInfo>,
        selected: Option<&str>,
        stats: &std::collections::HashMap<String, container_cli::output::ContainerStats>,
        cols: Columns,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = theme(cx);
        let id = c.id.clone();
        let running = c.is_running();
        let s = stats.get(&c.id);
        let cpus = c.configuration.resources.cpus.max(1) as f64;
        let cpu = s
            .and_then(|s| s.cpu_utilization)
            .map(|u| charts::percent((u / cpus * 100.0).clamp(0.0, 100.0)))
            .unwrap_or_else(|| if running { "…".into() } else { "—".into() });
        let now = std::time::Instant::now();
        let trend: Vec<(f32, f64)> = self
            .store
            .read(cx)
            .usage
            .get(&c.id)
            .map(|h| h.iter().filter_map(|u| u.cpu.map(|v| ((now - u.at).as_secs_f32(), v))).collect())
            .unwrap_or_default();
        let mem = s
            .and_then(|s| s.memory_usage_bytes)
            .map(format_bytes)
            .unwrap_or_else(|| if running { "…".into() } else { "—".into() });
        let ports = c.configuration.published_ports.clone();
        let busy = self.store.read(cx).busy_with(&c.id).map(|j| (j.title.clone(), j.duration()));

        let (start_id, stop_id, restart_id, del_id) = (id.clone(), id.clone(), id.clone(), id.clone());
        let select_id = id.clone();
        list_row(SharedString::from(format!("container-{}", id.clone())), selected == Some(id.as_str()), cx)
            .on_click(cx.listener(move |this, _, _, cx| this.select(select_id.clone(), cx)))
            .child(dot(if running { t.success } else { t.text_faint }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(t.text).truncate().child(id.clone()))
                            .when(is_builder(c), |d| d.child(badge("image builder", Tone::Neutral, cx))),
                    )
                    .child(div().text_xs().text_color(t.text_muted).truncate().child(c.configuration.image.reference.clone())),
            )
            .when(cols.ports, |d| d.child(
                div().w(px(150.)).flex().flex_wrap().gap_1().children(ports.iter().map(|p| {
                    let port = p.host_port;
                    let label = format!("{}→{}", p.host_port, p.container_port);
                    div()
                        .id(("port", port as usize))
                        .px_1p5()
                        .rounded_sm()
                        .bg(t.accent_soft)
                        .text_color(t.accent)
                        .text_xs()
                        .cursor_pointer()
                        .child(label)
                        .tooltip(move |_, cx| crate::ui::tooltip(format!("Open http://localhost:{port}").into(), cx))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            cx.open_url(&format!("http://localhost:{port}"));
                        })
                })),
            ))
            .child(
                div()
                    .w(px(cols.cpu_width()))
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(cols.trend, |d| d.child(charts::sparkline(trend, 300.0, 100.0, cx)))
                    .child(div().text_sm().text_color(t.text_muted).child(cpu)),
            )
            .when(cols.memory, |d| d.child(div().w(px(80.)).text_sm().text_color(t.text_muted).child(mem)))
            .when_some(busy.clone(), |d, (title, took)| {
                d.child(
                    div()
                        .id(SharedString::from(format!("busy-{}", id)))
                        .w(px(96.))
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap_1p5()
                        .child(crate::ui::progress::pulse(SharedString::from(format!("busy-dot-{}", id)), t.accent))
                        .child(div().text_xs().text_color(t.text_muted).child(crate::ui::progress::elapsed(took)))
                        .tooltip(move |_, cx| crate::ui::tooltip(format!("{title}…").into(), cx)),
                )
            })
            .when(busy.is_none(), |d| d.child(
                div()
                    .w(px(96.))
                    .flex()
                    .justify_end()
                    .gap_0p5()
                    .child(if running {
                        icon_button(SharedString::from(format!("stop-{}", id.clone())), "■")
                            .tooltip("Stop")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let cmd = Stop { ids: vec![stop_id.clone().into()], ..Default::default() };
                                this.run_now(format!("Stop {stop_id}"), cmd, None, window, cx);
                            }))
                    } else {
                        icon_button(SharedString::from(format!("start-{}", id.clone())), "▶")
                            .tooltip("Start")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let cmd = Start { id: start_id.clone().into(), ..Default::default() };
                                this.run_now(format!("Start {start_id}"), cmd, None, window, cx);
                            }))
                    })
                    .child(
                        icon_button(SharedString::from(format!("restart-{}", id.clone())), "↻")
                            .tooltip("Restart")
                            .disabled(!running)
                            .on_click(cx.listener(move |this, _, _, cx| this.restart_container(&restart_id, cx))),
                    )
                    .child(
                        icon_button(SharedString::from(format!("delete-{}", id.clone())), "✕")
                            .tooltip("Delete")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.delete_container(&del_id, running, window, cx)
                            })),
                    ),
            ))
            .into_any_element()
    }

    pub fn restart_container(&mut self, id: &str, cx: &mut Context<Self>) {
        let stop = Stop { ids: vec![id.into()], ..Default::default() };
        let start = Start { id: id.into(), ..Default::default() };
        self.store.update(cx, |s, cx| {
            s.run_sequence(vec![Step::new(format!("Stop {id}"), stop), Step::new(format!("Start {id}"), start)], cx)
        });
    }

    pub fn delete_container(&mut self, id: &str, running: bool, window: &mut Window, cx: &mut Context<Self>) {
        let cmd = Delete { ids: vec![id.into()], force: running, ..Default::default() };
        let detail = if running {
            "It's running, so it will be stopped first. Its files are removed; volumes are kept."
        } else {
            "Its files are removed; volumes are kept."
        };
        self.run_now(
            format!("Delete {id}"),
            cmd,
            Some((format!("Delete container “{id}”?"), detail.into(), "Delete")),
            window,
            cx,
        );
        if self.selected.get(&self.page).map(String::as_str) == Some(id) {
            self.selected.remove(&self.page);
        }
    }

    fn container_detail(&mut self, c: &WithRaw<ContainerInfo>, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let tab = self.detail_tab;
        let id = c.id.clone();
        let running = c.is_running();

        let title = div()
            .flex()
            .flex_col()
            .gap_1()
            .px_4()
            .pt_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(t.text).truncate().child(id.clone()))
                    .child(badge(c.status.state.clone(), state_tone(&c.status.state), cx)),
            )
            .child(div().text_xs().text_color(t.text_muted).child(c.configuration.image.reference.clone()));

        let content: AnyElement = match tab {
            DetailTab::Overview => self.container_overview(c, cx),
            DetailTab::Logs => {
                self.ensure_logs(&id, cx);
                self.logs_view(cx)
            }
            DetailTab::Inspect => self.json_view(&c.raw, cx),
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .child(title)
            .child(self.container_actions(&id, running, cx))
            .child(self.detail_tabs(&[DetailTab::Overview, DetailTab::Logs, DetailTab::Inspect], cx))
            .child(
                div()
                    .id("detail-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(tab == DetailTab::Logs, |d| d.overflow_hidden())
                    .child(content),
            )
            .into_any_element()
    }

    fn container_actions(&self, id: &str, running: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut actions: Vec<AnyElement> = Vec::new();
        let i = id.to_owned();
        if running {
            let a = i.clone();
            actions.push(
                button("d-terminal", "Open terminal")
                    .primary()
                    .tooltip("Open a shell inside this container in Terminal")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let cmd = Exec {
                            process: ProcessOptions { interactive: true, tty: true, ..Default::default() },
                            id: a.clone().into(),
                            args: vec!["sh".into()],
                            ..Default::default()
                        };
                        this.run_in_terminal(&format!("Shell in {a}"), cmd, cx);
                    }))
                    .small()
                    .into_any_element(),
            );
            let a = i.clone();
            actions.push(
                button("d-stop", "Stop…")
                    .small()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_path(&["stop"], &[("ids", list(&[&a]))], window, cx)
                    }))
                    .into_any_element(),
            );
            let a = i.clone();
            actions.push(
                button("d-kill", "Kill…")
                    .small()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_path(&["kill"], &[("ids", list(&[&a]))], window, cx)
                    }))
                    .into_any_element(),
            );
            let a = i.clone();
            actions.push(
                button("d-exec", "Run command…")
                    .small()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_path(&["exec"], &[("id", text(&a))], window, cx)
                    }))
                    .into_any_element(),
            );
            let a = i.clone();
            actions.push(
                button("d-stats", "Usage")
                    .small()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_path(&["stats"], &[("ids", list(&[&a]))], window, cx)
                    }))
                    .into_any_element(),
            );
        } else {
            let a = i.clone();
            actions.push(
                button("d-start", "Start")
                    .primary()
                    .small()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let cmd = Start { id: a.clone().into(), ..Default::default() };
                        this.run_now(format!("Start {a}"), cmd, None, window, cx);
                    }))
                    .into_any_element(),
            );
            let a = i.clone();
            actions.push(
                button("d-start-opts", "Start…")
                    .small()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_path(&["start"], &[("id", text(&a))], window, cx)
                    }))
                    .into_any_element(),
            );
        }
        let a = i.clone();
        actions.push(
            button("d-edit", "Edit…")
                .small()
                .tooltip("Change its settings (recreates the container; volumes are kept)")
                .on_click(cx.listener(move |this, _, window, cx| this.open_edit(&a, false, window, cx)))
                .into_any_element(),
        );
        let a = i.clone();
        actions.push(
            button("d-duplicate", "Duplicate…")
                .small()
                .tooltip("Make a new container with the same settings")
                .on_click(cx.listener(move |this, _, window, cx| this.open_edit(&a, true, window, cx)))
                .into_any_element(),
        );
        let a = i.clone();
        actions.push(
            button("d-copy", "Copy files…")
                .small()
                .on_click(cx.listener(move |this, _, window, cx| {
                    let from = format!("{a}:/");
                    this.open_path(&["copy"], &[("source", text(&from))], window, cx)
                }))
                .into_any_element(),
        );
        let a = i.clone();
        actions.push(
            button("d-commit", "Save as image…")
                .small()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_path(&["commit"], &[("id", text(&a))], window, cx)
                }))
                .into_any_element(),
        );
        let a = i.clone();
        actions.push(
            button("d-export", "Export…")
                .small()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_path(&["export"], &[("id", text(&a))], window, cx)
                }))
                .into_any_element(),
        );
        let a = i.clone();
        actions.push(
            button("d-delete", "Delete…")
                .small()
                .danger()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_path(&["delete"], &[("ids", list(&[&a]))], window, cx)
                }))
                .into_any_element(),
        );
        let _ = Kill::default();
        div().flex().flex_wrap().gap_1p5().px_4().py_3().children(actions).into_any_element()
    }

    fn container_overview(&self, c: &WithRaw<ContainerInfo>, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let cfg = &c.configuration;
        let store = self.store.read(cx);
        let stats = store.stats.get(&c.id).cloned();

        let mut overview = div().flex().flex_col().gap_4().p_4();

        let running = c.is_running();
        let history = store.usage.get(&c.id).cloned().unwrap_or_default();
        if running || !history.is_empty() {
            let now = std::time::Instant::now();
            let points = |f: fn(&UsageSample) -> Option<f64>| -> Vec<(f32, f64)> {
                history
                    .iter()
                    .filter_map(|s| f(s).map(|v| ((now - s.at).as_secs_f32(), v)))
                    .collect()
            };
            let limit = stats
                .as_ref()
                .and_then(|s| s.memory_limit_bytes)
                .or(Some(cfg.resources.memory_in_bytes).filter(|m| *m > 0));
            let id = c.id.clone();
            let [blue, orange, _] = t.series;
            let cpu = self.line_chart(
                ChartSpec {
                    id: format!("{id}-cpu").into(),
                    title: "CPU",
                    subtitle: Some(format!(
                        "of the {} CPU{} it was given",
                        cfg.resources.cpus,
                        if cfg.resources.cpus == 1 { "" } else { "s" }
                    )),
                    series: vec![ChartSeries { name: "CPU", color: blue, points: points(|s| s.cpu) }],
                    y_max: Some(100.0),
                    format: charts::percent,
                    height: 72.0,
                },
                cx,
            );
            let memory = self.line_chart(
                ChartSpec {
                    id: format!("{id}-memory").into(),
                    title: "Memory",
                    subtitle: limit.map(|l| format!("limit {}", format_bytes(l))),
                    series: vec![ChartSeries {
                        name: "Memory",
                        color: blue,
                        points: points(|s| s.memory.map(|m| m as f64)),
                    }],
                    y_max: None,
                    format: charts::bytes,
                    height: 72.0,
                },
                cx,
            );
            let network = self.line_chart(
                ChartSpec {
                    id: format!("{id}-network").into(),
                    title: "Network",
                    subtitle: None,
                    series: vec![
                        ChartSeries { name: "in", color: blue, points: points(|s| s.net_in) },
                        ChartSeries { name: "out", color: orange, points: points(|s| s.net_out) },
                    ],
                    y_max: None,
                    format: charts::rate,
                    height: 72.0,
                },
                cx,
            );
            let disk = self.line_chart(
                ChartSpec {
                    id: format!("{id}-disk").into(),
                    title: "Disk",
                    subtitle: None,
                    series: vec![
                        ChartSeries { name: "read", color: blue, points: points(|s| s.disk_read) },
                        ChartSeries { name: "write", color: orange, points: points(|s| s.disk_write) },
                    ],
                    y_max: None,
                    format: charts::rate,
                    height: 72.0,
                },
                cx,
            );
            let processes = stats.as_ref().and_then(|s| s.num_processes);
            overview = overview.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(section_label("Usage", cx))
                            .child(self.chart_window_picker(cx)),
                    )
                    .child(cpu)
                    .child(memory)
                    .child(network)
                    .child(disk)
                    .when_some(processes, |d, n| {
                        d.child(div().text_xs().text_color(t.text_muted).child(format!(
                            "{n} process{} running",
                            if n == 1 { "" } else { "es" }
                        )))
                    }),
            );
        }

        let command = cfg.init_process.command_line();
        let mut props = div()
            .flex()
            .flex_col()
            .child(section_label("Details", cx))
            .child(property("Image", div().child(cfg.image.reference.clone()), cx))
            .child(property("Command", div().font_family(MONO).text_xs().child(if command.is_empty() { "—".into() } else { command }), cx))
            .child(property(
                "Created",
                div().child(cfg.creation_date.as_deref().map(relative_time).unwrap_or("—".into())),
                cx,
            ))
            .child(property("Platform", div().child(cfg.platform.label()), cx))
            .child(property(
                "Resources",
                div().child(format!(
                    "{} CPU{} · {}",
                    cfg.resources.cpus,
                    if cfg.resources.cpus == 1 { "" } else { "s" },
                    format_bytes(cfg.resources.memory_in_bytes)
                )),
                cx,
            ));
        if !cfg.init_process.working_directory.is_empty() {
            props = props.child(property("Working dir", div().child(cfg.init_process.working_directory.clone()), cx));
        }
        if let Some(digest) = Some(&cfg.image.descriptor.digest).filter(|d| !d.is_empty()) {
            props = props.child(property("Image digest", div().font_family(MONO).text_xs().child(short_id(digest).to_owned()), cx));
        }
        overview = overview.child(props);

        // Networking
        let mut net = div().flex().flex_col().child(section_label("Networking", cx));
        for p in &cfg.published_ports {
            let port = p.host_port;
            net = net.child(property(
                "Port",
                div()
                    .id(("open-port", port as usize))
                    .flex()
                    .gap_2()
                    .child(p.label())
                    .child(div().text_color(t.accent).cursor_pointer().child("Open ↗"))
                    .on_click(move |_, _, cx| cx.open_url(&format!("http://localhost:{port}"))),
                cx,
            ));
        }
        for n in &c.status.networks {
            let address = n.ipv4_address.clone().unwrap_or_else(|| "—".into());
            net = net.child(property(format!("Network “{}”", n.network), div().child(address), cx));
        }
        if cfg.published_ports.is_empty() && c.status.networks.is_empty() {
            net = net.child(div().text_sm().text_color(t.text_muted).py_1().child("No published ports."));
        }
        overview = overview.child(net);

        // Storage
        if !cfg.mounts.is_empty() {
            let mut storage = div().flex().flex_col().child(section_label("Storage", cx));
            for m in &cfg.mounts {
                let dest = m["destination"].as_str().unwrap_or("?").to_owned();
                let source = m["type"]["volume"]["name"]
                    .as_str()
                    .map(|v| format!("volume “{v}”"))
                    .or_else(|| m["source"].as_str().map(str::to_owned))
                    .unwrap_or_default();
                storage = storage.child(property(dest, div().text_xs().child(source), cx));
            }
            overview = overview.child(storage);
        }

        // Environment
        if !cfg.init_process.environment.is_empty() {
            overview = overview.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(section_label("Environment", cx))
                    .children(cfg.init_process.environment.iter().map(|e| {
                        div().font_family(MONO).text_xs().text_color(t.text_muted).child(e.clone())
                    })),
            );
        }

        if !cfg.labels.is_empty() {
            let mut labels = div().flex().flex_col().child(section_label("Labels", cx));
            for (k, v) in &cfg.labels {
                labels = labels.child(property(k.clone(), div().text_xs().child(v.clone()), cx));
            }
            overview = overview.child(labels);
        }

        overview.into_any_element()
    }

    fn logs_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let Some(logs) = self.logs.as_mut() else {
            return div().into_any_element();
        };
        let store = self.store.read(cx);
        let Some(job) = store.job(logs.job) else {
            return div().into_any_element();
        };
        let lines = job.lines();
        if lines.len() != logs.seen_lines {
            logs.seen_lines = lines.len();
            logs.scroll.scroll_to_bottom();
        }
        let status = job.status.clone();
        let job_age = job.duration();
        let scroll = logs.scroll.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("log-lines")
                    .track_scroll(&scroll)
                    .overflow_x_hidden()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .m_3()
                    .p_3()
                    .rounded_md()
                    .bg(t.code_bg)
                    .border_1()
                    .border_color(t.border)
                    .font_family(MONO)
                    .text_xs()
                    .when(lines.is_empty(), |d| {
                        let waited = job_age;
                        d.child(if status.is_running() && waited < std::time::Duration::from_secs(10) {
                            crate::ui::progress::loading_panel("logs-connecting", "Reading logs…", cx)
                        } else if status.is_running() {
                            div()
                                .text_color(t.text_faint)
                                .child("No logs yet. This container hasn't printed anything; new lines appear here as they're written.")
                                .into_any_element()
                        } else {
                            div().text_color(t.text_faint).child("No logs.").into_any_element()
                        })
                    })
                    .children(lines.into_iter().map(|l| {
                        div()
                            .text_color(if l.is_error { t.warning } else { t.text })
                            .child(if l.text.is_empty() { " ".to_owned() } else { l.text })
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .pb_3()
                    .text_xs()
                    .text_color(t.text_faint)
                    .child(dot(if status.is_running() { t.success } else { t.text_faint }))
                    .child(if status.is_running() { "Following new output" } else { "Stopped following" }),
            )
            .into_any_element()
    }
}
