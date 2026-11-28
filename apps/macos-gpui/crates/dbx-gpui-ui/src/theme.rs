use gpui::{Hsla, Rgba, rgb, rgba};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }
}

/// DBX Native macOS Theme Palette matching DBX main's exact Light & Dark visual design.
#[derive(Clone, Copy, Debug)]
pub struct DbxTheme {
    pub mode: ThemeMode,

    // Chrome & Surfaces
    pub bg_gutter: Rgba,
    pub bg_app: Rgba,
    pub bg_surface: Rgba,
    pub bg_sidebar: Rgba,
    pub bg_elevated: Rgba,
    pub bg_editor: Rgba,
    pub bg_hover: Rgba,
    pub bg_selected: Rgba,
    pub bg_header: Rgba,
    pub bg_row_alt: Rgba,
    pub bg_popover: Rgba,

    // Borders
    pub border: Rgba,
    pub border_subtle: Rgba,
    pub border_focus: Rgba,

    // Text
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub text_null: Rgba,

    // Semantic / Primary
    pub primary_bg: Rgba,
    pub primary_fg: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_soft: Hsla,

    pub success: Rgba,
    pub success_bg: Rgba,
    pub warning: Rgba,
    pub warning_bg: Rgba,
    pub danger: Rgba,
    pub danger_bg: Rgba,
    pub info: Rgba,

    // SQL Syntax Highlighting
    pub sql_keyword: Rgba,
    pub sql_function: Rgba,
    pub sql_string: Rgba,
    pub sql_number: Rgba,
    pub sql_comment: Rgba,
    pub sql_type: Rgba,
    pub sql_identifier: Rgba,
    pub sql_operator: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccentPalette {
    Blue,
    Violet,
    Emerald,
    Amber,
    Rose,
    Neutral,
}

impl AccentPalette {
    pub fn from_key(key: &str) -> Self {
        match key.to_ascii_lowercase().as_str() {
            "violet" | "purple" => Self::Violet,
            "emerald" | "green" => Self::Emerald,
            "amber" | "orange" => Self::Amber,
            "rose" | "red" => Self::Rose,
            "neutral" | "slate" => Self::Neutral,
            _ => Self::Blue,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Violet => "violet",
            Self::Emerald => "emerald",
            Self::Amber => "amber",
            Self::Rose => "rose",
            Self::Neutral => "neutral",
        }
    }

    pub fn swatch_rgb(self) -> Rgba {
        match self {
            Self::Blue => rgb(0x2563eb),
            Self::Violet => rgb(0x7c3aed),
            Self::Emerald => rgb(0x10b981),
            Self::Amber => rgb(0xd97706),
            Self::Rose => rgb(0xe11d48),
            Self::Neutral => rgb(0x52525b),
        }
    }
}

impl DbxTheme {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }

    pub fn for_mode_and_accent(mode: ThemeMode, accent: AccentPalette) -> Self {
        let mut t = Self::for_mode(mode);
        let (main, hover) = match (mode, accent) {
            (ThemeMode::Dark, AccentPalette::Blue) => (rgb(0x3b82f6), rgb(0x60a5fa)),
            (ThemeMode::Light, AccentPalette::Blue) => (rgb(0x2563eb), rgb(0x1d4ed8)),
            (ThemeMode::Dark, AccentPalette::Violet) => (rgb(0x8b5cf6), rgb(0xa78bfa)),
            (ThemeMode::Light, AccentPalette::Violet) => (rgb(0x7c3aed), rgb(0x6d28d9)),
            (ThemeMode::Dark, AccentPalette::Emerald) => (rgb(0x10b981), rgb(0x34d399)),
            (ThemeMode::Light, AccentPalette::Emerald) => (rgb(0x059669), rgb(0x047857)),
            (ThemeMode::Dark, AccentPalette::Amber) => (rgb(0xf59e0b), rgb(0xfbbf24)),
            (ThemeMode::Light, AccentPalette::Amber) => (rgb(0xd97706), rgb(0xb45309)),
            (ThemeMode::Dark, AccentPalette::Rose) => (rgb(0xf43f5e), rgb(0xfb7185)),
            (ThemeMode::Light, AccentPalette::Rose) => (rgb(0xe11d48), rgb(0xbe123c)),
            (ThemeMode::Dark, AccentPalette::Neutral) => (rgb(0x71717a), rgb(0xa1a1aa)),
            (ThemeMode::Light, AccentPalette::Neutral) => (rgb(0x3f3f46), rgb(0x27272a)),
        };
        t.accent = main;
        t.accent_hover = hover;
        t.border_focus = main;
        t
    }

