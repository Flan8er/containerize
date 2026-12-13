//! A dropdown for a closed set of values.

use gpui::{
    Anchor, Context, EventEmitter, FontWeight, SharedString, Window, anchored, deferred, div,
    prelude::*, px,
};

use crate::theme::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectEvent {
    Changed,
}

pub struct Select {
    options: Vec<SharedString>,
    selected: Option<usize>,
    /// Text for the "nothing chosen" entry; `None` when a choice is required.
    empty_label: Option<SharedString>,
    open: bool,
    disabled: bool,
}

impl EventEmitter<SelectEvent> for Select {}

impl Select {
    pub fn new(options: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        Self {
            options: options.into_iter().map(Into::into).collect(),
            selected: None,
            empty_label: None,
            open: false,
            disabled: false,
        }
    }

    /// Allows "nothing chosen", shown with this label.
    pub fn allow_empty(mut self, label: impl Into<SharedString>) -> Self {
        self.empty_label = Some(label.into());
        self
    }

    pub fn with_value(mut self, value: &str) -> Self {
        self.selected = self.options.iter().position(|o| o.as_ref() == value);
        self
    }

    pub fn value(&self) -> Option<&str> {
        self.selected.map(|i| self.options[i].as_ref())
    }

    fn choose(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        self.open = false;
        if self.selected != index {
            self.selected = index;
            cx.emit(SelectEvent::Changed);
        }
        cx.notify();
    }
}

impl Render for Select {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let label: SharedString = match (self.selected, &self.empty_label) {
            (Some(i), _) => self.options[i].clone(),
            (None, Some(empty)) => empty.clone(),
            (None, None) => "Choose…".into(),
        };
        let is_placeholder = self.selected.is_none();
        let hover = t.hover;

        let trigger = div()
            .id("select-trigger")
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .h(px(32.))
            .px_2p5()
            .rounded_md()
            .border_1()
            .border_color(if self.open { t.accent } else { t.border_strong })
            .bg(t.input_bg)
            .text_sm()
            .text_color(if is_placeholder { t.text_faint } else { t.text })
            .when(self.disabled, |d| d.opacity(0.55))
            .when(!self.disabled, |d| {
                d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                    this.open = !this.open;
                    cx.notify();
                }))
            })
            .child(div().truncate().child(label))
            .child(div().text_xs().text_color(t.text_faint).child("▾"));

        let menu = self.open.then(|| {
            let mut items: Vec<(Option<usize>, SharedString)> = Vec::new();
            if let Some(empty) = &self.empty_label {
                items.push((None, empty.clone()));
            }
            items.extend(self.options.iter().cloned().enumerate().map(|(i, o)| (Some(i), o)));
            let selected = self.selected;
            deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .snap_to_window_with_margin(px(8.))
                    .child(
                        div()
                            .id("select-menu")
                            .occlude()
                            .mt_1()
                            .min_w(px(180.))
                            .max_h(px(280.))
                            .overflow_y_scroll()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(t.border_strong)
                            .bg(t.surface)
                            .shadow_lg()
                            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                                this.open = false;
                                cx.notify();
                            }))
                            .children(items.into_iter().enumerate().map(|(n, (index, text))| {
                                let is_selected = index == selected;
                                div()
                                    .id(n)
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_3()
                                    .py_1()
                                    .text_sm()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hover))
                                    .text_color(if index.is_none() { t.text_muted } else { t.text })
                                    .when(is_selected, |d| d.font_weight(FontWeight::SEMIBOLD))
                                    .child(
                                        div()
                                            .w(px(12.))
                                            .text_color(t.accent)
                                            .child(if is_selected { "✓" } else { "" }),
                                    )
                                    .child(text)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.choose(index, cx);
                                    }))
                            })),
                    ),
            )
            .with_priority(1)
        });

        div().flex().flex_col().w_full().child(trigger).children(menu)
    }
}
