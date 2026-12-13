//! Charts drawn with GPUI's canvas: line charts over time (with a hover
//! crosshair), sparklines, and a segmented bar for one whole split into parts.
//!
//! Conventions: one value axis per chart (never two), 2px lines with a 10%
//! area wash, hairline gridlines, an end dot ringed in the surface color,
//! values printed in text colors beside a colored key (never in the series
//! color), a legend once there are two series.

use std::cell::Cell;
use std::rc::Rc;

use container_cli::output::format_bytes;
use gpui::{
    AnyElement, Bounds, Context, FontWeight, Hsla, MouseMoveEvent, PathBuilder, Pixels,
    SharedString, canvas, div, fill, point, prelude::*, px, relative, size,
};

use crate::theme::theme;
use crate::views::workspace::Workspace;

/// One line on a chart: points are (seconds ago, value), oldest first.
pub struct ChartSeries {
    pub name: &'static str,
    pub color: Hsla,
    pub points: Vec<(f32, f64)>,
}

pub struct ChartSpec {
    pub id: SharedString,
    pub title: &'static str,
    pub subtitle: Option<String>,
    pub series: Vec<ChartSeries>,
    /// A fixed top for the value axis (e.g. 100 for percentages); otherwise
    /// a round number above the data.
    pub y_max: Option<f64>,
    pub format: fn(f64) -> String,
    pub height: f32,
}

pub fn percent(v: f64) -> String {
    if v > 0.0 && v < 10.0 {
        format!("{v:.1}%")
    } else {
        format!("{v:.0}%")
    }
}

pub fn bytes(v: f64) -> String {
    format_bytes(v.max(0.0) as u64)
}

pub fn rate(v: f64) -> String {
    format!("{}/s", format_bytes(v.max(0.0) as u64))
}

/// A round number at or above `v`: 1, 2, 2.5 or 5 × 10ⁿ.
pub fn nice_max(v: f64) -> f64 {
    if v <= 0.0 || !v.is_finite() {
        return 1.0;
    }
    let exp = 10f64.powf(v.log10().floor());
    let m = v / exp;
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().find(|s| *s >= m - 1e-9).unwrap_or(10.0);
    step * exp
}

fn ago(secs: f32) -> String {
    let secs = secs.max(0.0) as u64;
    match secs {
        0..5 => "now".into(),
        5..60 => format!("{secs} s ago"),
        _ => format!("{} min {} s ago", secs / 60, secs % 60),
    }
}

