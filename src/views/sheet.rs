//! A form for any command, generated from its fields.

use std::collections::HashMap;
use std::path::PathBuf;

use container_cli::form::{Editable, Editor, FieldSpec, FieldValue};
use container_cli::{Command, PathKind};
use gpui::{
    AnyElement, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    PathPromptOptions, ScrollHandle, SharedString, Subscription, Window, div, prelude::*, px,
};

use crate::catalog::{self, CommandInfo};
use crate::store::Store;
use crate::theme::{MONO, theme};
use crate::ui::{
    InputEvent, ListEvent, ListInput, Select, SelectEvent, TextInput, badge, button, switch, Tone,
};

pub enum SheetEvent {
    Cancel,
    Submit { cmd: Command, stdin: Option<String>, intent: SheetIntent },
}

/// What the form is for. Editing and duplicating reuse the `run` form,
/// pre-filled from an existing container.
#[derive(Clone)]
pub enum SheetIntent {
    Run,
    /// Replace `container` with the edited settings. `original` recreates
    /// it as it was, if the new settings fail.
    Edit { container: String, original: Command, notes: Vec<String> },
    Duplicate { source: String, notes: Vec<String> },
}

enum Widget {
    Toggle,
    Text(Entity<TextInput>),
    Select(Entity<Select>),
    List(Entity<ListInput>),
}

struct Field {
    spec: FieldSpec,
    label: String,
    help: Option<String>,
    required: bool,
    supported: bool,
    chooser: Option<Chooser>,
    widget: Widget,
}

#[derive(Clone, Copy, PartialEq)]
enum Chooser {
    File,
    Folder,
    Save,
}

