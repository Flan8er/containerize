//! Loading and progress: one visual language for everything that takes time.
//!
//! * [`activity_bar`]: an indeterminate bar for "working, length unknown".
//! * [`pulse`]: a softly pulsing dot for "this item is busy".
//! * [`progress_card`]: the large card used for startup, updates and other
//!   waits that block the whole window.
//! * [`elapsed`] and [`stall_note`]: how long it's been, and an honest
//!   heads-up when nothing has happened for a while, so a hung command
//!   never looks the same as a working one.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, ElementId, FontWeight, Hsla, SharedString, div, prelude::*, px,
    pulsating_between, relative,
};

use crate::theme::theme;

/// An indeterminate progress bar.
pub fn activity_bar(id: impl Into<ElementId>, cx: &App) -> AnyElement {
    let t = theme(cx);
    div()
        .relative()
        .w_full()
        .h(px(3.))
        .rounded_full()
        .bg(t.accent_soft)
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .top_0()
                .h_full()
                .w(relative(0.35))
                .rounded_full()
                .bg(t.accent)
                .with_animation(
                    id,
                    Animation::new(Duration::from_millis(1400)).repeat().with_easing(gpui::ease_in_out),
                    |bar, delta| bar.left(relative(delta * 1.35 - 0.35)),
                ),
        )
        .into_any_element()
}

/// A pulsing dot for a busy item.
pub fn pulse(id: impl Into<ElementId>, color: Hsla) -> AnyElement {
    div()
        .flex_shrink_0()
        .size(px(8.))
        .rounded_full()
        .bg(color)
        .with_animation(
            id,
            Animation::new(Duration::from_millis(1100)).repeat().with_easing(pulsating_between(0.3, 1.0)),
            |dot, delta| dot.opacity(delta),
        )
        .into_any_element()
}

/// "8 s", "2 min 05 s", "1 h 02 min".
pub fn elapsed(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min {:02} s", s / 60, s % 60),
        _ => format!("{} h {:02} min", s / 3600, (s % 3600) / 60),
    }
}

/// A warning once a running job has gone quiet for a while.
pub fn stall_note(quiet: Duration, cx: &App) -> AnyElement {
    let t = theme(cx);
    div()
        .flex()
        .items_start()
        .gap_1p5()
        .text_xs()
        .text_color(t.warning)
        .child("⚠")
        .child(format!(
            "No output for {}. It may still be working, or it may be stuck; you can cancel it.",
            elapsed(quiet)
        ))
        .into_any_element()
}

/// The large progress card: an icon, what's happening, how long it's been,
/// the latest output, and what you can do about it.
pub struct ProgressCard {
    pub id: SharedString,
    pub icon: &'static str,
    pub title: String,
    pub detail: Option<String>,
    /// `None` hides the bar (e.g. for a problem rather than a wait).
    pub working: bool,
    pub elapsed: Option<Duration>,
    pub last_line: Option<String>,
    /// Shown as a warning, e.g. "This is taking longer than usual…".
    pub warning: Option<String>,
    pub actions: Vec<AnyElement>,
}

pub fn progress_card(card: ProgressCard, cx: &App) -> AnyElement {
    let t = theme(cx);
    let icon = div().text_3xl().text_color(t.accent).child(card.icon);
    let icon: AnyElement = if card.working {
        icon.with_animation(
            SharedString::from(format!("{}-icon", card.id)),
            Animation::new(Duration::from_millis(1600)).repeat().with_easing(pulsating_between(0.45, 1.0)),
            |icon, delta| icon.opacity(delta),
        )
        .into_any_element()
    } else {
        icon.into_any_element()
    };
    div()
        .w_full()
        .max_w(px(480.))
        .flex()
        .flex_col()
        .items_center()
        .gap_3()
        .p_8()
        .rounded_xl()
        .bg(t.surface)
        .border_1()
        .border_color(t.border)
        .shadow_lg()
        .child(icon)
        .child(
            div()
                .text_lg()
                .text_center()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child(card.title),
        )
        .when_some(card.detail, |d, detail| {
            d.child(div().text_sm().text_center().text_color(t.text_muted).child(detail))
        })
        .when(card.working, |d| {
            d.child(div().w_full().max_w(px(280.)).pt_1().child(activity_bar(
                SharedString::from(format!("{}-bar", card.id)),
                cx,
            )))
        })
        .when_some(card.elapsed, |d, e| {
            d.child(div().text_xs().text_color(t.text_faint).child(elapsed(e)))
        })
        .when_some(card.last_line, |d, line| {
            d.child(
                div()
                    .w_full()
                    .px_3()
                    .py_1p5()
                    .rounded_md()
                    .bg(t.code_bg)
                    .font_family(crate::theme::MONO)
                    .text_xs()
                    .text_color(t.text_muted)
                    .truncate()
                    .child(line),
            )
        })
        .when_some(card.warning, |d, w| {
            d.child(div().text_xs().text_center().text_color(t.warning).child(w))
        })
        .when(!card.actions.is_empty(), |d| d.child(div().mt_2().flex().flex_wrap().justify_center().gap_2().children(card.actions)))
        .into_any_element()
}

/// A compact inline loading state for a panel or list that's loading.
pub fn loading_panel(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> AnyElement {
    let t = theme(cx);
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .py_16()
        .child(div().text_sm().text_color(t.text_muted).child(label.into()))
        .child(div().w(px(180.)).child(activity_bar(id, cx)))
        .into_any_element()
}