impl Workspace {
    /// A line chart of values over the selected time window.
    pub fn line_chart(&self, spec: ChartSpec, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let span = self.chart_window.as_secs_f32();
        let series: Vec<ChartSeries> = spec
            .series
            .into_iter()
            .map(|s| ChartSeries {
                points: s.points.into_iter().filter(|(age, _)| *age <= span).collect(),
                ..s
            })
            .collect();
        let enough = series.iter().any(|s| s.points.len() >= 2);
        let data_max = series
            .iter()
            .flat_map(|s| s.points.iter().map(|p| p.1))
            .fold(0.0_f64, f64::max);
        let y_max = spec.y_max.unwrap_or_else(|| nice_max(data_max * 1.1));
        let format = spec.format;

        // Hover: the nearest sample to the pointer, per series.
        let hover = self
            .chart_hover
            .as_ref()
            .filter(|(id, _)| *id == spec.id)
            .map(|(_, f)| (1.0 - f) * span);
        let nearest = |s: &ChartSeries, age: f32| {
            s.points
                .iter()
                .min_by(|a, b| (a.0 - age).abs().total_cmp(&(b.0 - age).abs()))
                .copied()
        };
        let snapped_age = hover.and_then(|age| series.iter().find_map(|s| nearest(s, age)).map(|p| p.0));

        // Header: title, and a key + latest value per series.
        let keys = series.iter().map(|s| {
            let value = match snapped_age {
                Some(age) => nearest(s, age).map(|p| format(p.1)),
                None => s.points.last().map(|p| format(p.1)),
            };
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(div().w(px(10.)).h(px(2.)).rounded_full().bg(s.color))
                .when(series.len() > 1, |d| d.child(div().text_xs().text_color(t.text_muted).child(s.name)))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(value.unwrap_or_else(|| "—".into())),
                )
        });
        let header = div()
            .flex()
            .items_end()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(t.text).child(spec.title))
                    .when_some(spec.subtitle, |d, s| d.child(div().text_xs().text_color(t.text_muted).child(s))),
            )
            .child(div().flex().items_center().gap_3().children(keys));

        // The plot.
        let bounds_cell: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
        let plot_height = px(spec.height);
        let plot: AnyElement = if enough {
            let lines: Vec<(Vec<(f32, f64)>, Hsla)> = series.iter().map(|s| (s.points.clone(), s.color)).collect();
            let hover_points: Vec<(f32, f64, Hsla)> = match snapped_age {
                Some(age) => series
                    .iter()
                    .filter_map(|s| nearest(s, age).map(|p| (p.0, p.1, s.color)))
                    .collect(),
                None => Vec::new(),
            };
            let (grid, surface, crosshair) = (t.border, t.surface, t.text_faint);
            let cell = bounds_cell.clone();
            canvas(
                move |bounds, _, _| {
                    cell.set(Some(bounds));
                    bounds
                },
                move |bounds, _, window, _| {
                    let (left, top, w, h) = (bounds.left(), bounds.top(), bounds.size.width, bounds.size.height);
                    let bottom = top + h;
                    let x_of = |age: f32| left + w * (1.0 - age / span).clamp(0.0, 1.0);
                    let y_of = |v: f64| bottom - px(1.) - (h - px(2.)) * ((v / y_max).clamp(0.0, 1.0) as f32);

                    for i in 0..3 {
                        let y = if i == 2 { bottom - px(1.) } else { top + h * (i as f32 / 2.0) };
                        window.paint_quad(fill(Bounds::new(point(left, y), size(w, px(1.))), grid));
                    }
                    let dot = |window: &mut gpui::Window, p: gpui::Point<Pixels>, color: Hsla| {
                        window.paint_quad(
                            fill(Bounds::new(point(p.x - px(6.), p.y - px(6.)), size(px(12.), px(12.))), surface)
                                .corner_radii(px(6.)),
                        );
                        window.paint_quad(
                            fill(Bounds::new(point(p.x - px(4.), p.y - px(4.)), size(px(8.), px(8.))), color)
                                .corner_radii(px(4.)),
                        );
                    };
                    for (points, color) in &lines {
                        if points.len() < 2 {
                            continue;
                        }
                        let pts: Vec<_> = points.iter().map(|(age, v)| point(x_of(*age), y_of(*v))).collect();
                        let (first, last) = (pts[0], pts[pts.len() - 1]);

                        let mut area = PathBuilder::fill();
                        area.move_to(point(first.x, bottom));
                        for p in &pts {
                            area.line_to(*p);
                        }
                        area.line_to(point(last.x, bottom));
                        area.close();
                        if let Ok(path) = area.build() {
                            window.paint_path(path, color.opacity(0.1));
                        }

                        let mut line = PathBuilder::stroke(px(2.));
                        line.move_to(first);
                        for p in &pts[1..] {
                            line.line_to(*p);
                        }
                        if let Ok(path) = line.build() {
                            window.paint_path(path, *color);
                        }
                        dot(window, last, *color);
                    }
                    if let Some(&(age, _, _)) = hover_points.first() {
                        let x = x_of(age);
                        window.paint_quad(fill(Bounds::new(point(x, top), size(px(1.), h)), crosshair));
                        for (age, v, color) in &hover_points {
                            dot(window, point(x_of(*age), y_of(*v)), *color);
                        }
                    }
                },
            )
            .size_full()
            .into_any_element()
        } else {
            let message = if self.store.read(cx).settings.refresh_seconds == 0 {
                "Turn on automatic refresh in Settings to record usage."
            } else {
                "Collecting… usage appears after a couple of samples."
            };
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .border_1()
                .border_color(t.border)
                .text_xs()
                .text_color(t.text_faint)
                .child(message)
                .into_any_element()
        };

        // Tooltip at the crosshair: when, then each series' value.
        let tooltip = snapped_age.zip(self.chart_hover.as_ref().map(|h| h.1)).map(|(age, f)| {
            let rows = series.iter().filter_map(|s| {
                nearest(s, age).map(|p| {
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(div().w(px(10.)).h(px(2.)).rounded_full().bg(s.color))
                        .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text).child(format(p.1)))
                        .when(series.len() > 1, |d| d.child(div().text_xs().text_color(t.text_muted).child(s.name)))
                })
            });
            let tip = div()
                .absolute()
                .top_1()
                .px_2()
                .py_1p5()
                .rounded_md()
                .bg(t.surface)
                .border_1()
                .border_color(t.border_strong)
                .shadow_md()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(div().text_xs().text_color(t.text_muted).child(ago(age)))
                .children(rows);
            // Keep it inside the plot: right of the pointer, or left near the edge.
            if f < 0.6 { tip.left(relative(f)).ml_2() } else { tip.right(relative(1.0 - f)).mr_2() }
        });

        let id = spec.id.clone();
        let leave_id = spec.id.clone();
        let cell = bounds_cell.clone();
        let y_labels = div()
            .w(px(56.))
            .h(plot_height)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .justify_between()
            .items_end()
            .pr_2()
            .text_xs()
            .text_color(t.text_faint)
            .when(enough, |d| {
                d.child(format(y_max)).child(format(y_max / 2.0)).child(format(0.0))
            });
        let minutes = (span / 60.0).round() as u32;

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(header)
            .child(
                div().flex().child(y_labels).child(
                    div()
                        .id(spec.id.clone())
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h(plot_height)
                        .child(plot)
                        .children(tooltip)
                        .when(enough, |d| {
                            d.on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                                if let Some(b) = cell.get() {
                                    let f = ((e.position.x - b.left()) / b.size.width).clamp(0.0, 1.0);
                                    this.chart_hover = Some((id.clone(), f));
                                    cx.notify();
                                }
                            }))
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if !hovered && this.chart_hover.as_ref().is_some_and(|h| h.0 == leave_id) {
                                    this.chart_hover = None;
                                    cx.notify();
                                }
                            }))
                        }),
                ),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .pl(px(56.))
                    .text_xs()
                    .text_color(t.text_faint)
                    .child(format!("{minutes} min ago"))
                    .child("now"),
            )
            .into_any_element()
    }

    /// Buttons choosing how much history charts show.
    pub fn chart_window_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.chart_window.as_secs();
        div()
            .flex()
            .gap_1()
            .children([(5u64, "5 min"), (15, "15 min")].into_iter().map(|(minutes, label)| {
                let b = crate::ui::button(SharedString::from(format!("window-{minutes}")), label).small();
                let b = if current == minutes * 60 { b.primary() } else { b.ghost() };
                b.on_click(cx.listener(move |this, _, _, cx| {
                    this.chart_window = std::time::Duration::from_secs(minutes * 60);
                    cx.notify();
                }))
            }))
            .into_any_element()
    }
}