pub struct CommandSheet {
    store: Entity<Store>,
    cmd: Command,
    intent: SheetIntent,
    info: CommandInfo,
    title: String,
    help: Option<String>,
    fields: Vec<Field>,
    errors: HashMap<String, String>,
    show_more: bool,
    attempted: bool,
    password: Option<Entity<TextInput>>,
    supported: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<SheetEvent> for CommandSheet {}

impl Focusable for CommandSheet {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl CommandSheet {
    pub fn new(
        cmd: Command,
        intent: SheetIntent,
        store: Entity<Store>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let path = cmd.path();
        let info = catalog::command_info(&path);
        let caps = store.read(cx).capabilities().cloned();
        let version = store.read(cx).version().map(str::to_owned);
        let cli_command = caps.as_ref().and_then(|c| c.command(&path).cloned());
        let supported = caps.as_ref().is_none_or(|c| c.supports(&path));

        let mut subs = Vec::new();
        let mut fields = Vec::new();
        for spec in cmd.field_specs() {
            if catalog::is_hidden(&path, &spec) {
                continue;
            }
            let (help, default, path_kind, cli_optional) = match (&cli_command, spec.flag, spec.positional) {
                (Some(c), Some(flag), _) => match c.option(flag) {
                    Some(o) => (o.help.clone(), o.default_value.clone(), o.path_kind, true),
                    None => (None, None, None, true),
                },
                (Some(c), None, Some(i)) => match c.positionals.get(i) {
                    Some(p) => (p.help.clone(), p.default_value.clone(), p.path_kind, p.optional),
                    None => (None, None, None, true),
                },
                _ => (None, None, None, true),
            };
            let field_supported = match (&caps, spec.flag) {
                (Some(c), Some(flag)) => c.supports_flag(&path, flag),
                _ => true,
            };
            let required = match spec.editor {
                Editor::Text { required: true, .. } => true,
                _ => spec.positional.is_some() && !cli_optional,
            };
            let help = match (help, &default) {
                (Some(h), Some(d)) if !h.contains("default") => Some(format!("{h}. Default: {d}")),
                (h, _) => h,
            }
            .map(|h| h.replace("..", "."));
            let chooser = chooser_for(&path, &spec, path_kind);
            let label = catalog::field_label(&path, &spec);
            let placeholder: SharedString = catalog::placeholder(&path, &spec)
                .map(SharedString::from)
                .or_else(|| default.as_ref().map(|d| format!("Default: {d}").into()))
                .unwrap_or_default();
            let value = cmd.get(&spec.id);
            let index = fields.len();
            let mono = matches!(spec.name, "args" | "extra" | "kernel_args");

            let widget = match spec.editor {
                Editor::Toggle => Widget::Toggle,
                Editor::Text { required, choices: Some(choices) } => {
                    let current = value.as_ref().map(|v| v.as_text().to_owned()).unwrap_or_default();
                    let empty_label = default
                        .as_ref()
                        .map(|d| format!("Default ({d})"))
                        .unwrap_or_else(|| "Default".into());
                    let select = cx.new(|_| {
                        let s = Select::new(choices.iter().copied()).with_value(&current);
                        if required { s } else { s.allow_empty(empty_label) }
                    });
                    subs.push(cx.subscribe_in(&select, window, move |this, _, _: &SelectEvent, _, cx| {
                        this.field_changed(index, cx)
                    }));
                    Widget::Select(select)
                }
                Editor::Text { .. } => {
                    let current = value.as_ref().map(|v| v.as_text().to_owned()).unwrap_or_default();
                    let input = cx.new(|cx| {
                        TextInput::new(cx).placeholder(placeholder.clone()).mono(mono).with_text(current)
                    });
                    subs.push(cx.subscribe_in(&input, window, move |this, _, e: &InputEvent, window, cx| {
                        match e {
                            InputEvent::Changed => this.field_changed(index, cx),
                            InputEvent::Submit => this.submit(window, cx),
                        }
                    }));
                    Widget::Text(input)
                }
                Editor::List { choices } => {
                    let current = value.as_ref().map(|v| v.as_list().to_vec()).unwrap_or_default();
                    let add_label = format!("Add {}", singular(&label).to_lowercase());
                    let list = cx.new(|cx| {
                        ListInput::new(&current, placeholder.clone(), choices, window, cx)
                            .add_label(add_label)
                            .mono(mono)
                    });
                    subs.push(cx.subscribe_in(&list, window, move |this, _, _: &ListEvent, _, cx| {
                        this.field_changed(index, cx)
                    }));
                    Widget::List(list)
                }
            };
            fields.push(Field { spec, label, help, required, supported: field_supported, chooser, widget });
        }

        let password = (path == ["registry", "login"]).then(|| {
            let input = cx.new(|cx| TextInput::new(cx).placeholder("Password or access token").masked(true));
            subs.push(cx.subscribe_in(&input, window, |this, _, e: &InputEvent, window, cx| {
                if *e == InputEvent::Submit {
                    this.submit(window, cx);
                }
            }));
            input
        });

        let mut help = cli_command.as_ref().and_then(|c| c.help.clone());
        if !supported {
            help = Some(format!(
                "This command isn't available in container {}. Update the container tool to use it.",
                version.as_deref().unwrap_or("on this Mac")
            ));
        }

        Self {
            store,
            title: match &intent {
                SheetIntent::Run => catalog::command_title(&path),
                SheetIntent::Edit { container, .. } => format!("Edit “{container}”"),
                SheetIntent::Duplicate { source, .. } => format!("Duplicate “{source}”"),
            },
            cmd,
            intent,
            info,
            help,
            fields,
            errors: HashMap::new(),
            show_more: false,
            attempted: false,
            password,
            supported,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            _subs: subs,
        }
    }

    /// Focuses the first empty text field, so typing can start right away.
    pub fn focus_first(&self, window: &mut Window, cx: &mut Context<Self>) {
        for field in self.fields.iter().filter(|f| self.is_essential(f)) {
            if let Widget::Text(input) = &field.widget
                && input.read(cx).text().is_empty()
            {
                window.focus(&input.focus_handle(cx), cx);
                return;
            }
        }
        window.focus(&self.focus, cx);
    }

    fn widget_value(&self, field: &Field, cx: &gpui::App) -> FieldValue {
        match &field.widget {
            Widget::Toggle => self.cmd.get(&field.spec.id).unwrap_or(FieldValue::Bool(false)),
            Widget::Text(input) => FieldValue::Text(input.read(cx).text().to_owned()),
            Widget::Select(select) => FieldValue::Text(select.read(cx).value().unwrap_or("").to_owned()),
            Widget::List(list) => FieldValue::List(list.read(cx).values(cx)),
        }
    }

    fn field_changed(&mut self, index: usize, cx: &mut Context<Self>) {
        let field = &self.fields[index];
        let id = field.spec.id.clone();
        let value = self.widget_value(field, cx);
        match self.cmd.set(&id, value) {
            Some(Err(e)) => {
                self.errors.insert(id, e);
            }
            _ => {
                self.errors.remove(&id);
            }
        }
        cx.notify();
    }

