//! Small stateless building blocks: buttons, switches, badges, cards.

use gpui::{
    AnyElement, AnyView, App, ClickEvent, Div, ElementId, FontWeight, Hsla, SharedString, Stateful,
    Window, div, prelude::*, px,
};

use crate::theme::{Theme, theme};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    icon: Option<SharedString>,
    kind: ButtonKind,
    small: bool,
    disabled: bool,
    tooltip: Option<SharedString>,
    full_width: bool,
    on_click: Option<ClickHandler>,
}

pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button {
        id: id.into(),
        label: label.into(),
        icon: None,
        kind: ButtonKind::Secondary,
        small: false,
        disabled: false,
        tooltip: None,
        full_width: false,
        on_click: None,
    }
}

impl Button {
    pub fn primary(mut self) -> Self {
        self.kind = ButtonKind::Primary;
        self
    }
    pub fn ghost(mut self) -> Self {
        self.kind = ButtonKind::Ghost;
        self
    }
    pub fn danger(mut self) -> Self {
        self.kind = ButtonKind::Danger;
        self
    }
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = theme(cx);
        let (bg, fg, hover, border) = match self.kind {
            ButtonKind::Primary => (t.accent, t.on_accent, t.accent_hover, t.accent),
            ButtonKind::Secondary => (t.surface, t.text, t.surface_alt, t.border_strong),
            ButtonKind::Ghost => (gpui::transparent_black(), t.text_muted, t.hover, gpui::transparent_black()),
            ButtonKind::Danger => (t.surface, t.danger, t.danger_soft, t.border_strong),
        };
        let mut el = div()
            .id(self.id)
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap_1p5()
            .when(self.small, |d| d.h(px(26.)).px_2().text_xs())
            .when(!self.small, |d| d.h(px(32.)).px_3().text_sm())
            .when(self.full_width, |d| d.w_full())
            .rounded_md()
            .border_1()
            .border_color(border)
            .bg(bg)
            .text_color(fg)
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .when_some(self.icon, |d, icon| d.child(div().child(icon)))
            .when(!self.label.is_empty(), |d| d.child(self.label));
        if self.disabled {
            el = el.opacity(0.45);
        } else {
            el = el.cursor_pointer().hover(move |s| s.bg(hover));
            if let Some(f) = self.on_click {
                el = el.on_click(move |e, w, cx| {
                    cx.stop_propagation();
                    f(e, w, cx)
                });
            }
        }
        if let Some(tip) = self.tooltip {
            el = el.tooltip(move |_, cx| tooltip(tip.clone(), cx));
        }
        el
    }
}

/// A square icon-only button.
pub fn icon_button(id: impl Into<ElementId>, icon: impl Into<SharedString>) -> Button {
    let mut b = button(id, "").icon(icon).ghost().small();
    b.label = SharedString::default();
    b
}

/// An on/off switch.
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    on: bool,
    disabled: bool,
    on_toggle: Option<Box<dyn Fn(&bool, &mut Window, &mut App) + 'static>>,
}

pub fn switch(id: impl Into<ElementId>, on: bool) -> Switch {
    Switch { id: id.into(), on, disabled: false, on_toggle: None }
}

impl Switch {
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn on_toggle(mut self, f: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = theme(cx);
        let on = self.on;
        let mut el = div()
            .id(self.id)
            .flex_shrink_0()
            .w(px(34.))
            .h(px(20.))
            .rounded_full()
            .p(px(2.))
            .bg(if on { t.accent } else { t.border_strong })
            .flex()
            .when(on, |d| d.justify_end())
            .child(div().size(px(16.)).rounded_full().bg(gpui::white()).shadow_sm());
        if self.disabled {
            el = el.opacity(0.45);
        } else if let Some(f) = self.on_toggle {
            el = el.cursor_pointer().on_click(move |_, w, cx| {
                cx.stop_propagation();
                f(&!on, w, cx)
            });
        }
        el
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

impl Tone {
    pub fn colors(self, t: &Theme) -> (Hsla, Hsla) {
        match self {
            Tone::Neutral => (t.hover, t.text_muted),
            Tone::Accent => (t.accent_soft, t.accent),
            Tone::Success => (t.success_soft, t.success),
            Tone::Warning => (t.warning_soft, t.warning),
            Tone::Danger => (t.danger_soft, t.danger),
        }
    }
}

/// A small rounded label.
pub fn badge(text: impl Into<SharedString>, tone: Tone, cx: &App) -> Div {
    let t = theme(cx);
    let (bg, fg) = tone.colors(&t);
    div()
        .flex_shrink_0()
        .px_1p5()
        .py(px(1.))
        .rounded_md()
        .bg(bg)
        .text_color(fg)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(text.into())
}

/// A colored status dot.
pub fn dot(color: Hsla) -> Div {
    div().flex_shrink_0().size(px(8.)).rounded_full().bg(color)
}

/// A bordered panel.
pub fn card(cx: &App) -> Div {
    let t = theme(cx);
    div()
        .flex()
        .flex_col()
        .rounded_lg()
        .border_1()
        .border_color(t.border)
        .bg(t.surface)
}

/// A card's title row.
pub fn card_header(title: impl Into<SharedString>, cx: &App) -> Div {
    let t = theme(cx);
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_4()
        .py_3()
        .border_b_1()
        .border_color(t.border)
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text)
        .child(title.into())
}

/// A muted uppercase label above a group.
pub fn section_label(text: impl Into<SharedString>, cx: &App) -> Div {
    let t = theme(cx);
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_faint)
        .child(text.into().to_uppercase())
}

/// A label/value row for detail panels.
pub fn property(label: impl Into<SharedString>, value: impl IntoElement, cx: &App) -> Div {
    let t = theme(cx);
    div()
        .flex()
        .gap_3()
        .py_1p5()
        .text_sm()
        .child(
            div()
                .w(px(130.))
                .flex_shrink_0()
                .text_color(t.text_muted)
                .child(label.into()),
        )
        .child(div().flex_1().min_w_0().text_color(t.text).child(value))
}

/// A centered message for empty lists, with an optional action.
pub fn empty_state(
    icon: &'static str,
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
    action: Option<AnyElement>,
    cx: &App,
) -> Div {
    let t = theme(cx);
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .py_16()
        .px_8()
        .child(div().text_3xl().text_color(t.text_faint).child(icon))
        .child(
            div()
                .text_base()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(420.))
                .text_sm()
                .text_center()
                .text_color(t.text_muted)
                .child(body.into()),
        )
        .when_some(action, |d, a| d.child(div().mt_2().child(a)))
}

/// A row that highlights on hover and can be selected.
pub fn list_row(id: impl Into<ElementId>, selected: bool, cx: &App) -> Stateful<Div> {
    let t = theme(cx);
    let hover = t.hover;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_3()
        .px_4()
        .min_h(px(48.))
        .border_b_1()
        .border_color(t.border)
        .when(selected, |d| d.bg(t.selected))
        .when(!selected, |d| d.hover(move |s| s.bg(hover)))
        .cursor_pointer()
}

struct Tooltip(SharedString);

impl Render for Tooltip {
    fn render(&mut self, _window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        div()
            .max_w(px(320.))
            .px_2()
            .py_1()
            .rounded_md()
            .bg(if t.dark { t.surface_alt } else { t.text })
            .text_color(if t.dark { t.text } else { t.bg })
            .text_xs()
            .shadow_md()
            .child(self.0.clone())
    }
}

pub fn tooltip(text: SharedString, cx: &mut App) -> AnyView {
    cx.new(|_| Tooltip(text)).into()
}
