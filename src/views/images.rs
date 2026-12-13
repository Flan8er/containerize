//! The Images page.

use container_cli::form::FieldValue;
use container_cli::image::ImageDelete;
use container_cli::output::{ImageInfo, WithRaw, format_bytes};
use gpui::{SharedString, AnyElement, Context, FontWeight, Window, div, prelude::*, px};

use crate::catalog::Kind;
use crate::theme::{MONO, theme};
use crate::ui::{Tone, badge, button, empty_state, icon_button, list_row, property, section_label};
use crate::views::util::{normalize_ref, relative_time, short_id};
use crate::views::workspace::{DetailTab, Workspace};

fn text(s: &str) -> FieldValue {
    FieldValue::Text(s.to_owned())
}

impl Workspace {
    pub fn render_images(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let store = self.store.read(cx);
        let query = self.search_text(cx);
        let all = store.images.data.clone();
        // (image, container, running) for every container.
        let users: Vec<(String, String, bool)> = store
            .containers
            .data
            .iter()
            .map(|c| (normalize_ref(&c.configuration.image.reference), c.id.clone(), c.is_running()))
            .collect();
        let error = store.images.error.clone();
        let loaded = store.images.loaded;
        let total: u64 = all.iter().map(|i| i.size()).sum();
        let shown: Vec<_> = all
            .iter()
            .filter(|i| query.is_empty() || i.reference().to_lowercase().contains(&query))
            .cloned()
            .collect();
        let selected_id = self.selected.get(&self.page).cloned();
        let selected = selected_id.as_ref().and_then(|id| all.iter().find(|i| i.reference() == id).cloned());
        let list_width = self.layout.list_width(selected.is_some());
        let (show_size, show_created) = (list_width >= 560.0, list_width >= 700.0);

        let header = self.page_header(
            "Images",
            Some(format!("{} images · {}", all.len(), format_bytes(total))),
            vec![
                self.search_box(cx),
                button("prune-images", "Clean up…")
                    .tooltip("Remove images no container uses")
                    .on_click(cx.listener(|this, _, window, cx| this.open_path(&["image", "prune"], &[], window, cx)))
                    .into_any_element(),
                button("load-image", "Load from file…")
                    .on_click(cx.listener(|this, _, window, cx| this.open_path(&["image", "load"], &[], window, cx)))
                    .into_any_element(),
                button("build-image", "Build…")
                    .on_click(cx.listener(|this, _, window, cx| this.open_path(&["build"], &[], window, cx)))
                    .into_any_element(),
                button("pull-image", "Pull image")
                    .primary()
                    .icon("↓")
                    .on_click(cx.listener(|this, _, window, cx| this.open_path(&["image", "pull"], &[], window, cx)))
                    .into_any_element(),
            ],
            cx,
        );

        let body: AnyElement = if let Some(error) = error.filter(|_| all.is_empty()) {
            self.load_error(&error, &[Kind::Images], cx)
        } else if !loaded {
            crate::ui::progress::loading_panel("images-loading", "Loading images…", cx)
        } else if all.is_empty() {
            empty_state(
                "◈",
                "No images yet",
                "Images are the templates containers start from. Pull one from a registry such as Docker Hub (e.g. nginx, postgres, alpine), or build your own from a Dockerfile.",
                Some(
                    button("first-pull", "Pull an image")
                        .primary()
                        .on_click(cx.listener(|this, _, window, cx| this.open_path(&["image", "pull"], &[], window, cx)))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element()
        } else {
            div()
                .id("image-list")
                .flex_1()
                .overflow_y_scroll()
                .children(shown.iter().map(|image| {
                    let reference = image.reference().to_owned();
                    let key = normalize_ref(&reference);
                    let mine: Vec<&(String, String, bool)> = users.iter().filter(|u| u.0 == key).collect();
                    let used = !mine.is_empty();
                    let running = mine.iter().filter(|u| u.2).count();
                    let usage_badge = used.then(|| {
                        let (label, tone) = if running > 0 {
                            (format!("running in {running} container{}", if running == 1 { "" } else { "s" }), Tone::Success)
                        } else {
                            let n = mine.len();
                            (format!("used by {n} stopped container{}", if n == 1 { "" } else { "s" }), Tone::Neutral)
                        };
                        let names = mine
                            .iter()
                            .map(|u| format!("{} ({})", u.1, if u.2 { "running" } else { "stopped" }))
                            .collect::<Vec<_>>()
                            .join(", ");
                        div()
                            .id(SharedString::from(format!("usage-{reference}")))
                            .child(badge(label, tone, cx))
                            .tooltip(move |_, cx| {
                                crate::ui::tooltip(format!("Containers made from this image: {names}").into(), cx)
                            })
                    });
                    let (sel, run, del) = (reference.clone(), reference.clone(), reference.clone());
                    list_row(SharedString::from(format!("image-{}", reference.clone())), selected_id.as_deref() == Some(reference.as_str()), cx)
                        .on_click(cx.listener(move |this, _, _, cx| this.select(sel.clone(), cx)))
                        .child(div().text_color(t.text_muted).child("◈"))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().text_sm().font_weight(FontWeight::MEDIUM).truncate().child(reference.clone()))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .child(image.platforms().join(", ")),
                                ),
                        )
                        .children(usage_badge)
                        .when(show_size, |d| {
                            d.child(div().w(px(80.)).text_sm().text_color(t.text_muted).child(format_bytes(image.size())))
                        })
                        .when(show_created, |d| {
                            d.child(div().w(px(110.)).text_sm().text_color(t.text_muted).child(
                                image.configuration.creation_date.as_deref().map(relative_time).unwrap_or_default(),
                            ))
                        })
                        .child(
                            div()
                                .flex()
                                .gap_0p5()
                                .child(
                                    icon_button(SharedString::from(format!("run-image-{}", reference.clone())), "▶")
                                        .tooltip("Run a container from this image")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.open_path(&["run"], &[("image", text(&run))], window, cx)
                                        })),
                                )
                                .child(
                                    icon_button(SharedString::from(format!("delete-image-{}", reference.clone())), "✕")
                                        .tooltip("Delete")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.delete_image(&del, used, window, cx)
                                        })),
                                ),
                        )
                }))
                .into_any_element()
        };

        let detail = selected.map(|i| {
            let content = self.image_detail(&i, cx);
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

    fn delete_image(&mut self, reference: &str, used: bool, window: &mut Window, cx: &mut Context<Self>) {
        let detail = if used {
            "A container uses this image. Deleting it may fail until that container is removed."
        } else {
            "You can pull it again later."
        };
        let cmd = ImageDelete { images: vec![reference.into()], ..Default::default() };
        self.run_now(
            format!("Delete {reference}"),
            cmd,
            Some((format!("Delete image “{reference}”?"), detail.into(), "Delete")),
            window,
            cx,
        );
    }

    fn image_detail(&mut self, image: &WithRaw<ImageInfo>, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let reference = image.reference().to_owned();
        let tab = if self.detail_tab == DetailTab::Logs { DetailTab::Overview } else { self.detail_tab };

        let actions = {
            let (run, tag, push, save, del) = (
                reference.clone(),
                reference.clone(),
                reference.clone(),
                reference.clone(),
                reference.clone(),
            );
            div()
                .flex()
                .flex_wrap()
                .gap_1p5()
                .px_4()
                .py_3()
                .child(button("i-run", "Run…").primary().small().on_click(cx.listener(move |this, _, window, cx| {
                    this.open_path(&["run"], &[("image", text(&run))], window, cx)
                })))
                .child(button("i-tag", "Tag…").small().on_click(cx.listener(move |this, _, window, cx| {
                    this.open_path(&["image", "tag"], &[("source", text(&tag))], window, cx)
                })))
                .child(button("i-push", "Push…").small().on_click(cx.listener(move |this, _, window, cx| {
                    this.open_path(&["image", "push"], &[("reference", text(&push))], window, cx)
                })))
                .child(button("i-save", "Save to file…").small().on_click(cx.listener(move |this, _, window, cx| {
                    this.open_path(&["image", "save"], &[("references", FieldValue::List(vec![save.clone()]))], window, cx)
                })))
                .child(button("i-delete", "Delete…").small().danger().on_click(cx.listener(move |this, _, window, cx| {
                    this.open_path(&["image", "delete"], &[("images", FieldValue::List(vec![del.clone()]))], window, cx)
                })))
        };

        let content: AnyElement = match tab {
            DetailTab::Inspect => self.json_view(&image.raw, cx),
            _ => {
                let mut props = div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(section_label("Details", cx))
                            .child(property("Size", div().child(format_bytes(image.size())), cx))
                            .child(property(
                                "Created",
                                div().child(image.configuration.creation_date.as_deref().map(relative_time).unwrap_or("—".into())),
                                cx,
                            ))
                            .child(property("ID", div().font_family(MONO).text_xs().child(short_id(&image.id).to_owned()), cx))
                            .child(property("Media type", div().text_xs().child(image.configuration.descriptor.media_type.clone()), cx)),
                    );
                if !image.variants.is_empty() {
                    props = props.child(
                        div()
                            .flex()
                            .flex_col()
                            .child(section_label("Platforms", cx))
                            .children(image.variants.iter().map(|v| {
                                property(v.platform.label(), div().text_color(t.text_muted).child(format_bytes(v.size)), cx)
                            })),
                    );
                }
                props.into_any_element()
            }
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .px_4()
                    .pt_4()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(reference),
            )
            .child(actions)
            .child(self.detail_tabs(&[DetailTab::Overview, DetailTab::Inspect], cx))
            .child(div().id("image-detail").flex_1().min_h_0().overflow_y_scroll().child(content))
            .into_any_element()
    }
}