    fn toggle(&mut self, index: usize, on: bool, cx: &mut Context<Self>) {
        let id = self.fields[index].spec.id.clone();
        let _ = self.cmd.set(&id, FieldValue::Bool(on));
        cx.notify();
    }

    fn missing(&self, cx: &gpui::App) -> Vec<usize> {
        self.fields
            .iter()
            .enumerate()
            .filter(|(_, f)| f.required && f.supported)
            .filter(|(_, f)| match self.widget_value(f, cx) {
                FieldValue::Text(t) => t.trim().is_empty(),
                FieldValue::List(l) => l.iter().all(|v| v.trim().is_empty()),
                FieldValue::Bool(_) => false,
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn submit(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.attempted = true;
        let missing = self.missing(cx);
        if !self.supported || !self.errors.is_empty() || !missing.is_empty() {
            // Make sure the problem is visible.
            if missing.iter().any(|&i| !self.is_essential(&self.fields[i]))
                || self.errors.keys().any(|id| {
                    self.fields.iter().any(|f| &f.spec.id == id && !self.is_essential(f))
                })
            {
                self.show_more = true;
            }
            cx.notify();
            return;
        }
        let mut cmd = self.cmd.clone();
        let stdin = self.password.as_ref().and_then(|p| {
            let text = p.read(cx).text().to_owned();
            (!text.is_empty()).then(|| {
                let _ = cmd.set("password_stdin", FieldValue::Bool(true));
                format!("{text}\n")
            })
        });
        cx.emit(SheetEvent::Submit { cmd, stdin, intent: self.intent.clone() });
    }

    fn choose_path(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chooser) = self.fields[index].chooser else { return };
        let Widget::Text(input) = &self.fields[index].widget else { return };
        let input = input.clone();
        let rx = match chooser {
            Chooser::Save => {
                let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
                let dir = home.join("Downloads");
                let rx = cx.prompt_for_new_path(&dir, None);
                cx.spawn_in(window, async move |this, cx| {
                    if let Ok(Ok(Some(path))) = rx.await {
                        this.update_in(cx, |this, _, cx| {
                            input.update(cx, |i, cx| i.set_text(path.to_string_lossy().into_owned(), cx));
                            this.field_changed(index, cx);
                        })
                        .ok();
                    }
                })
                .detach();
                return;
            }
            Chooser::File | Chooser::Folder => cx.prompt_for_paths(PathPromptOptions {
                files: chooser == Chooser::File,
                directories: chooser == Chooser::Folder,
                multiple: false,
                prompt: Some("Choose".into()),
            }),
        };
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                this.update_in(cx, |this, _, cx| {
                    input.update(cx, |i, cx| i.set_text(path.to_string_lossy().into_owned(), cx));
                    this.field_changed(index, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    fn is_essential(&self, field: &Field) -> bool {
        if self.info.essentials.is_empty() {
            let visible = self.fields.iter().filter(|f| f.supported).count();
            return visible <= 6 || field.spec.positional.is_some() || field.required;
        }
        self.info.essentials.contains(&field.spec.id.as_str()) || field.required
    }

    /// What editing or duplicating will do, and anything that couldn't be
    /// carried over from the original container.
    fn intent_note(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = theme(cx);
        let (lead, notes) = match &self.intent {
            SheetIntent::Run => return None,
            SheetIntent::Edit { container, notes, .. } => (
                format!(
                    "Containers can't be changed in place, so saving replaces “{container}”: it's removed, \
                     then created again with these settings and started. Volumes and their data are kept; \
                     anything saved inside the container outside a volume is lost. If the new settings \
                     don't work, you can restore the previous version."
                ),
                notes,
            ),
            SheetIntent::Duplicate { source, notes } => (
                format!(
                    "A new container with the same settings as “{source}”. Give it its own name, and change \
                     any ports “{source}” is using if both will run at once."
                ),
                notes,
            ),
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_md()
                .bg(t.accent_soft)
                .text_xs()
                .text_color(t.text)
                .child(lead)
                .when(!notes.is_empty(), |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child("Not carried over (no matching option):"))
                            .children(notes.iter().map(|n| div().child(format!("• {n}")))),
                    )
                })
                .into_any_element(),
        )
    }

    fn render_field(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let field = &self.fields[index];
        let error = self.errors.get(&field.spec.id).cloned().or_else(|| {
            (self.attempted && field.required && self.missing(cx).contains(&index))
                .then(|| "Required".to_owned())
        });
        let help = field.help.clone().map(|h| {
            div().text_xs().text_color(t.text_muted).child(h)
        });

        if let Widget::Toggle = field.widget {
            let on = self.cmd.get(&field.spec.id).is_some_and(|v| v.as_bool());
            return div()
                .flex()
                .items_start()
                .justify_between()
                .gap_4()
                .py_1()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .min_w_0()
                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(t.text).child(field.label.clone()))
                        .children(help),
                )
                .child(
                    div().pt_0p5().child(
                        switch(("toggle", index), on)
                            .on_toggle(cx.listener(move |this, on: &bool, _, cx| this.toggle(index, *on, cx))),
                    ),
                )
                .into_any_element();
        }

        let editor: AnyElement = match &field.widget {
            Widget::Text(input) => input.clone().into_any_element(),
            Widget::Select(select) => select.clone().into_any_element(),
            Widget::List(list) => list.clone().into_any_element(),
            Widget::Toggle => unreachable!(),
        };
        let chooser = field.chooser.map(|c| {
            button(("choose", index), if c == Chooser::Save { "Save as…" } else { "Choose…" })
                .on_click(cx.listener(move |this, _, window, cx| this.choose_path(index, window, cx)))
        });

        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(t.text).child(field.label.clone()))
                    .when(field.required, |d| d.child(div().text_xs().text_color(t.text_faint).child("required"))),
            )
            .children(help)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .mt_0p5()
                    .child(div().flex_1().min_w_0().child(editor))
                    .children(chooser),
            )
            .when_some(error, |d, e| d.child(div().text_xs().text_color(t.danger).child(e)))
            .into_any_element()
    }
}