    /// Ported from `.dark` in `apps/desktop/src/styles/tokens.css`.
    pub fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            bg_gutter: rgb(0x18181b),
            bg_app: rgb(0x131416),
            bg_surface: rgb(0x1b1b1e),
            bg_sidebar: rgb(0x19191c),
            bg_elevated: rgb(0x26262a),
            bg_editor: rgb(0x131416),
            bg_hover: rgb(0x2c2d31),
            bg_selected: rgb(0x22334b),
            bg_header: rgb(0x1b1c1f),
            bg_row_alt: rgb(0x17181b),
            bg_popover: rgb(0x1f2023),

            border: rgba(0x6e6e7245),
            border_subtle: rgba(0x6e6e7226),
            border_focus: rgb(0x60a5fa),

            text_primary: rgb(0xdadade),
            text_secondary: rgb(0x9b9ca2),
            text_muted: rgb(0x707279),
            text_null: rgb(0x636670),

            primary_bg: rgb(0xd0d0d6),
            primary_fg: rgb(0x131416),
            accent: rgb(0x3b82f6),
            accent_hover: rgb(0x60a5fa),
            accent_soft: Hsla {
                h: 217.0 / 360.0,
                s: 0.91,
                l: 0.60,
                a: 0.16,
            },

            success: rgb(0x4ade80),
            success_bg: rgba(0x4ade8028),
            warning: rgb(0xfbbf24),
            warning_bg: rgba(0xfbbf2428),
            danger: rgb(0xf3625f),
            danger_bg: rgba(0xf3625f26),
            info: rgb(0x60a5fa),

            sql_keyword: rgb(0xc678dd),
            sql_function: rgb(0x61afef),
            sql_string: rgb(0x98c379),
            sql_number: rgb(0xd19a66),
            sql_comment: rgb(0x6b7280),
            sql_type: rgb(0xe5c07b),
            sql_identifier: rgb(0x56b6c2),
            sql_operator: rgb(0xabb2bf),
        }
    }

    /// Exact Light palette calibrated against DBX macOS screenshot (`apps/desktop/src/styles/tokens.css`).
    pub fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            bg_gutter: rgb(0xf3f4f6),     // crisp top chrome bar
            bg_app: rgb(0xffffff),        // pure white content canvas
            bg_surface: rgb(0xffffff),    // pure white grid / cards
            bg_sidebar: rgb(0xf8f9fb),    // soft cool-gray left tree
            bg_elevated: rgb(0xf3f4f6),   // subtle control fill
            bg_editor: rgb(0xffffff),     // pure white editor
            bg_hover: rgb(0xebedf0),      // crisp ghost hover
            bg_selected: rgb(0xe5effd),   // soft blue active highlight (matches "Tables 1")
            bg_header: rgb(0xf7f8fa),     // table column header & tab bar strip
            bg_row_alt: rgb(0xfafbfc),    // ultra-subtle zebra stripe
            bg_popover: rgb(0xffffff),    // clean floating popover

            border: rgb(0xe5e7eb),        // crisp 1px structural divider
            border_subtle: rgb(0xf0f1f3), // fine spreadsheet gridlines
            border_focus: rgb(0x3b82f6),  // active focus ring

            text_primary: rgb(0x18181b),  // crisp dark neutral text
            text_secondary: rgb(0x52525b),
            text_muted: rgb(0x8e929b),    // subtle metadata / types
            text_null: rgb(0xa1a1aa),

            primary_bg: rgb(0x18181b),
            primary_fg: rgb(0xfafafa),
            accent: rgb(0x2563eb),
            accent_hover: rgb(0x1d4ed8),
            accent_soft: Hsla {
                h: 221.0 / 360.0,
                s: 0.83,
                l: 0.53,
                a: 0.12,
            },

            success: rgb(0x22c55e),
            success_bg: rgba(0x22c55e22),
            warning: rgb(0xd97706),
            warning_bg: rgba(0xd9770624),
            danger: rgb(0xdc2626),
            danger_bg: rgba(0xdc26261a),
            info: rgb(0x2563eb),

            sql_keyword: rgb(0x7c3aed),
            sql_function: rgb(0x2563eb),
            sql_string: rgb(0x15803d),
            sql_number: rgb(0xb45309),
            sql_comment: rgb(0x9ca3af),
            sql_type: rgb(0x0f766e),
            sql_identifier: rgb(0x0369a1),
            sql_operator: rgb(0x525252),
        }
    }

    pub fn modal_backdrop(&self) -> Rgba {
        match self.mode {
            ThemeMode::Dark => rgba(0x00000099),
            ThemeMode::Light => rgba(0x00000040),
        }
    }
}

impl Default for DbxTheme {
    fn default() -> Self {
        Self::dark()
    }
}