/// A tiny trend line (no axes): the de-emphasis gray, with the latest point
/// in the accent color.
pub fn sparkline(points: Vec<(f32, f64)>, window: f32, y_max: f64, cx: &gpui::App) -> AnyElement {
    let t = theme(cx);
    let (line_color, dot_color) = (t.text_faint, t.accent);
    let points: Vec<_> = points.into_iter().filter(|(age, _)| *age <= window).collect();
    canvas(
        |_, _, _| (),
        move |bounds, _, window_ctx, _| {
            if points.len() < 2 {
                return;
            }
            let (left, top, w, h) = (bounds.left(), bounds.top(), bounds.size.width, bounds.size.height);
            let pts: Vec<_> = points
                .iter()
                .map(|(age, v)| {
                    point(
                        left + w * (1.0 - age / window).clamp(0.0, 1.0),
                        top + h - px(2.) - (h - px(4.)) * ((v / y_max).clamp(0.0, 1.0) as f32),
                    )
                })
                .collect();
            let mut line = PathBuilder::stroke(px(1.5));
            line.move_to(pts[0]);
            for p in &pts[1..] {
                line.line_to(*p);
            }
            if let Ok(path) = line.build() {
                window_ctx.paint_path(path, line_color);
            }
            let last = pts[pts.len() - 1];
            window_ctx.paint_quad(
                fill(Bounds::new(point(last.x - px(2.5), last.y - px(2.5)), size(px(5.), px(5.))), dot_color)
                    .corner_radii(px(2.5)),
            );
        },
    )
    .w(px(56.))
    .h(px(18.))
    .into_any_element()
}

/// One whole split into parts: proportional blocks with a 2px gap, the share
/// printed inside where it fits, a legend of names, and a tooltip per block.
pub fn segmented_bar(parts: &[(&'static str, u64, Hsla)], cx: &gpui::App) -> AnyElement {
    let t = theme(cx);
    let total: u64 = parts.iter().map(|p| p.1).sum();
    if total == 0 {
        return div().into_any_element();
    }
    let blocks = parts.iter().filter(|p| p.1 > 0).map(|&(name, value, color)| {
        let share = value as f64 / total as f64;
        let label = format!("{:.0}%", share * 100.0);
        let tip = format!("{name}: {} ({label})", format_bytes(value));
        div()
            .id(SharedString::from(format!("segment-{name}")))
            .h_full()
            .w(relative(share as f32))
            .min_w(px(4.))
            .rounded(px(4.))
            .bg(color)
            .flex()
            .items_center()
            .px_2()
            .when(share >= 0.12, |d| {
                d.child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(gpui::white()).child(label))
            })
            .tooltip(move |_, cx| crate::ui::tooltip(tip.clone().into(), cx))
    });
    let legend = parts.iter().map(|&(name, _, color)| {
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(div().size(px(10.)).rounded(px(2.)).bg(color))
            .child(div().text_xs().text_color(t.text_muted).child(name))
    });
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().flex().gap(px(2.)).h(px(28.)).w_full().children(blocks))
        .child(div().flex().gap_4().children(legend))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_maxima_are_round() {
        assert_eq!(nice_max(0.0), 1.0);
        assert_eq!(nice_max(7.3), 10.0);
        assert_eq!(nice_max(1.8), 2.0);
        assert_eq!(nice_max(230.0), 250.0);
        assert_eq!(nice_max(31_457_280.0), 50_000_000.0);
    }
}