impl Render for CommandSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        // Fit the window: never wider than 640, never taller than the window.
        let viewport = window.viewport_size();
        let vw = viewport.width / px(1.);
        let width = (vw * 0.5).clamp(560.0, 720.0).min(vw - 48.0).max(320.0);
        let max_height = (viewport.height / px(1.) - 48.0).max(320.0);
        let store = self.store.read(cx);
        let preview = store.cli.display(&self.cmd);
        let version = store.version().unwrap_or("this version").to_owned();

        let essential: Vec<usize> = (0..self.fields.len())
            .filter(|&i| self.fields[i].supported && self.is_essential(&self.fields[i]))
            .collect();
        // Essentials in the catalog's order.
        let mut essential = essential;
        essential.sort_by_key(|&i| {
            self.info
                .essentials
                .iter()
                .position(|id| *id == self.fields[i].spec.id)
                .unwrap_or(usize::MAX)
        });
        let mut sections: Vec<(&'static str, Vec<usize>)> = Vec::new();
        for (i, f) in self.fields.iter().enumerate() {
            if !f.supported || essential.contains(&i) {
                continue;
            }
            let title = if f.spec.raw { "Advanced" } else { catalog::section_title(&f.spec.groups) };
            match sections.iter_mut().find(|(t, _)| *t == title) {
                Some((_, list)) => list.push(i),
                None => sections.push((title, vec![i])),
            }
        }
        // Keep "Advanced" last.
        sections.sort_by_key(|(title, _)| *title == "Advanced");
        let more_count: usize = sections.iter().map(|(_, l)| l.len()).sum();
        let unsupported: Vec<String> = self
            .fields
            .iter()
            .filter(|f| !f.supported)
            .filter_map(|f| f.spec.flag.map(str::to_owned))
            .collect();

        let can_submit = self.supported && self.errors.is_empty();
        let (verb, destructive) = match &self.intent {
            SheetIntent::Run => (self.info.verb, self.info.destructive),
            SheetIntent::Edit { .. } => ("Save and recreate", false),
            SheetIntent::Duplicate { .. } => ("Create copy", false),
        };

        let header = div()
            .flex()
            .flex_col()
            .gap_1()
            .px_6()
            .pt_5()
            .pb_4()
            .border_b_1()
            .border_color(t.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(t.text).child(self.title.clone()))
                    .when(self.info.admin, |d| d.child(badge("Needs your password", Tone::Warning, cx))),
            )
            .when_some(self.help.clone(), |d, h| d.child(div().text_sm().text_color(t.text_muted).child(h)));

        let mut body = div()
            .id("sheet-body")
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap_4()
            .px_6()
            .py_5()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        if let Some(note) = self.intent_note(cx) {
            body = body.child(note);
        }
        for &i in &essential {
            body = body.child(self.render_field(i, cx));
        }
        if let Some(password) = &self.password {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(t.text).child("Password"))
                    .child(div().text_xs().text_color(t.text_muted).child(
                        "Sent to the container tool privately; never shown in the command.",
                    ))
                    .child(password.clone()),
            );
        }
        if essential.is_empty() && more_count == 0 && self.password.is_none() {
            body = body.child(div().text_sm().text_color(t.text_muted).child("This command has no options."));
        }
        if more_count > 0 {
            let open = self.show_more;
            body = body.child(
                div()
                    .id("more-options")
                    .flex()
                    .items_center()
                    .gap_2()
                    .mt_1()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.accent)
                    .cursor_pointer()
                    .child(if open { "▾" } else { "▸" })
                    .child(if open {
                        "Hide more options".to_owned()
                    } else {
                        format!("More options ({more_count})")
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_more = !this.show_more;
                        cx.notify();
                    })),
            );
            if open {
                for (title, indices) in &sections {
                    let mut section = div()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .pt_4()
                        .border_t_1()
                        .border_color(t.border)
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_faint)
                                .child(title.to_uppercase()),
                        );
                    for &i in indices {
                        section = section.child(self.render_field(i, cx));
                    }
                    body = body.child(section);
                }
                if !unsupported.is_empty() {
                    body = body.child(div().text_xs().text_color(t.text_faint).child(format!(
                        "Not available in container {version}: {}",
                        unsupported.join(", ")
                    )));
                }
            }
        }

        let copy_line = preview.clone();
        let footer = div()
            .flex()
            .flex_col()
            .gap_3()
            .px_6()
            .py_4()
            .border_t_1()
            .border_color(t.border)
            .bg(t.surface_alt)
            .rounded_b_xl()
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px_2()
                            .py_1p5()
                            .rounded_md()
                            .bg(t.code_bg)
                            .border_1()
                            .border_color(t.border)
                            .font_family(MONO)
                            .text_xs()
                            .text_color(t.text_muted)
                            .child(preview),
                    )
                    .child(
                        button("copy-command", "Copy")
                            .small()
                            .tooltip("Copy this command to run it in Terminal")
                            .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy_line.clone()))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .when(self.attempted && !self.errors.is_empty(), |d| {
                        d.child(div().flex_1().text_xs().text_color(t.danger).child("Fix the highlighted fields first."))
                    })
                    .child(button("cancel", "Cancel").on_click(cx.listener(|_, _, _, cx| cx.emit(SheetEvent::Cancel))))
                    .child({
                        let b = button("submit", verb).disabled(!can_submit);
                        let b = if destructive { b.danger() } else { b.primary() };
                        b.on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
                    }),
            );

        div()
            .id("sheet")
            .track_focus(&self.focus)
            .occlude()
            .flex()
            .flex_col()
            .w(px(width))
            .max_h(px(max_height))
            .rounded_xl()
            .border_1()
            .border_color(t.border_strong)
            .bg(t.surface)
            .shadow_2xl()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(body)
            .child(footer)
    }
}

