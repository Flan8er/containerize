//! Editing a list of values: one field per item, with add and remove.

use gpui::{Context, Entity, EventEmitter, SharedString, Subscription, Window, div, prelude::*};

use super::input::{InputEvent, TextInput};
use super::select::{Select, SelectEvent};
use super::widgets::{button, icon_button};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListEvent {
    Changed,
}

enum Row {
    Text(Entity<TextInput>),
    Choice(Entity<Select>),
}

pub struct ListInput {
    rows: Vec<(Row, Subscription)>,
    placeholder: SharedString,
    choices: Option<&'static [&'static str]>,
    add_label: SharedString,
    mono: bool,
    next_id: usize,
    ids: Vec<usize>,
}

impl EventEmitter<ListEvent> for ListInput {}

impl ListInput {
    pub fn new(
        values: &[String],
        placeholder: impl Into<SharedString>,
        choices: Option<&'static [&'static str]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            rows: Vec::new(),
            placeholder: placeholder.into(),
            choices,
            add_label: "Add".into(),
            mono: false,
            next_id: 0,
            ids: Vec::new(),
        };
        for v in values {
            this.push_row(v, window, cx);
        }
        this
    }

    pub fn add_label(mut self, label: impl Into<SharedString>) -> Self {
        self.add_label = label.into();
        self
    }

    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    pub fn values(&self, cx: &gpui::App) -> Vec<String> {
        self.rows
            .iter()
            .map(|(row, _)| match row {
                Row::Text(input) => input.read(cx).text().to_owned(),
                Row::Choice(select) => select.read(cx).value().unwrap_or("").to_owned(),
            })
            .collect()
    }

    fn push_row(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) -> Option<gpui::FocusHandle> {
        let (row, sub, focus) = match self.choices {
            Some(choices) => {
                let select = cx.new(|_| Select::new(choices.iter().copied()).with_value(value));
                let sub = cx.subscribe_in(&select, window, |_, _, _: &SelectEvent, _, cx| {
                    cx.emit(ListEvent::Changed);
                });
                (Row::Choice(select), sub, None)
            }
            None => {
                let placeholder = self.placeholder.clone();
                let mono = self.mono;
                let input = cx.new(|cx| {
                    TextInput::new(cx)
                        .placeholder(placeholder)
                        .mono(mono)
                        .with_text(value.to_owned())
                });
                let focus = input.read(cx).focus_handle(cx);
                let sub = cx.subscribe_in(&input, window, |_, _, e: &InputEvent, _, cx| {
                    if *e == InputEvent::Changed {
                        cx.emit(ListEvent::Changed);
                    }
                });
                (Row::Text(input), sub, Some(focus))
            }
        };
        self.rows.push((row, sub));
        self.ids.push(self.next_id);
        self.next_id += 1;
        focus
    }
}

impl Render for ListInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows.iter().zip(&self.ids).enumerate().map(|(index, ((row, _), id))| {
            let field: gpui::AnyElement = match row {
                Row::Text(input) => input.clone().into_any_element(),
                Row::Choice(select) => select.clone().into_any_element(),
            };
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(div().flex_1().min_w_0().child(field))
                .child(
                    icon_button(("remove", *id), "✕")
                        .tooltip("Remove")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            drop(this.rows.remove(index));
                            this.ids.remove(index);
                            cx.emit(ListEvent::Changed);
                            cx.notify();
                        })),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .children(rows)
            .child(
                div().flex().child(
                    button("add-row", self.add_label.clone())
                        .icon("+")
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(focus) = this.push_row("", window, cx) {
                                window.focus(&focus, cx);
                            }
                            cx.emit(ListEvent::Changed);
                            cx.notify();
                        })),
                ),
            )
    }
}

use gpui::Focusable as _;
