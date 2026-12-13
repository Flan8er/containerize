//! Networks, Volumes, Registries, Machines and the image builder.

use container_cli::form::FieldValue;
use container_cli::image::{BuilderStop};
use container_cli::machine::{MachineDelete, MachineRun, MachineSetDefault, MachineStop};
use container_cli::network::{NetworkDelete, RegistryLogout, VolumeDelete};
use container_cli::output::format_bytes;
use gpui::{AnyElement, Context, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::catalog::Kind;
use crate::theme::{MONO, theme};
use crate::ui::{Tone, badge, button, card, card_header, dot, empty_state, icon_button, list_row, property, section_label};
use crate::views::util::relative_time;
use crate::views::workspace::{DetailTab, Workspace};

fn list(items: &[&str]) -> FieldValue {
    FieldValue::List(items.iter().map(|s| (*s).to_owned()).collect())
}

impl Workspace {
    /// A list page with an optional detail panel on the right.
    fn list_page(
        &self,
        header: AnyElement,
        body: AnyElement,
        detail: Option<AnyElement>,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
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
                    .child(div().id("list").flex_1().min_w_0().flex().flex_col().overflow_y_scroll().child(body))
                    .children(detail),
            )
            .into_any_element()
    }

    fn detail_with_tabs(
        &mut self,
        title: String,
        subtitle: Option<String>,
        actions: AnyElement,
        overview: AnyElement,
        raw: &serde_json::Value,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = theme(cx);
        let tab = if self.detail_tab == DetailTab::Logs { DetailTab::Overview } else { self.detail_tab };
        let content = match tab {
            DetailTab::Inspect => self.json_view(raw, cx),
            _ => overview,
        };
        let panel = div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .px_4()
                    .pt_4()
                    .flex()
                    .flex_col()
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(t.text).child(title))
                    .when_some(subtitle, |d, s| d.child(div().text_xs().text_color(t.text_muted).child(s))),
            )
            .child(div().px_4().py_3().flex().flex_wrap().gap_1p5().child(actions))
            .child(self.detail_tabs(&[DetailTab::Overview, DetailTab::Inspect], cx))
            .child(div().id("detail-body").flex_1().min_h_0().overflow_y_scroll().child(content))
            .into_any_element();
        self.detail_panel(panel, cx)
    }

    // -----------------------------------------------------------------

    pub fn render_networks(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let store = self.store.read(cx);
        let all = store.networks.data.clone();
        let containers = store.containers.data.clone();
        let (error, loaded) = (store.networks.error.clone(), store.networks.loaded);
        let query = self.search_text(cx);
        let selected_id = self.selected.get(&self.page).cloned();

        let header = self.page_header(
            "Networks",
            Some("Networks connect containers to each other and to your Mac.".into()),
            vec![
                self.search_box(cx),
                button("prune-networks", "Clean up…")
                    .tooltip("Remove networks no container uses")
                    .on_click(cx.listener(|this, _, window, cx| this.open_path(&["network", "prune"], &[], window, cx)))
                    .into_any_element(),
                button("create-network", "Create network")
                    .primary()
                    .icon("+")
                    .on_click(cx.listener(|this, _, window, cx| this.open_path(&["network", "create"], &[], window, cx)))
                    .into_any_element(),
            ],
            cx,
        );

        let body = if let Some(error) = error.filter(|_| all.is_empty()) {
            self.load_error(&error, &[Kind::Networks], cx)
        } else if !loaded {
            crate::ui::progress::loading_panel("networks-loading", "Loading networks…", cx)
        } else if all.is_empty() {
            empty_state("⇄", "No networks", "Create a network to let containers talk to each other by name.", None, cx)
                .into_any_element()
        } else {
            div()
                .children(
                    all.iter()
                        .filter(|n| query.is_empty() || n.id.to_lowercase().contains(&query))
                        .map(|n| {
                            let id = n.id.clone();
                            let subnet = n
                                .status
                                .as_ref()
                                .and_then(|s| s.ipv4_subnet.clone())
                                .or_else(|| n.configuration.ipv4_subnet.clone())
                                .unwrap_or_default();
                            let attached = containers
                                .iter()
                                .filter(|c| c.configuration.networks.iter().any(|a| a.network == id))
                                .count();
                            let (sel, del) = (id.clone(), id.clone());
                            list_row(SharedString::from(format!("network-{}", id.clone())), selected_id.as_deref() == Some(id.as_str()), cx)
                                .on_click(cx.listener(move |this, _, _, cx| this.select(sel.clone(), cx)))
                                .child(div().text_color(t.text_muted).child("⇄"))
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(id.clone()))
                                        .child(div().text_xs().text_color(t.text_muted).child(format!(
                                            "{} · {}",
                                            if n.configuration.mode == "hostOnly" { "Host only" } else { "NAT" },
                                            if subnet.is_empty() { "automatic subnet".to_owned() } else { subnet }
                                        ))),
                                )
                                .child(div().text_xs().text_color(t.text_muted).child(format!(
                                    "{attached} container{}",
                                    if attached == 1 { "" } else { "s" }
                                )))
                                .child(
                                    icon_button(SharedString::from(format!("delete-network-{}", id.clone())), "✕")
                                        .tooltip("Delete")
                                        .disabled(id == "default")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let cmd = NetworkDelete { names: vec![del.clone().into()], ..Default::default() };
                                            this.run_now(
                                                format!("Delete network {del}"),
                                                cmd,
                                                Some((format!("Delete network “{del}”?"), "Containers using it lose this connection.".into(), "Delete")),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                        }),
                )
                .into_any_element()
        };

        let detail = selected_id.and_then(|id| all.iter().find(|n| n.id == id).cloned()).map(|n| {
            let id = n.id.clone();
            let cfg = &n.configuration;
            let status = n.status.clone().unwrap_or_default();
            let attached: Vec<String> = containers
                .iter()
                .filter(|c| c.configuration.networks.iter().any(|a| a.network == id))
                .map(|c| c.id.clone())
                .collect();
            let mut overview = div()
                .flex()
                .flex_col()
                .gap_4()
                .p_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(section_label("Details", cx))
                        .child(property("Mode", div().child(if cfg.mode == "hostOnly" { "Host only" } else { "NAT" }), cx))
                        .child(property("IPv4 subnet", div().child(status.ipv4_subnet.or(cfg.ipv4_subnet.clone()).unwrap_or("—".into())), cx))
                        .child(property("Gateway", div().child(status.ipv4_gateway.unwrap_or("—".into())), cx))
                        .child(property("IPv6 subnet", div().child(status.ipv6_subnet.or(cfg.ipv6_subnet.clone()).unwrap_or("—".into())), cx))
                        .child(property("Plugin", div().text_xs().child(cfg.plugin.clone()), cx))
                        .child(property("Created", div().child(cfg.creation_date.as_deref().map(relative_time).unwrap_or("—".into())), cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(section_label("Containers", cx))
                        .when(attached.is_empty(), |d| d.child(div().py_1().text_sm().text_color(t.text_muted).child("None")))
                        .children(attached.iter().map(|c| div().py_1().text_sm().child(c.clone()))),
                );
            for (title, map) in [("Labels", &cfg.labels), ("Options", &cfg.options)] {
                if !map.is_empty() {
                    overview = overview.child(
                        div()
                            .flex()
                            .flex_col()
                            .child(section_label(title, cx))
                            .children(map.iter().map(|(k, v)| property(k.clone(), div().text_xs().child(v.clone()), cx))),
                    );
                }
            }
            let del = id.clone();
            let actions = button("n-delete", "Delete…")
                .small()
                .danger()
                .disabled(id == "default")
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_path(&["network", "delete"], &[("names", list(&[&del]))], window, cx)
                }))
                .into_any_element();
            self.detail_with_tabs(id, None, actions, overview.into_any_element(), &n.raw, cx)
        });

        self.list_page(header, body, detail, cx)
    }

    // -----------------------------------------------------------------

    pub fn render_volumes(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let store = self.store.read(cx);
        let all = store.volumes.data.clone();
        let containers = store.containers.data.clone();
        let (error, loaded) = (store.volumes.error.clone(), store.volumes.loaded);
        let query = self.search_text(cx);
        let selected_id = self.selected.get(&self.page).cloned();
        let usage = store.volume_usage.clone();
        let show_size = self.layout.list_width(selected_id.is_some()) >= 560.0;
        let users = |name: &str| -> Vec<String> {
            containers
                .iter()
                .filter(|c| c.configuration.mounts.iter().any(|m| m["type"]["volume"]["name"].as_str() == Some(name)))
                .map(|c| c.id.clone())
                .collect()
        };

        let header = self.page_header(
            "Volumes",
            Some("Volumes keep data safe when containers are deleted.".into()),
            vec![
                self.search_box(cx),
                button("prune-volumes", "Clean up…")
                    .tooltip("Remove volumes no container uses")
                    .on_click(cx.listener(|this, _, window, cx| this.open_path(&["volume", "prune"], &[], window, cx)))
                    .into_any_element(),
                button("create-volume", "Create volume")
                    .primary()
                    .icon("+")
                    .on_click(cx.listener(|this, _, window, cx| this.open_path(&["volume", "create"], &[], window, cx)))
                    .into_any_element(),
            ],
            cx,
        );

        let body = if let Some(error) = error.filter(|_| all.is_empty()) {
            self.load_error(&error, &[Kind::Volumes], cx)
        } else if !loaded {
            crate::ui::progress::loading_panel("volumes-loading", "Loading volumes…", cx)
        } else if all.is_empty() {
            empty_state(
                "▤",
                "No volumes",
                "Create a volume, then attach it to a container (e.g. my-volume:/data) to keep its data.",
                None,
                cx,
            )
            .into_any_element()
        } else {
            div()
                .children(
                    all.iter()
                        .filter(|v| query.is_empty() || v.id.to_lowercase().contains(&query))
                        .map(|v| {
                            let id = v.id.clone();
                            let used_by = users(&id);
                            let (sel, del) = (id.clone(), id.clone());
                            let in_use = !used_by.is_empty();
                            list_row(SharedString::from(format!("volume-{}", id.clone())), selected_id.as_deref() == Some(id.as_str()), cx)
                                .on_click(cx.listener(move |this, _, _, cx| this.select(sel.clone(), cx)))
                                .child(div().text_color(t.text_muted).child("▤"))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).truncate().child(id.clone()))
                                        .child(div().text_xs().text_color(t.text_muted).child(format!(
                                            "{} · {}",
                                            v.configuration.format,
                                            v.configuration.creation_date.as_deref().map(relative_time).unwrap_or_default()
                                        ))),
                                )
                                .when(v.is_anonymous(), |d| d.child(badge("anonymous", Tone::Neutral, cx)))
                                .when(in_use, |d| d.child(badge("in use", Tone::Accent, cx)))
                                .when(show_size, |d| d.child(
                                    div()
                                        .w(px(150.))
                                        .flex()
                                        .flex_col()
                                        .items_end()
                                        .child(div().text_sm().text_color(t.text).child(
                                            usage.get(&id).map(|b| format!("{} used", format_bytes(*b))).unwrap_or("—".into()),
                                        ))
                                        .when_some(v.configuration.size_in_bytes, |d, max| {
                                            d.child(div().text_xs().text_color(t.text_faint).child(format!("of {} max", format_bytes(max))))
                                        }),
                                ))
                                .child(
                                    icon_button(SharedString::from(format!("delete-volume-{}", id.clone())), "✕")
                                        .tooltip("Delete")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let cmd = VolumeDelete { names: vec![del.clone().into()], ..Default::default() };
                                            this.run_now(
                                                format!("Delete volume {del}"),
                                                cmd,
                                                Some((format!("Delete volume “{del}”?"), "Everything stored in it is erased. This can't be undone.".into(), "Delete")),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                        }),
                )
                .into_any_element()
        };

        let detail = selected_id.and_then(|id| all.iter().find(|v| v.id == id).cloned()).map(|v| {
            let cfg = &v.configuration;
            let used_by = users(&v.id);
            let source = cfg.source.clone();
            let mut overview = div()
                .flex()
                .flex_col()
                .gap_4()
                .p_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(section_label("Details", cx))
                        .child(property(
                            "Used on disk",
                            div().child(usage.get(&v.id).map(|b| format_bytes(*b)).unwrap_or("—".into())),
                            cx,
                        ))
                        .child(property(
                            "Maximum size",
                            div()
                                .flex()
                                .flex_col()
                                .child(cfg.size_in_bytes.map(format_bytes).unwrap_or("—".into()))
                                .child(div().text_xs().text_color(t.text_muted).child(
                                    "The volume can grow to this. Space is only used as data is written.",
                                )),
                            cx,
                        ))
                        .child(property("Format", div().child(cfg.format.clone()), cx))
                        .child(property("Driver", div().child(cfg.driver.clone()), cx))
                        .child(property("Created", div().child(cfg.creation_date.as_deref().map(relative_time).unwrap_or("—".into())), cx))
                        .child(property(
                            "Stored at",
                            div()
                                .id("reveal-volume")
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(div().font_family(MONO).text_xs().child(source.clone()))
                                .child(div().text_xs().text_color(t.accent).cursor_pointer().child("Show in Finder"))
                                .on_click(move |_, _, cx| cx.reveal_path(std::path::Path::new(&source))),
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(section_label("Used by", cx))
                        .when(used_by.is_empty(), |d| d.child(div().py_1().text_sm().text_color(t.text_muted).child("No containers")))
                        .children(used_by.iter().map(|c| div().py_1().text_sm().child(c.clone()))),
                );
            for (title, map) in [("Labels", &cfg.labels), ("Options", &cfg.options)] {
                if !map.is_empty() {
                    overview = overview.child(
                        div()
                            .flex()
                            .flex_col()
                            .child(section_label(title, cx))
                            .children(map.iter().map(|(k, val)| property(k.clone(), div().text_xs().child(val.clone()), cx))),
                    );
                }
            }
            let del = v.id.clone();
            let actions = button("v-delete", "Delete…")
                .small()
                .danger()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_path(&["volume", "delete"], &[("names", list(&[&del]))], window, cx)
                }))
                .into_any_element();
            self.detail_with_tabs(v.id.clone(), None, actions, overview.into_any_element(), &v.raw, cx)
        });

        self.list_page(header, body, detail, cx)
    }

    // -----------------------------------------------------------------

    pub fn render_registries(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let store = self.store.read(cx);
        let all = store.registries.data.clone();
        let (error, loaded) = (store.registries.error.clone(), store.registries.loaded);

        let header = self.page_header(
            "Registries",
            Some("Sign in to pull private images and push your own.".into()),
            vec![button("login", "Sign in")
                .primary()
                .icon("+")
                .on_click(cx.listener(|this, _, window, cx| this.open_path(&["registry", "login"], &[], window, cx)))
                .into_any_element()],
            cx,
        );
        let body = if let Some(error) = error.filter(|_| all.is_empty()) {
            self.load_error(&error, &[Kind::Registries], cx)
        } else if !loaded {
            crate::ui::progress::loading_panel("registries-loading", "Loading sign-ins…", cx)
        } else if all.is_empty() {
            empty_state(
                "☁",
                "Not signed in anywhere",
                "Public images (like those on Docker Hub) work without signing in. Sign in to a registry such as ghcr.io to use private images or push your own.",
                None,
                cx,
            )
            .into_any_element()
        } else {
            div()
                .children(all.iter().map(|r| {
                    let host = if r.name.is_empty() { r.id.clone() } else { r.name.clone() };
                    let out = host.clone();
                    list_row(SharedString::from(format!("registry-{}", host.clone())), false, cx)
                        .child(div().text_color(t.text_muted).child("☁"))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(host.clone()))
                                .child(div().text_xs().text_color(t.text_muted).child(format!("Signed in as {}", r.username))),
                        )
                        .child(div().text_xs().text_color(t.text_muted).child(
                            r.modification_date.as_deref().map(relative_time).unwrap_or_default(),
                        ))
                        .child(button(SharedString::from(format!("logout-{}", host)), "Sign out").small().on_click(cx.listener(
                            move |this, _, window, cx| {
                                let cmd = RegistryLogout { server: out.clone().into() };
                                this.run_now(
                                    format!("Sign out of {out}"),
                                    cmd,
                                    Some((format!("Sign out of {out}?"), "Your saved login is removed from this Mac.".into(), "Sign out")),
                                    window,
                                    cx,
                                );
                            },
                        )))
                }))
                .into_any_element()
        };
        self.list_page(header, body, None, cx)
    }

    // -----------------------------------------------------------------

    pub fn render_machines(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let store = self.store.read(cx);
        let supported = store.supports(&["machine", "list"]);
        let all = store.machines.data.clone();
        let (error, loaded) = (store.machines.error.clone(), store.machines.loaded);

        let header = self.page_header(
            "Machines",
            Some("A machine is a full Linux VM that shares your home folder — for development work.".into()),
            vec![button("create-machine", "Create machine")
                .primary()
                .icon("+")
                .disabled(!supported)
                .on_click(cx.listener(|this, _, window, cx| this.open_path(&["machine", "create"], &[], window, cx)))
                .into_any_element()],
            cx,
        );
        let body = if !supported {
            empty_state(
                "▭",
                "Machines need a newer container tool",
                error.unwrap_or_else(|| "Update the container tool to use machines.".into()),
                None,
                cx,
            )
            .into_any_element()
        } else if let Some(error) = error.filter(|_| all.is_empty()) {
            self.load_error(&error, &[Kind::Machines], cx)
        } else if !loaded {
            crate::ui::progress::loading_panel("machines-loading", "Loading machines…", cx)
        } else if all.is_empty() {
            empty_state(
                "▭",
                "No machines",
                "Create a machine from a Linux image (e.g. ubuntu:latest) to get a full Linux environment with your home folder mounted.",
                None,
                cx,
            )
            .into_any_element()
        } else {
            div()
                .children(all.iter().map(|m| {
                    let id = m.id.clone();
                    let running = m.status == "running";
                    let ids = [id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone()];
                    let [shell, settings, logs, default, stop, del] = ids;
                    list_row(SharedString::from(format!("machine-{}", id.clone())), false, cx)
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
                                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(id.clone()))
                                        .when(m.default, |d| d.child(badge("default", Tone::Accent, cx))),
                                )
                                .child(div().text_xs().text_color(t.text_muted).child(format!(
                                    "{} · {} CPUs · {}{}",
                                    m.status,
                                    m.cpus,
                                    format_bytes(m.memory),
                                    m.ip_address.as_ref().map(|ip| format!(" · {ip}")).unwrap_or_default()
                                ))),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .justify_end()
                                .gap_1()
                                .child(button(SharedString::from(format!("m-shell-{}", id.clone())), "Open shell").small().primary().on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        let cmd = MachineRun { name: Some(shell.clone().into()), ..Default::default() };
                                        this.run_in_terminal(&format!("Shell in {shell}"), cmd, cx);
                                    },
                                )))
                                .child(button(SharedString::from(format!("m-settings-{}", id.clone())), "Settings…").small().on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.open_path(&["machine", "set"], &[("name", FieldValue::Text(settings.clone()))], window, cx)
                                    },
                                )))
                                .child(button(SharedString::from(format!("m-logs-{}", id.clone())), "Logs").small().on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.open_path(&["machine", "logs"], &[("id", FieldValue::Text(logs.clone()))], window, cx)
                                    },
                                )))
                                .when(!m.default, |d| {
                                    d.child(button(SharedString::from(format!("m-default-{}", id.clone())), "Make default").small().ghost().on_click(
                                        cx.listener(move |this, _, window, cx| {
                                            let cmd = MachineSetDefault { id: default.clone().into() };
                                            this.run_now(format!("Make {default} the default"), cmd, None, window, cx);
                                        }),
                                    ))
                                })
                                .when(running, |d| {
                                    d.child(icon_button(SharedString::from(format!("m-stop-{}", id.clone())), "■").tooltip("Stop").on_click(
                                        cx.listener(move |this, _, window, cx| {
                                            let cmd = MachineStop { id: Some(stop.clone().into()), ..Default::default() };
                                            this.run_now(format!("Stop {stop}"), cmd, None, window, cx);
                                        }),
                                    ))
                                })
                                .child(icon_button(SharedString::from(format!("m-delete-{}", id.clone())), "✕").tooltip("Delete").on_click(
                                    cx.listener(move |this, _, window, cx| {
                                        let cmd = MachineDelete { id: del.clone().into(), ..Default::default() };
                                        this.run_now(
                                            format!("Delete {del}"),
                                            cmd,
                                            Some((format!("Delete machine “{del}”?"), "The VM and its disk are removed. Your home folder isn't touched.".into(), "Delete")),
                                            window,
                                            cx,
                                        );
                                    }),
                                )),
                        )
                }))
                .into_any_element()
        };
        self.list_page(header, body, None, cx)
    }

    // -----------------------------------------------------------------

    pub fn render_builder(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let store = self.store.read(cx);
        let builder = store.builder.data.first().cloned();
        let error = store.builder.error.clone();
        let running = builder.as_ref().is_some_and(|b| b.is_running());

        let header = self.page_header(
            "Image builder",
            Some("Builds images from a Dockerfile. It runs as its own small container while in use.".into()),
            vec![button("build", "Build an image")
                .primary()
                .icon("⚒")
                .on_click(cx.listener(|this, _, window, cx| this.open_path(&["build"], &[], window, cx)))
                .into_any_element()],
            cx,
        );

        // A build or builder command in progress: show it here, where it matters.
        let builder_job = store
            .active_jobs()
            .find(|j| matches!(j.command.path().first().copied(), Some("builder" | "build")))
            .map(|j| (j.id, j.title.clone(), j.duration(), j.last_line(), j.quiet_for(), j.cancelling));
        let progress = builder_job.map(|(id, title, took, last, quiet, cancelling)| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_md()
                .bg(t.accent_soft)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().text_sm().font_weight(FontWeight::MEDIUM).child(format!("{title}…")))
                        .child(div().text_xs().text_color(t.text_muted).child(crate::ui::progress::elapsed(took)))
                        .child(
                            button("builder-cancel", if cancelling { "Cancelling…" } else { "Cancel" })
                                .small()
                                .disabled(cancelling)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.store.update(cx, |s, cx| {
                                        s.cancel_job(id);
                                        cx.notify();
                                    })
                                })),
                        ),
                )
                .child(crate::ui::progress::activity_bar("builder-bar", cx))
                .when_some(last, |d, l| {
                    d.child(div().font_family(MONO).text_xs().text_color(t.text_muted).truncate().child(l))
                })
                .when_some(quiet, |d, q| d.child(crate::ui::progress::stall_note(q, cx)))
        });
        let status_card = card(cx)
            .child(card_header("Status", cx))
            .child(
                div()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(dot(if running { t.success } else { t.text_faint }))
                            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(match &builder {
                                Some(b) => format!("Builder is {}", b.status.state),
                                None => "Builder isn't running".into(),
                            })),
                    )
                    .when_some(builder.clone(), |d, b| {
                        d.child(property(
                            "Resources",
                            div().child(format!(
                                "{} CPUs · {}",
                                b.configuration.resources.cpus,
                                format_bytes(b.configuration.resources.memory_in_bytes)
                            )),
                            cx,
                        ))
                        .child(property("Image", div().text_xs().child(b.configuration.image.reference.clone()), cx))
                    })
                    .children(progress)
                    .when_some(error, |d, e| d.child(div().text_xs().text_color(t.danger).child(e)))
                    .child(div().text_xs().text_color(t.text_muted).child(
                        "Building starts the builder automatically. Start it yourself to give it more CPUs or memory.",
                    ))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(button("b-start", if running { "Restart with options…" } else { "Start…" }).on_click(
                                cx.listener(|this, _, window, cx| this.open_path(&["builder", "start"], &[], window, cx)),
                            ))
                            .when(running, |d| {
                                d.child(button("b-stop", "Stop").on_click(cx.listener(|this, _, window, cx| {
                                    this.run_now("Stop the image builder", BuilderStop::default(), None, window, cx)
                                })))
                            })
                            .child(button("b-delete", "Delete…").danger().on_click(cx.listener(|this, _, window, cx| {
                                this.open_path(&["builder", "delete"], &[], window, cx)
                            }))),
                    ),
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(div().id("builder").flex_1().overflow_y_scroll().p_6().child(div().w_full().max_w(px(760.)).mx_auto().child(status_card)))
            .into_any_element()
    }
}
