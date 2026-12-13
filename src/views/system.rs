//! The System and Settings pages.

use container_cli::form::FieldValue;
use container_cli::output::format_bytes;
use container_cli::system::SystemDf;
use gpui::{AnyElement, Context, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::catalog::Kind;
use crate::theme::{MONO, theme};
use crate::ui::{button, card, card_header, dot, icon_button, property, switch};
use crate::views::charts::{self, ChartSeries, ChartSpec, segmented_bar};
use crate::settings::Appearance;
use crate::views::workspace::Workspace;

impl Workspace {
    pub fn render_system(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let store = self.store.read(cx);
        let status = store.status.data.clone().unwrap_or_default();
        let running = status.is_running();
        let disk = store.disk.data.clone();
        let disk_error = store.disk.error.clone();
        let dns = store.dns.data.clone();
        let dns_error = store.dns.error.clone();
        let properties = store.properties.data.clone();
        let version = store.version().map(str::to_owned);
        let program = store
            .cli
            .resolved_program()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| store.cli.program_path().display().to_string());

        let store = self.store.read(cx);
        let update = store.update_available().cloned();
        let checked = store.release_checked;
        let release_error = store.release_error.clone();
        let latest = store.latest_release.clone();
        let updates_row = div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(match (&update, &latest, &release_error) {
                (Some(r), _, _) => div().text_color(t.text).child(format!("Version {} is available", r.version)),
                (None, Some(_), _) => div().text_color(t.text).child("Up to date"),
                (None, None, Some(e)) => div().text_color(t.text_muted).child(e.clone()),
                (None, None, None) => div().text_color(t.text_muted).child("Not checked yet"),
            })
            .when_some(checked, |d, at| {
                let mins = at.elapsed().as_secs() / 60;
                d.child(div().text_xs().text_color(t.text_faint).child(if mins == 0 {
                    "Checked just now".to_owned()
                } else {
                    format!("Checked {mins} min ago")
                }))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1p5()
                    .when_some(update.clone(), |d, r| {
                        let url = r.url.clone();
                        d.child(button("do-update", format!("Update to {}…", r.version)).small().primary().on_click(
                            cx.listener(|this, _, window, cx| this.begin_update(window, cx)),
                        ))
                        .child(button("release-notes", "What's new").small().on_click(move |_, _, cx| cx.open_url(&url)))
                    })
                    .child(button("check-updates", "Check now").small().ghost().on_click(cx.listener(|this, _, _, cx| {
                        this.store.update(cx, |s, cx| s.check_for_updates(cx))
                    }))),
            );

        let header = self.page_header(
            "System",
            Some("The background services that run your containers.".into()),
            vec![
                button("svc-logs", "Service logs…")
                    .on_click(cx.listener(|this, _, window, cx| this.open_path(&["system", "logs"], &[], window, cx)))
                    .into_any_element(),
                button("refresh-system", "Refresh")
                    .icon("↻")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.store.update(cx, |s, cx| {
                            s.refresh(&[Kind::Status, Kind::Disk, Kind::Dns, Kind::Properties], cx)
                        })
                    }))
                    .into_any_element(),
            ],
            cx,
        );

        // Services
        let mut services = div()
            .p_4()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pb_2()
                    .child(dot(if running { t.success } else { t.text_faint }))
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(if running {
                        "Running"
                    } else if status.status.is_empty() {
                        "Unknown"
                    } else {
                        "Not running"
                    })),
            )
            .child(property("Container tool", div().child(version.map(|v| format!("version {v}")).unwrap_or("—".into())), cx))
            .child(property("Location", div().font_family(MONO).text_xs().child(program), cx))
            .child(property("Updates", updates_row, cx));
        if let Some(server) = &status.server {
            services = services.child(property("Service version", div().child(server.version.clone()), cx));
        }
        if let Some(r) = &status.resources {
            services = services.child(property(
                "Containers",
                div().child(format!("{} running of {}", r.containers_running, r.containers_total)),
                cx,
            ));
        }
        if let Some(host) = &status.host {
            services = services.child(property(
                "This Mac",
                div().child(format!("{} · {} CPUs · {}", host.operating_system, host.cpus, host.architecture)),
                cx,
            ));
        }
        if let Some(paths) = &status.paths {
            let root = paths.app_root.clone();
            services = services.child(property(
                "Data folder",
                div()
                    .id("reveal-root")
                    .flex()
                    .flex_col()
                    .child(div().font_family(MONO).text_xs().child(root.clone()))
                    .child(div().text_xs().text_color(t.accent).cursor_pointer().child("Show in Finder"))
                    .on_click(move |_, _, cx| cx.reveal_path(std::path::Path::new(&root))),
                cx,
            ));
        }
        services = services.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .pt_3()
                .child(if running {
                    button("s-stop", "Stop services")
                        .on_click(cx.listener(|this, _, window, cx| this.stop_services(window, cx)))
                        .into_any_element()
                } else {
                    button("s-start", "Start services")
                        .primary()
                        .on_click(cx.listener(|this, _, window, cx| this.start_services(window, cx)))
                        .into_any_element()
                })
                .child(button("s-restart", "Restart").on_click(cx.listener(|this, _, _, cx| {
                    this.store.update(cx, |s, cx| s.restart_services(cx))
                })))
                .child(button("s-start-opts", "Start with options…").ghost().on_click(cx.listener(
                    |this, _, window, cx| this.open_path(&["system", "start"], &[], window, cx),
                )))
                .child(button("s-stop-opts", "Stop with options…").ghost().on_click(cx.listener(
                    |this, _, window, cx| this.open_path(&["system", "stop"], &[], window, cx),
                ))),
        );
        let services_card = card(cx).child(card_header("Services", cx)).child(services);

        // Disk usage
        let mut disk_body = div().p_4().flex().flex_col().gap_3();
        match disk {
            Some(d) => {
                let [blue, orange, aqua] = t.series;
                disk_body = disk_body.child(segmented_bar(
                    &[
                        ("Images", d.images.size_in_bytes, blue),
                        ("Containers", d.containers.size_in_bytes, orange),
                        ("Volumes", d.volumes.size_in_bytes, aqua),
                    ],
                    cx,
                ));
                let reclaimable = d.images.reclaimable + d.containers.reclaimable + d.volumes.reclaimable;
                for (label, usage, path) in [
                    ("Images", &d.images, &["image", "prune"][..]),
                    ("Containers", &d.containers, &["prune"][..]),
                    ("Volumes", &d.volumes, &["volume", "prune"][..]),
                ] {
                    let path: Vec<&'static str> = path.to_vec();
                    disk_body = disk_body.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(div().w(px(100.)).text_sm().font_weight(FontWeight::MEDIUM).child(label))
                            .child(
                                div()
                                    .flex_1()
                                    .text_sm()
                                    .text_color(t.text_muted)
                                    .child(format!(
                                        "{} · {} of {} in use · {} reclaimable",
                                        format_bytes(usage.size_in_bytes),
                                        usage.active,
                                        usage.total,
                                        format_bytes(usage.reclaimable)
                                    )),
                            )
                            .child(
                                button(SharedString::from(format!("clean-{label}")), "Clean up…")
                                    .small()
                                    .disabled(usage.reclaimable == 0 && usage.total == usage.active)
                                    .on_click(cx.listener(move |this, _, window, cx| this.open_path(&path, &[], window, cx))),
                            ),
                    );
                }
                disk_body = disk_body.child(div().text_xs().text_color(t.text_muted).child(format!(
                    "{} could be freed by removing unused items.",
                    format_bytes(reclaimable)
                )));
            }
            None => {
                disk_body = disk_body.child(match disk_error {
                    Some(e) => div().text_sm().text_color(t.text_muted).child(e).into_any_element(),
                    None => crate::ui::progress::loading_panel("disk-loading", "Measuring disk usage…", cx),
                });
            }
        }
        let _ = SystemDf::default();
        let disk_card = card(cx).child(card_header("Disk usage", cx)).child(disk_body);

        // Usage over time, all containers together
        let now = std::time::Instant::now();
        let totals = self.store.read(cx).totals.clone();
        let total_points = |f: fn(&crate::store::TotalSample) -> f64| -> Vec<(f32, f64)> {
            totals.iter().map(|s| ((now - s.at).as_secs_f32(), f(s))).collect()
        };
        let host_cpus = status.host.as_ref().map(|h| h.cpus);
        let [blue, _, _] = t.series;
        let cpu_chart = self.line_chart(
            ChartSpec {
                id: "total-cpu".into(),
                title: "CPU",
                subtitle: Some(match host_cpus {
                    Some(n) => format!("all containers, as a share of this Mac's {n} CPUs"),
                    None => "all containers, as a share of this Mac's CPUs".into(),
                }),
                series: vec![ChartSeries { name: "CPU", color: blue, points: total_points(|s| s.cpu) }],
                y_max: Some(100.0),
                format: charts::percent,
                height: 96.0,
            },
            cx,
        );
        let memory_chart = self.line_chart(
            ChartSpec {
                id: "total-memory".into(),
                title: "Memory",
                subtitle: Some("all containers".into()),
                series: vec![ChartSeries {
                    name: "Memory",
                    color: blue,
                    points: total_points(|s| s.memory as f64),
                }],
                y_max: None,
                format: charts::bytes,
                height: 96.0,
            },
            cx,
        );
        let usage_card = card(cx)
            .child(card_header("Usage over time", cx).child(div().flex_1()).child(self.chart_window_picker(cx)))
            .child(div().p_4().flex().flex_col().gap_6().child(cpu_chart).child(memory_chart));

        // Local DNS
        let dns_card = card(cx)
            .child(
                card_header("Local domains", cx).child(div().flex_1()).child(
                    button("dns-add", "Add domain…")
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| this.open_path(&["system", "dns", "create"], &[], window, cx))),
                ),
            )
            .child(
                div()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_xs().text_color(t.text_muted).child(
                        "Reach containers by name, like web.test, from your Mac. Adding or removing a domain asks for your password.",
                    ))
                    .when_some(dns_error.filter(|_| dns.is_empty()), |d, e| d.child(div().text_xs().text_color(t.danger).child(e)))
                    .when(dns.is_empty(), |d| d.child(div().text_sm().text_color(t.text_muted).child("No local domains.")))
                    .children(dns.iter().map(|domain| {
                        let d2 = domain.clone();
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .py_1()
                            .child(div().flex_1().text_sm().child(format!(".{domain}")))
                            .child(icon_button(SharedString::from(format!("dns-del-{}", domain.clone())), "✕").tooltip("Remove").on_click(
                                cx.listener(move |this, _, window, cx| {
                                    this.open_path(&["system", "dns", "delete"], &[("domain", FieldValue::Text(d2.clone()))], window, cx)
                                }),
                            ))
                    })),
            );

        // Kernel & properties
        let mut props_body = div().p_4().flex().flex_col();
        if let Some(value) = &properties {
            for (key, v) in flatten(value) {
                props_body = props_body.child(property(key, div().font_family(MONO).text_xs().child(v), cx));
            }
        } else {
            props_body = props_body.child(crate::ui::progress::loading_panel("props-loading", "Loading configuration…", cx));
        }
        let props_card = card(cx)
            .child(
                card_header("Configuration", cx).child(div().flex_1()).child(
                    button("kernel-set", "Change kernel…")
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| this.open_path(&["system", "kernel", "set"], &[], window, cx))),
                ),
            )
            .child(props_body);

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .id("system")
                    .flex_1()
                    .overflow_y_scroll()
                    .p_6()
                    // Cards flow into as many columns as fit (one, two or three),
                    // each at least ~380 px wide, sharing the space evenly.
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_start()
                            .gap_4()
                            .children([services_card, usage_card, disk_card, dns_card, props_card].into_iter().map(|card| {
                                div().flex_grow(1.).flex_shrink(1.).flex_basis(px(420.)).min_w(px(380.)).child(card)
                            })),
                    ),
            )
            .into_any_element()
    }

    pub fn render_settings(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let settings = self.store.read(cx).settings.clone();
        // Text wraps in the left column; the switch keeps its place on the right.
        let row = |id: &'static str,
                   title: &str,
                   detail: &str,
                   on: bool,
                   enabled: bool,
                   cx: &mut Context<Self>,
                   set: fn(&mut crate::settings::Settings, bool)| {
            div()
                .flex()
                .items_start()
                .gap_6()
                .py_3()
                .border_b_1()
                .border_color(t.border)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .when(!enabled, |d| d.opacity(0.55))
                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(title.to_owned()))
                        .child(div().text_xs().text_color(t.text_muted).child(detail.to_owned())),
                )
                .child(
                    div().flex_shrink_0().pt_0p5().child(
                        switch(id, on)
                            .disabled(!enabled)
                            .on_toggle(cx.listener(move |this, on: &bool, _, cx| {
                                let on = *on;
                                this.store.update(cx, |s, cx| s.update_settings(|st| set(st, on), cx));
                            })),
                    ),
                )
        };

        let intervals: [(u64, &str); 5] = [(0, "Off"), (2, "2 s"), (5, "5 s"), (15, "15 s"), (60, "1 min")];
        let current = settings.refresh_seconds;
        let program = self.store.read(cx).cli.resolved_program().map(|p| p.display().to_string());

        let body = div()
            .max_w(px(640.))
            .flex()
            .flex_col()
            .child(row(
                "stop-on-quit",
                "Stop container services when quitting",
                "Shuts down all containers and the background services when you quit Containerize. \
                 Turn this off to keep them running after the app closes.",
                settings.stop_services_on_quit,
                true,
                cx,
                |s, on| s.stop_services_on_quit = on,
            ))
            .child(row(
                "restart-containers",
                "Start containers again next time",
                if settings.stop_services_on_quit {
                    "The containers running when you quit start again the next time you open Containerize. \
                     Containers you stopped yourself stay stopped."
                } else {
                    "Only applies when quitting stops the services. With that off, your containers keep running anyway."
                },
                settings.restart_containers,
                settings.stop_services_on_quit,
                cx,
                |s, on| s.restart_containers = on,
            ))
            .child(row(
                "confirm",
                "Ask before deleting",
                "Confirm before deleting, cleaning up, killing, or stopping services.",
                settings.confirm_destructive,
                true,
                cx,
                |s, on| s.confirm_destructive = on,
            ))
            .child(row(
                "check-updates",
                "Check for updates",
                "Looks for new releases of the container tool every few hours (asks GitHub; nothing about you is sent).",
                settings.check_for_updates,
                true,
                cx,
                |s, on| s.check_for_updates = on,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_6()
                    .py_3()
                    .border_b_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child("Appearance"))
                            .child(div().text_xs().text_color(t.text_muted).child("Follow the system, or always use light or dark.")),
                    )
                    .child(div().flex_shrink_0().flex().gap_1().children(
                        [(Appearance::System, "System"), (Appearance::Light, "Light"), (Appearance::Dark, "Dark")].into_iter().map(
                            |(value, label)| {
                                let b = button(SharedString::from(format!("appearance-{label}")), label).small();
                                let b = if settings.appearance == value { b.primary() } else { b };
                                b.on_click(cx.listener(move |this, _, _, cx| {
                                    this.store.update(cx, |s, cx| s.update_settings(|st| st.appearance = value, cx))
                                }))
                            },
                        ),
                    )),
            )
            .child(row(
                "debug",
                "Debug output",
                "Adds --debug to every command, for troubleshooting.",
                settings.debug,
                true,
                cx,
                |s, on| s.debug = on,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_6()
                    .py_3()
                    .border_b_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child("Refresh automatically"))
                            .child(div().text_xs().text_color(t.text_muted).child("How often lists update on their own.")),
                    )
                    .child(div().flex().gap_1().children(intervals.into_iter().map(|(secs, label)| {
                        let b = button(SharedString::from(format!("refresh-{secs}")), label).small();
                        let b = if secs == current { b.primary() } else { b };
                        b.on_click(cx.listener(move |this, _, _, cx| {
                            this.store.update(cx, |s, cx| s.update_settings(|st| st.refresh_seconds = secs, cx))
                        }))
                    }))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .py_3()
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).child("Container tool"))
                    .child(div().text_xs().text_color(t.text_muted).child(match program {
                        Some(p) => format!("Using {p}"),
                        None => "Not found on your PATH.".into(),
                    }))
                    .child(
                        div().flex().gap_2().pt_1().child(
                            button("redetect", "Check again")
                                .small()
                                .on_click(cx.listener(|this, _, _, cx| this.store.update(cx, |s, cx| s.boot(cx)))),
                        ),
                    ),
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.page_header("Settings", None, vec![], cx))
            .child(div().id("settings").flex_1().overflow_y_scroll().px_6().py_2().child(div().w_full().max_w(px(760.)).mx_auto().child(body)))
            .into_any_element()
    }
}

/// `{"a": {"b": 1}}` → `[("a.b", "1")]`.
fn flatten(value: &serde_json::Value) -> Vec<(String, String)> {
    fn walk(prefix: &str, value: &serde_json::Value, out: &mut Vec<(String, String)>) {
        match value {
            serde_json::Value::Object(map) => {
                for (k, v) in map {
                    let key = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                    walk(&key, v, out);
                }
            }
            serde_json::Value::String(s) => out.push((prefix.to_owned(), s.clone())),
            other => out.push((prefix.to_owned(), other.to_string())),
        }
    }
    let mut out = Vec::new();
    walk("", value, &mut out);
    out
}
