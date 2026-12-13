//! Colors and type, following the system's light or dark appearance.

use gpui::{App, Global, Hsla, Rgba, WindowAppearance, rgb, rgba};

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    /// Window background behind content.
    pub bg: Hsla,
    pub sidebar: Hsla,
    /// Cards, rows, sheets.
    pub surface: Hsla,
    pub surface_alt: Hsla,
    pub hover: Hsla,
    pub selected: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub text_faint: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_soft: Hsla,
    pub on_accent: Hsla,
    pub danger: Hsla,
    pub danger_soft: Hsla,
    pub success: Hsla,
    pub success_soft: Hsla,
    pub warning: Hsla,
    pub warning_soft: Hsla,
    pub input_bg: Hsla,
    pub backdrop: Hsla,
    pub code_bg: Hsla,
    /// Chart series in fixed order (validated for color-vision deficiency
    /// on this theme's surface): blue, orange, aqua.
    pub series: [Hsla; 3],
}

pub const MONO: &str = "Menlo";

fn c(color: Rgba) -> Hsla {
    color.into()
}

impl Theme {
    pub fn light() -> Self {
        Self {
            dark: false,
            bg: c(rgb(0xffffff)),
            sidebar: c(rgb(0xf4f5f7)),
            surface: c(rgb(0xffffff)),
            surface_alt: c(rgb(0xf7f8fa)),
            hover: c(rgba(0x0f172a0a)),
            selected: c(rgba(0x2563eb14)),
            border: c(rgb(0xe5e7eb)),
            border_strong: c(rgb(0xd1d5db)),
            text: c(rgb(0x111827)),
            text_muted: c(rgb(0x4b5563)),
            text_faint: c(rgb(0x9ca3af)),
            accent: c(rgb(0x2563eb)),
            accent_hover: c(rgb(0x1d4ed8)),
            accent_soft: c(rgba(0x2563eb1a)),
            on_accent: c(rgb(0xffffff)),
            danger: c(rgb(0xdc2626)),
            danger_soft: c(rgba(0xdc262614)),
            success: c(rgb(0x16a34a)),
            success_soft: c(rgba(0x16a34a1a)),
            warning: c(rgb(0xd97706)),
            warning_soft: c(rgba(0xd977061a)),
            input_bg: c(rgb(0xffffff)),
            backdrop: c(rgba(0x0f172a59)),
            code_bg: c(rgb(0xf3f4f6)),
            series: [c(rgb(0x257de0)), c(rgb(0xf47230)), c(rgb(0x00b894))],
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            bg: c(rgb(0x1c1d21)),
            sidebar: c(rgb(0x232429)),
            surface: c(rgb(0x26272c)),
            surface_alt: c(rgb(0x2c2d33)),
            hover: c(rgba(0xffffff0d)),
            selected: c(rgba(0x3b82f626)),
            border: c(rgb(0x36373d)),
            border_strong: c(rgb(0x46474e)),
            text: c(rgb(0xf3f4f6)),
            text_muted: c(rgb(0xb4b6bd)),
            text_faint: c(rgb(0x7c7f88)),
            accent: c(rgb(0x3b82f6)),
            accent_hover: c(rgb(0x60a5fa)),
            accent_soft: c(rgba(0x3b82f626)),
            on_accent: c(rgb(0xffffff)),
            danger: c(rgb(0xf87171)),
            danger_soft: c(rgba(0xf8717126)),
            success: c(rgb(0x4ade80)),
            success_soft: c(rgba(0x4ade8022)),
            warning: c(rgb(0xfbbf24)),
            warning_soft: c(rgba(0xfbbf2422)),
            input_bg: c(rgb(0x1f2024)),
            backdrop: c(rgba(0x00000080)),
            code_bg: c(rgb(0x1f2024)),
            series: [c(rgb(0x338ced)), c(rgb(0xe76624)), c(rgb(0x00a888))],
        }
    }

    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
            _ => Self::light(),
        }
    }
}

impl Global for Theme {}

/// The current theme.
pub fn theme(cx: &App) -> Theme {
    *cx.global::<Theme>()
}
