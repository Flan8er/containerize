//! The Activity page (every command the app has run) and All commands.

use container_cli::form::FromPath;
use container_cli::Command;
use gpui::{AnyElement, ClipboardItem, Context, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::catalog;
use crate::jobs::{JobStatus, Launch};
use crate::theme::{MONO, theme};
use crate::ui::{Tone, badge, button, dot, empty_state};
use crate::views::util::duration;
use crate::views::workspace::Workspace;

impl Workspace {
    pub fn render_activity(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let store = self.store.read(cx);
        let jobs: Vec<_> = store
            .jobs
            .iter()
            .filter(|j| !j.quiet)
            .rev()
            .map(|j| {
                (
                    j.id,
                    j.title.clone(),
                    j.command_line.clone(),
                    j.status.clone(),
                    j.duration(),
                    j.launch,
                    j.lines(),
                    j.command.clone(),
                    (j.quiet_for(), j.cancelling, j.last_line()),
                )
            })
            .collect();
        let any_finished = jobs.iter().any(|j| !j.3.is_running());

        let header = self.page_header(
            "Activity",
            Some("Everything Containerize has run, with its output.".into()),
            vec![button("clear", "Clear finished")
                .disabled(!any_finished)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.expanded_jobs.clear();
                    this.store.update(cx, |s, cx| s.clear_finished_jobs(cx))
                }))
                .into_any_element()],
            cx,
        );

        let body = if jobs.is_empty() {
            empty_state(
                "≡",
                "Nothing yet",
                "Commands you run appear here with their output, so you can see exactly what happened.",
                None,
                cx,
            )
            .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .children(jobs.into_iter().map(|(id, title, line, status, took, launch, lines, cmd, (quiet, cancelling, last))| {
                    let expanded = self.expanded_jobs.contains(&id);
                    let (color, label, tone) = match &status {
                        JobStatus::Running => (t.accent, "Running".to_owned(), Tone::Accent),
                        JobStatus::Succeeded => (t.success, "Done".to_owned(), Tone::Success),
                        JobStatus::Failed(_) => (t.danger, "Failed".to_owned(), Tone::Danger),
                        JobStatus::Cancelled => (t.text_faint, "Cancelled".to_owned(), Tone::Neutral),
                    };
                    let copy = line.clone();
                    let rerun = cmd.clone();
                    div()
                        .flex()
                        .flex_col()
                        .border_b_1()
                        .border_color(t.border)
                        .child(
                            div()
                                .id(("job", id))
                                .flex()
                                .items_center()
                                .gap_3()
                                .px_6()
                                .py_3()
                                .cursor_pointer()
                                .hover(|s| s.bg(t.hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.expanded_jobs.remove(&id) {
                                        this.expanded_jobs.insert(id);
                                    }
                                    cx.notify();
                                }))
                                .child(div().text_xs().text_color(t.text_faint).child(if expanded { "▾" } else { "▸" }))
                                .child(dot(color))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap_0p5()
                                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(title))
                                        .child(div().font_family(MONO).text_xs().text_color(t.text_muted).truncate().child(line)),
                                )
                                .when(launch != Launch::Direct, |d| {
                                    d.child(badge(if launch == Launch::Terminal { "Terminal" } else { "Admin" }, Tone::Neutral, cx))
                                })
                                .child(badge(if cancelling { "Cancelling…".into() } else { label }, tone, cx))
                                .child(div().w(px(72.)).text_xs().text_color(t.text_faint).child(if status.is_running() {
                                    crate::ui::progress::elapsed(took)
                                } else {
                                    duration(took)
                                })),
                        )
                        // Working: a live bar, the latest line, and a warning if it's gone quiet.
                        .when(status.is_running(), |d| {
                            d.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .px_6()
                                    .pb_3()
                                    .child(crate::ui::progress::activity_bar(("job-bar", id), cx))
                                    .when_some(last.filter(|_| !expanded), |d, l| {
                                        d.child(div().font_family(MONO).text_xs().text_color(t.text_muted).truncate().child(l))
                                    })
                                    .when_some(quiet, |d, q| d.child(crate::ui::progress::stall_note(q, cx))),
                            )
                        })
                        .when(expanded, |d| {
                            d.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .px_6()
                                    .pb_4()
                                    .when_some(
                                        match &status {
                                            JobStatus::Failed(reason) => Some(reason.clone()),
                                            _ => None,
                                        },
                                        |d, reason| d.child(div().text_sm().text_color(t.danger).child(reason)),
                                    )
                                    .child(
                                        div()
                                            .id(("job-output", id))
                                            .max_h(px(360.))
                                            .overflow_x_hidden()
                                            .overflow_y_scroll()
                                            .p_3()
                                            .rounded_md()
                                            .bg(t.code_bg)
                                            .border_1()
                                            .border_color(t.border)
                                            .font_family(MONO)
                                            .text_xs()
                                            .when(lines.is_empty(), |d| {
                                                d.child(div().text_color(t.text_faint).child(if status.is_running() {
                                                    "Waiting for output…"
                                                } else {
                                                    "No output."
                                                }))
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
                                            .gap_2()
                                            .when(status.is_running(), |d| {
                                                d.child(
                                                    button(("cancel", id), if cancelling { "Cancelling…" } else { "Cancel" })
                                                        .small()
                                                        .danger()
                                                        .disabled(cancelling)
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.store.update(cx, |s, cx| {
                                                                s.cancel_job(id);
                                                                cx.notify();
                                                            })
                                                        })),
                                                )
                                            })
                                            .child(button(("copy-line", id), "Copy command").small().on_click(move |_, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                                            }))
                                            .when(!status.is_running(), |d| {
                                                d.child(button(("edit", id), "Edit and run again…").small().on_click(cx.listener(
                                                    move |this, _, window, cx| this.open_command(rerun.clone(), window, cx),
                                                )))
                                            }),
                                    ),
                            )
                        })
                }))
                .into_any_element()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(div().id("activity").flex_1().overflow_y_scroll().child(body))
            .into_any_element()
    }

    pub fn render_commands(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let store = self.store.read(cx);
        let caps = store.capabilities().cloned();
        let version = store.version().unwrap_or("this version").to_owned();
        let query = self.search_text(cx);

        let mut areas: Vec<(&'static str, Vec<(Vec<&'static str>, String, Option<String>, bool)>)> = Vec::new();
        for schema in Command::schema() {
            let path = schema.path.clone();
            let title = catalog::command_title(&path);
            let help = caps.as_ref().and_then(|c| c.command(&path)).and_then(|c| c.help.clone());
            let supported = caps.as_ref().is_none_or(|c| c.supports(&path));
            let haystack = format!("{} {} {}", title, path.join(" "), help.clone().unwrap_or_default()).to_lowercase();
            if !query.is_empty() && !query.split_whitespace().all(|w| haystack.contains(w)) {
                continue;
            }
            let area = catalog::area_title(path[0]);
            match areas.iter_mut().find(|(a, _)| *a == area) {
                Some((_, list)) => list.push((path, title, help, supported)),
                None => areas.push((area, vec![(path, title, help, supported)])),
            }
        }

        let header = self.page_header(
            "All commands",
            Some("Every command the container tool offers, each with every option.".into()),
            vec![self.search_box(cx)],
            cx,
        );

        let hover = t.hover;
        let columns = match self.layout.content_width {
            w if w < 720.0 => 1,
            w if w < 1300.0 => 2,
            _ => 3,
        };
        let body = div().flex().flex_col().gap_6().p_6().children(areas.into_iter().map(|(area, commands)| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_faint).child(area.to_uppercase()))
                .child(
                    div()
                        .grid()
                        .grid_cols(columns)
                        .gap_2()
                        .children(commands.into_iter().map(|(path, title, help, supported)| {
                            let id = SharedString::from(path.join("-"));
                            let open = path.clone();
                            div()
                                .id(id)
                                .flex()
                                .flex_col()
                                .gap_1()
                                .p_3()
                                .rounded_lg()
                                .border_1()
                                .border_color(t.border)
                                .bg(t.surface)
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover))
                                .when(!supported, |d| d.opacity(0.5))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if let Some(mut cmd) = Command::from_path(&open) {
                                        catalog::apply_defaults(&mut cmd);
                                        this.open_command(cmd, window, cx);
                                    }
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(div().flex_1().text_sm().font_weight(FontWeight::MEDIUM).child(title))
                                        .child(div().font_family(MONO).text_xs().text_color(t.text_faint).child(path.join(" "))),
                                )
                                .child(div().text_xs().text_color(t.text_muted).line_clamp(2).child(if supported {
                                    help.unwrap_or_default()
                                } else {
                                    format!("Not available in container {version}")
                                }))
                        })),
                )
        }));

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(div().id("commands").flex_1().overflow_y_scroll().child(body))
            .into_any_element()
    }
}