fn chooser_for(path: &[&str], spec: &FieldSpec, kind: Option<PathKind>) -> Option<Chooser> {
    if !matches!(spec.editor, Editor::Text { choices: None, .. }) {
        return None;
    }
    match (path.join(" ").as_str(), spec.name) {
        ("export" | "image save", "output") => return Some(Chooser::Save),
        ("cluster write-config", "kubeconfig") => return Some(Chooser::Save),
        ("build", "context") | (_, "app_root" | "install_root" | "log_root") => return Some(Chooser::Folder),
        (_, "file" | "input" | "binary" | "kernel" | "cidfile" | "kubeconfig") => return Some(Chooser::File),
        _ => {}
    }
    match kind {
        Some(PathKind::File) => Some(Chooser::File),
        Some(PathKind::Directory) => Some(Chooser::Folder),
        None => None,
    }
}

fn singular(label: &str) -> String {
    let label = label.trim_end_matches(" (seconds)");
    match label {
        "Environment variables" => "variable".into(),
        "Ports" => "port".into(),
        "Image names" => "name".into(),
        l if l.ends_with("ies") => format!("{}y", &l[..l.len() - 3]),
        l if l.ends_with('s') && !l.ends_with("ss") => l[..l.len() - 1].to_owned(),
        l => l.to_owned(),
    }
}
