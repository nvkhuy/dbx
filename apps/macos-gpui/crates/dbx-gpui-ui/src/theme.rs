use gpui::{Hsla, Pixels, Rgba, px, rgb, rgba};
use serde::{Deserialize, Serialize};

use crate::v1_tokens::{V1Tokens, v1_tokens};

/// Multiply a color's alpha (CSS `color-mix(in srgb, c N%, transparent)`).
pub fn with_alpha(c: Rgba, a: f32) -> Rgba {
    Rgba { a: c.a * a, ..c }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Light,
    Dark,
    System,
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
            Self::System => Self::Light,
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
            Self::System => Self::Light,
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key.trim().to_ascii_lowercase().as_str() {
            "light" | "soft-light" => Self::Light,
            "system" | "soft-system" => Self::System,
            _ => Self::Dark,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::System => "System",
        }
    }

    pub fn is_dark(self, os_dark: bool) -> bool {
        match self {
            Self::Dark => true,
            Self::Light => false,
            Self::System => os_dark,
        }
    }
}

/// All 14 built-in DBX v1 UI color palettes (`V1_UI_UX_SPECIFICATION.md` §2.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiPalette {
    Pearl,
    Mist,
    Graphite,
    Cobalt,
    Sage,
    Amber,
    Blush,
    Vscode,
    Idea,
    Xcode,
    Jetbrains,
    Cursor,
    Claude,
    Custom,
}

impl UiPalette {
    pub const ALL: &'static [Self] = &[
        Self::Pearl,
        Self::Mist,
        Self::Graphite,
        Self::Cobalt,
        Self::Sage,
        Self::Amber,
        Self::Blush,
        Self::Vscode,
        Self::Idea,
        Self::Xcode,
        Self::Jetbrains,
        Self::Cursor,
        Self::Claude,
        Self::Custom,
    ];

    pub fn from_key(key: &str) -> Self {
        match key.trim().to_ascii_lowercase().as_str() {
            "pearl" | "default" | "blue" | "neutral" => Self::Pearl,
            "mist" | "soft" => Self::Mist,
            "graphite" | "slate" => Self::Graphite,
            "cobalt" => Self::Cobalt,
            "sage" | "emerald" | "green" => Self::Sage,
            "amber" | "orange" => Self::Amber,
            "blush" | "rose" | "red" => Self::Blush,
            "vscode" => Self::Vscode,
            "idea" | "darcula" => Self::Idea,
            "xcode" => Self::Xcode,
            "jetbrains" => Self::Jetbrains,
            "cursor" | "violet" | "purple" => Self::Cursor,
            "claude" => Self::Claude,
            "custom" => Self::Custom,
            _ => Self::Pearl,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Pearl => "pearl",
            Self::Mist => "mist",
            Self::Graphite => "graphite",
            Self::Cobalt => "cobalt",
            Self::Sage => "sage",
            Self::Amber => "amber",
            Self::Blush => "blush",
            Self::Vscode => "vscode",
            Self::Idea => "idea",
            Self::Xcode => "xcode",
            Self::Jetbrains => "jetbrains",
            Self::Cursor => "cursor",
            Self::Claude => "claude",
            Self::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pearl => "Pearl",
            Self::Mist => "Mist",
            Self::Graphite => "Graphite",
            Self::Cobalt => "Cobalt",
            Self::Sage => "Sage",
            Self::Amber => "Amber",
            Self::Blush => "Blush",
            Self::Vscode => "VS Code",
            Self::Idea => "IDEA",
            Self::Xcode => "Xcode",
            Self::Jetbrains => "JetBrains",
            Self::Cursor => "Cursor",
            Self::Claude => "Claude",
            Self::Custom => "Custom",
        }
    }

    pub fn swatch_rgb(self) -> Rgba {
        match self {
            Self::Pearl => rgb(0x2563eb),
            Self::Mist => rgb(0x2e5fa6),
            Self::Graphite => rgb(0x48505d),
            Self::Cobalt => rgb(0x2b63b7),
            Self::Sage => rgb(0x3a7b6a),
            Self::Amber => rgb(0x955f1c),
            Self::Blush => rgb(0xb8567b),
            Self::Vscode => rgb(0x007acc),
            Self::Idea => rgb(0x3574f0),
            Self::Xcode => rgb(0x0a84ff),
            Self::Jetbrains => rgb(0xfe315d),
            Self::Cursor => rgb(0x7c3aed),
            Self::Claude => rgb(0xd97757),
            Self::Custom => rgb(0x6366f1),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CornerStyle {
    None,
    Small,
    Large,
}

impl CornerStyle {
    pub fn from_key(key: &str) -> Self {
        match key.trim().to_ascii_lowercase().as_str() {
            "none" | "square" => Self::None,
            "small" => Self::Small,
            _ => Self::Large,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Small => "small",
            Self::Large => "large",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Square (0px)",
            Self::Small => "Small (4px)",
            Self::Large => "Large (6px)",
        }
    }

    /// `(sm, md, lg, xl)` exactly as `:root[data-corner-style]` in V1 `globals.css`/`tokens.css`.
    pub fn radii(self) -> (f32, f32, f32, f32) {
        match self {
            Self::None => (0.0, 0.0, 0.0, 0.0),
            Self::Small => (4.0, 4.0, 6.0, 6.0),
            Self::Large => (6.0, 6.0, 10.0, 14.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutMode {
    Classic,
    Separated,
}

impl LayoutMode {
    pub fn from_floating(floating: bool) -> Self {
        if floating {
            Self::Separated
        } else {
            Self::Classic
        }
    }

    pub fn from_key(key: &str) -> Self {
        if key.eq_ignore_ascii_case("separated") {
            Self::Separated
        } else {
            Self::Classic
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Separated => "separated",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Separated => "Separated",
        }
    }

    pub fn is_separated(self) -> bool {
        matches!(self, Self::Separated)
    }
}

/// 9 Data Grid cell type colors (`V1_UI_UX_SPECIFICATION.md` §10.2).
#[derive(Clone, Copy, Debug)]
pub struct DataGridTypeColors {
    pub integer: Rgba,
    pub numeric: Rgba,
    pub string: Rgba,
    pub boolean: Rgba,
    pub temporal: Rgba,
    pub structured: Rgba,
    pub identifier: Rgba,
    pub binary: Rgba,
    pub spatial: Rgba,
}

impl DataGridTypeColors {
    pub fn light() -> Self {
        Self {
            integer: rgb(0x1d4ed8),
            numeric: rgb(0x0e7490),
            string: rgb(0x166534),
            boolean: rgb(0xc2410c),
            temporal: rgb(0x7e22ce),
            structured: rgb(0xbe185d),
            identifier: rgb(0x92400e),
            binary: rgb(0xb91c1c),
            spatial: rgb(0x047857),
        }
    }

    pub fn dark() -> Self {
        Self {
            integer: rgb(0x93c5fd),
            numeric: rgb(0x67e8f9),
            string: rgb(0x86efac),
            boolean: rgb(0xfdba74),
            temporal: rgb(0xd8b4fe),
            structured: rgb(0xf9a8d4),
            identifier: rgb(0xfcd34d),
            binary: rgb(0xfca5a5),
            spatial: rgb(0x6ee7b7),
        }
    }

    pub fn color_for_sql_type(&self, col_type: &str) -> Option<Rgba> {
        let t = col_type.trim().to_ascii_lowercase();
        if t.is_empty() {
            return None;
        }
        if t.contains("bool") || t == "bit" {
            Some(self.boolean)
        } else if t.contains("uuid") || t.contains("guid") || t.contains("oid") {
            Some(self.identifier)
        } else if t.contains("json") || t.contains("xml") || t.contains("array") || t.contains("map") || t.contains("struct") {
            Some(self.structured)
        } else if t.contains("date") || t.contains("time") || t.contains("interval") || t.contains("year") {
            Some(self.temporal)
        } else if t.contains("byte") || t.contains("blob") || t.contains("binary") || t.contains("raw") || t.contains("image") {
            Some(self.binary)
        } else if t.contains("geom") || t.contains("geog") || t.contains("point") || t.contains("polygon") || t.contains("line") {
            Some(self.spatial)
        } else if t.contains("int") || t.contains("serial") || t.contains("long") || t.contains("short") {
            Some(self.integer)
        } else if t.contains("dec") || t.contains("num") || t.contains("float") || t.contains("double") || t.contains("real") || t.contains("money") {
            Some(self.numeric)
        } else if t.contains("char") || t.contains("text") || t.contains("clob") || t.contains("string") || t.contains("enum") || t.contains("set") {
            Some(self.string)
        } else {
            None
        }
    }
}

/// All 20 CodeMirror/SQL Editor themes from `v1` (`V1_UI_UX_SPECIFICATION.md` §9.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EditorThemeId {
    App,
    OneDark,
    VscodeDark,
    VscodeLight,
    Nord,
    Okaidia,
    Material,
    DuotoneLight,
    DuotoneDark,
    Xcode,
    XcodeDark,
    IdeaLight,
    IdeaDark,
    JetbrainsLight,
    JetbrainsDark,
    CursorLight,
    CursorDark,
    ClaudeLight,
    ClaudeDark,
    Custom,
}

impl EditorThemeId {
    pub const ALL: &'static [Self] = &[
        Self::App,
        Self::OneDark,
        Self::VscodeDark,
        Self::VscodeLight,
        Self::Nord,
        Self::Okaidia,
        Self::Material,
        Self::DuotoneLight,
        Self::DuotoneDark,
        Self::Xcode,
        Self::XcodeDark,
        Self::IdeaLight,
        Self::IdeaDark,
        Self::JetbrainsLight,
        Self::JetbrainsDark,
        Self::CursorLight,
        Self::CursorDark,
        Self::ClaudeLight,
        Self::ClaudeDark,
        Self::Custom,
    ];

    pub fn from_key(key: &str) -> Self {
        match key.trim().to_ascii_lowercase().as_str() {
            "one-dark" => Self::OneDark,
            "vscode-dark" => Self::VscodeDark,
            "vscode-light" => Self::VscodeLight,
            "nord" => Self::Nord,
            "okaidia" => Self::Okaidia,
            "material" => Self::Material,
            "duotone-light" => Self::DuotoneLight,
            "duotone-dark" => Self::DuotoneDark,
            "xcode" => Self::Xcode,
            "xcode-dark" => Self::XcodeDark,
            "idea-light" => Self::IdeaLight,
            "idea-dark" => Self::IdeaDark,
            "jetbrains-light" => Self::JetbrainsLight,
            "jetbrains-dark" => Self::JetbrainsDark,
            "cursor-light" => Self::CursorLight,
            "cursor-dark" => Self::CursorDark,
            "claude-light" => Self::ClaudeLight,
            "claude-dark" => Self::ClaudeDark,
            "custom" => Self::Custom,
            _ => Self::App,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::OneDark => "one-dark",
            Self::VscodeDark => "vscode-dark",
            Self::VscodeLight => "vscode-light",
            Self::Nord => "nord",
            Self::Okaidia => "okaidia",
            Self::Material => "material",
            Self::DuotoneLight => "duotone-light",
            Self::DuotoneDark => "duotone-dark",
            Self::Xcode => "xcode",
            Self::XcodeDark => "xcode-dark",
            Self::IdeaLight => "idea-light",
            Self::IdeaDark => "idea-dark",
            Self::JetbrainsLight => "jetbrains-light",
            Self::JetbrainsDark => "jetbrains-dark",
            Self::CursorLight => "cursor-light",
            Self::CursorDark => "cursor-dark",
            Self::ClaudeLight => "claude-light",
            Self::ClaudeDark => "claude-dark",
            Self::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::App => "Follow App Theme",
            Self::OneDark => "One Dark",
            Self::VscodeDark => "VS Code Dark",
            Self::VscodeLight => "VS Code Light",
            Self::Nord => "Nord",
            Self::Okaidia => "Okaidia",
            Self::Material => "Material Dark",
            Self::DuotoneLight => "Duotone Light",
            Self::DuotoneDark => "Duotone Dark",
            Self::Xcode => "Xcode Light",
            Self::XcodeDark => "Xcode Dark",
            Self::IdeaLight => "IDEA Light",
            Self::IdeaDark => "IDEA Darcula",
            Self::JetbrainsLight => "JetBrains Light",
            Self::JetbrainsDark => "JetBrains Dark",
            Self::CursorLight => "Cursor Light",
            Self::CursorDark => "Cursor Dark",
            Self::ClaudeLight => "Claude Light",
            Self::ClaudeDark => "Claude Dark",
            Self::Custom => "Custom",
        }
    }
}

/// Legacy AccentPalette kept compatible with existing callers and mapped onto `UiPalette`.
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
            "violet" | "purple" | "cursor" => Self::Violet,
            "emerald" | "green" | "sage" => Self::Emerald,
            "amber" | "orange" | "claude" => Self::Amber,
            "rose" | "red" | "blush" => Self::Rose,
            "neutral" | "slate" | "graphite" => Self::Neutral,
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

/// DBX Native macOS Theme matching DBX `v1` Light/Dark/System modes, 14 UI palettes,
/// corner styles, layout modes, 9 Data Grid type colors, and 20 Editor themes.
#[derive(Clone, Copy, Debug)]
pub struct DbxTheme {
    pub mode: ThemeMode,
    pub is_dark: bool,
    pub palette: UiPalette,
    pub corner_style: CornerStyle,
    pub layout_mode: LayoutMode,
    pub editor_theme: EditorThemeId,

    // Geometry tokens
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    pub radius_xl: f32,
    pub ui_scale: f32,

    /// Raw V1 CSS tokens for the active palette (`--background`, `--dbx-chrome`, ...).
    pub v1: V1Tokens,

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
    /// Editor surface colors of the resolved CodeMirror theme (`@uiw/codemirror-themes`
    /// `settings`), plus whether the theme bolds keywords.
    pub editor: EditorChrome,

    // 9 Data Grid Type Colors
    pub grid_types: DataGridTypeColors,
}

/// CodeMirror theme `settings` (background, gutter, `lineHighlight`, selection, caret).
#[derive(Clone, Copy, Debug)]
pub struct EditorChrome {
    pub background: Rgba,
    pub foreground: Rgba,
    pub gutter_background: Rgba,
    pub gutter_foreground: Rgba,
    pub gutter_active_foreground: Rgba,
    pub line_highlight: Rgba,
    pub selection: Rgba,
    pub caret: Rgba,
    pub keyword_bold: bool,
}

impl EditorChrome {
    /// A chrome derived from the app tokens, for themes without explicit settings.
    fn from_tokens(v: &V1Tokens, dark: bool) -> Self {
        Self {
            background: v.background,
            foreground: v.foreground,
            gutter_background: v.background,
            gutter_foreground: with_alpha(v.muted_foreground, 0.8),
            gutter_active_foreground: v.foreground,
            line_highlight: if dark { rgba(0xffffff0f) } else { rgba(0x0000000a) },
            selection: with_alpha(v.primary, if dark { 0.35 } else { 0.22 }),
            caret: if dark { rgb(0xffffff) } else { rgb(0x000000) },
            keyword_bold: false,
        }
    }
}

/// V1 `resolveEditorTheme`: the "app" editor theme follows the UI palette.
pub fn resolve_app_editor_theme(palette: UiPalette, dark: bool) -> EditorThemeId {
    match (palette, dark) {
        (UiPalette::Vscode, true) => EditorThemeId::VscodeDark,
        (UiPalette::Vscode, false) => EditorThemeId::VscodeLight,
        (UiPalette::Idea, true) => EditorThemeId::IdeaDark,
        (UiPalette::Idea, false) => EditorThemeId::IdeaLight,
        (UiPalette::Xcode, true) => EditorThemeId::XcodeDark,
        (UiPalette::Xcode, false) => EditorThemeId::Xcode,
        (UiPalette::Jetbrains, true) => EditorThemeId::JetbrainsDark,
        (UiPalette::Jetbrains, false) => EditorThemeId::JetbrainsLight,
        (UiPalette::Cursor, true) => EditorThemeId::CursorDark,
        (UiPalette::Cursor, false) => EditorThemeId::CursorLight,
        (UiPalette::Claude, true) => EditorThemeId::ClaudeDark,
        (UiPalette::Claude, false) => EditorThemeId::ClaudeLight,
        (_, true) => EditorThemeId::OneDark,
        (_, false) => EditorThemeId::VscodeLight,
    }
}

impl DbxTheme {
    pub fn r_sm(&self) -> Pixels {
        px(self.radius_sm)
    }

    pub fn r_md(&self) -> Pixels {
        px(self.radius_md)
    }

    pub fn r_lg(&self) -> Pixels {
        px(self.radius_lg)
    }

    pub fn r_xl(&self) -> Pixels {
        px(self.radius_xl)
    }

    pub fn scaled(&self, base_px: f32) -> Pixels {
        px((base_px * self.ui_scale).round())
    }

    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light | ThemeMode::System => Self::light(),
        }
    }

    pub fn for_mode_and_accent(mode: ThemeMode, accent: AccentPalette) -> Self {
        let mut t = Self::for_mode(mode);
        let dark = t.is_dark;
        let (main, hover) = match (dark, accent) {
            (true, AccentPalette::Blue) => (rgb(0x3b82f6), rgb(0x60a5fa)),
            (false, AccentPalette::Blue) => (rgb(0x2563eb), rgb(0x1d4ed8)),
            (true, AccentPalette::Violet) => (rgb(0x8b5cf6), rgb(0xa78bfa)),
            (false, AccentPalette::Violet) => (rgb(0x7c3aed), rgb(0x6d28d9)),
            (true, AccentPalette::Emerald) => (rgb(0x10b981), rgb(0x34d399)),
            (false, AccentPalette::Emerald) => (rgb(0x059669), rgb(0x047857)),
            (true, AccentPalette::Amber) => (rgb(0xf59e0b), rgb(0xfbbf24)),
            (false, AccentPalette::Amber) => (rgb(0xd97706), rgb(0xb45309)),
            (true, AccentPalette::Rose) => (rgb(0xf43f5e), rgb(0xfb7185)),
            (false, AccentPalette::Rose) => (rgb(0xe11d48), rgb(0xbe123c)),
            (true, AccentPalette::Neutral) => (rgb(0x71717a), rgb(0xa1a1aa)),
            (false, AccentPalette::Neutral) => (rgb(0x3f3f46), rgb(0x27272a)),
        };
        t.accent = main;
        t.accent_hover = hover;
        t.border_focus = main;
        t
    }

    /// Resolve a full DBX v1 theme from mode, OS dark state, UI palette, corner style,
    /// layout mode, editor theme, and UI scale percentage (`75..=175`).
    pub fn resolve(
        mode: ThemeMode,
        os_dark: bool,
        palette: UiPalette,
        corner_style: CornerStyle,
        layout_mode: LayoutMode,
        editor_theme: EditorThemeId,
        ui_scale_pct: u16,
    ) -> Self {
        let dark = mode.is_dark(os_dark);
        let mut t = if dark { Self::dark() } else { Self::light() };
        t.mode = mode;
        t.is_dark = dark;
        t.palette = palette;
        t.corner_style = corner_style;
        t.layout_mode = layout_mode;
        t.editor_theme = editor_theme;
        let (r_sm, r_md, r_lg, r_xl) = corner_style.radii();
        t.radius_sm = r_sm;
        t.radius_md = r_md;
        t.radius_lg = r_lg;
        t.radius_xl = r_xl;
        t.ui_scale = (ui_scale_pct.clamp(75, 175) as f32) / 100.0;

        t.apply_ui_palette(palette, dark);
        let resolved = if editor_theme == EditorThemeId::App {
            resolve_app_editor_theme(palette, dark)
        } else {
            editor_theme
        };
        t.apply_editor_theme(resolved, dark);
        t
    }

    /// Apply the V1 CSS token set (generated from `tokens.css`/`globals.css`) and derive the
    /// legacy GPUI surface fields from it so every view renders V1 colors.
    pub fn apply_ui_palette(&mut self, palette: UiPalette, dark: bool) {
        let v = v1_tokens(palette, dark);
        self.v1 = v;
        self.bg_app = v.background;
        self.bg_surface = v.card;
        self.bg_sidebar = v.sidebar;
        self.bg_elevated = v.muted;
        self.bg_editor = v.content;
        self.bg_hover = v.accent;
        self.bg_selected = with_alpha(v.primary, if dark { 0.18 } else { 0.10 });
        self.bg_header = v.chrome;
        self.bg_gutter = v.gutter;
        self.bg_popover = v.popover;
        self.bg_row_alt = with_alpha(v.muted, 0.5);
        self.border = v.border;
        self.border_subtle = with_alpha(v.border, 0.6);
        self.border_focus = v.ring;
        self.text_primary = v.foreground;
        self.text_secondary = v.muted_foreground;
        self.text_muted = with_alpha(v.muted_foreground, 0.7);
        self.text_null = with_alpha(v.muted_foreground, 0.55);
        self.primary_bg = v.primary;
        self.primary_fg = v.primary_foreground;
        // V1 has no separate brand accent: active indicators use `--primary`.
        self.accent = v.primary;
        self.accent_hover = with_alpha(v.primary, 0.9);
        self.accent_soft = with_alpha(v.primary, 0.12).into();
        self.success = v.success;
        self.success_bg = with_alpha(v.success, if dark { 0.16 } else { 0.12 });
        self.warning = v.warning;
        self.warning_bg = with_alpha(v.warning, if dark { 0.16 } else { 0.14 });
        self.danger = v.destructive;
        self.danger_bg = with_alpha(v.destructive, 0.10);
        self.info = v.info;
    }

    fn apply_editor_theme(&mut self, editor_theme: EditorThemeId, dark: bool) {
        self.editor = EditorChrome::from_tokens(&self.v1, dark);
        match editor_theme {
            EditorThemeId::Xcode => {
                // `@uiw/codemirror-theme-xcode` `defaultSettingsXcodeLight`.
                self.editor = EditorChrome {
                    background: rgb(0xffffff),
                    foreground: rgb(0x3d3d3d),
                    gutter_background: rgb(0xffffff),
                    gutter_foreground: rgb(0xafafaf),
                    gutter_active_foreground: rgb(0xafafaf),
                    line_highlight: rgba(0xd5e6ff69),
                    selection: rgb(0xbbdfff),
                    caret: rgb(0x000000),
                    keyword_bold: true,
                };
            }
            EditorThemeId::XcodeDark => {
                self.editor = EditorChrome {
                    background: rgb(0x292a30),
                    foreground: rgb(0xcecfd0),
                    gutter_background: rgb(0x292a30),
                    gutter_foreground: with_alpha(rgb(0xcecfd0), 0.5),
                    gutter_active_foreground: rgb(0xcecfd0),
                    line_highlight: rgba(0xffffff0f),
                    selection: rgb(0x727377),
                    caret: rgb(0xffffff),
                    keyword_bold: true,
                };
            }
            _ => {}
        }
        match editor_theme {
            EditorThemeId::App | EditorThemeId::Custom => {}
            EditorThemeId::OneDark => {
                self.sql_keyword = rgb(0xc678dd);
                self.sql_function = rgb(0x61afef);
                self.sql_string = rgb(0x98c379);
                self.sql_number = rgb(0xd19a66);
                self.sql_comment = rgb(0x5c6370);
                self.sql_type = rgb(0xe5c07b);
                self.sql_identifier = rgb(0x56b6c2);
            }
            EditorThemeId::VscodeDark => {
                self.sql_keyword = rgb(0x569cd6);
                self.sql_function = rgb(0xdcdcaa);
                self.sql_string = rgb(0xce9178);
                self.sql_number = rgb(0xb5cea8);
                self.sql_comment = rgb(0x6a9955);
                self.sql_type = rgb(0x4ec9b0);
                self.sql_identifier = rgb(0x9cdcfe);
            }
            EditorThemeId::VscodeLight => {
                self.sql_keyword = rgb(0x0000ff);
                self.sql_function = rgb(0x795e26);
                self.sql_string = rgb(0xa31515);
                self.sql_number = rgb(0x098658);
                self.sql_comment = rgb(0x008000);
                self.sql_type = rgb(0x267f99);
                self.sql_identifier = rgb(0x001080);
            }
            EditorThemeId::Nord => {
                self.sql_keyword = rgb(0x81a1c1);
                self.sql_function = rgb(0x88c0d0);
                self.sql_string = rgb(0xa3be8c);
                self.sql_number = rgb(0xb48ead);
                self.sql_comment = rgb(0x616e88);
                self.sql_type = rgb(0x8fbcbb);
                self.sql_identifier = rgb(0xd8dee9);
            }
            EditorThemeId::Okaidia => {
                self.sql_keyword = rgb(0xf92672);
                self.sql_function = rgb(0x66d9ef);
                self.sql_string = rgb(0xe6db74);
                self.sql_number = rgb(0xae81ff);
                self.sql_comment = rgb(0x75715e);
                self.sql_type = rgb(0xa6e22e);
                self.sql_identifier = rgb(0xfd971f);
            }
            EditorThemeId::Material => {
                self.sql_keyword = rgb(0xc792ea);
                self.sql_function = rgb(0x82aaff);
                self.sql_string = rgb(0xc3e88d);
                self.sql_number = rgb(0xf78c6c);
                self.sql_comment = rgb(0x546e7a);
                self.sql_type = rgb(0xffcb6b);
                self.sql_identifier = rgb(0x89ddff);
            }
            EditorThemeId::DuotoneLight => {
                self.sql_keyword = rgb(0x728fcb);
                self.sql_function = rgb(0x2d2006);
                self.sql_string = rgb(0x896724);
                self.sql_number = rgb(0xb29762);
                self.sql_comment = rgb(0xb6ad9a);
                self.sql_type = rgb(0x063289);
                self.sql_identifier = rgb(0x2d2006);
            }
            EditorThemeId::DuotoneDark => {
                self.sql_keyword = rgb(0x9a86fd);
                self.sql_function = rgb(0xffcc99);
                self.sql_string = rgb(0xffb870);
                self.sql_number = rgb(0xffcc99);
                self.sql_comment = rgb(0x6c6783);
                self.sql_type = rgb(0xc4b9fe);
                self.sql_identifier = rgb(0xeeebff);
            }
            EditorThemeId::Xcode => {
                // `xcodeLightStyle`: numbers/operators/functions keep the foreground.
                self.sql_keyword = rgb(0xaa0d91);
                self.sql_function = rgb(0x3d3d3d);
                self.sql_string = rgb(0xd23423);
                self.sql_number = rgb(0x3d3d3d);
                self.sql_comment = rgb(0x707f8d);
                self.sql_type = rgb(0x522bb2);
                self.sql_identifier = rgb(0x23575c);
                self.sql_operator = rgb(0x3d3d3d);
            }
            EditorThemeId::XcodeDark => {
                self.sql_keyword = rgb(0xfc5fa3);
                self.sql_function = rgb(0x67b7a4);
                self.sql_string = rgb(0xfc6a5d);
                self.sql_number = rgb(0xd0bf69);
                self.sql_comment = rgb(0x6c7986);
                self.sql_type = rgb(0xd0a8ff);
                self.sql_identifier = rgb(0x5dd8ff);
            }
            EditorThemeId::IdeaLight | EditorThemeId::JetbrainsLight => {
                self.sql_keyword = rgb(0x0033b3);
                self.sql_function = rgb(0x00627a);
                self.sql_string = rgb(0x067d17);
                self.sql_number = rgb(0x1750eb);
                self.sql_comment = rgb(0x8c8c8c);
                self.sql_type = rgb(0x871094);
                self.sql_identifier = rgb(0x000000);
            }
            EditorThemeId::IdeaDark | EditorThemeId::JetbrainsDark => {
                self.sql_keyword = rgb(0xcf8e6d);
                self.sql_function = rgb(0x56a8f5);
                self.sql_string = rgb(0x6aab73);
                self.sql_number = rgb(0x2aacb8);
                self.sql_comment = rgb(0x7a7e85);
                self.sql_type = rgb(0xc77dbb);
                self.sql_identifier = rgb(0xbcbec4);
            }
            EditorThemeId::CursorLight | EditorThemeId::ClaudeLight if !dark => {
                self.sql_keyword = rgb(0x7c3aed);
                self.sql_function = rgb(0x2563eb);
                self.sql_string = rgb(0x15803d);
                self.sql_number = rgb(0xb45309);
                self.sql_comment = rgb(0x9ca3af);
                self.sql_type = rgb(0x0f766e);
                self.sql_identifier = rgb(0x0369a1);
            }
            _ => {
                self.sql_keyword = rgb(0xd97757);
                self.sql_function = rgb(0x79b8ff);
                self.sql_string = rgb(0x85e89d);
                self.sql_number = rgb(0xffab70);
                self.sql_comment = rgb(0x737373);
                self.sql_type = rgb(0xb392f0);
                self.sql_identifier = rgb(0x9ecbff);
            }
        }
    }

    /// Ported from `.dark` in `apps/desktop/src/styles/tokens.css`.
    pub fn dark() -> Self {
        let mut t = Self::base_dark();
        t.apply_ui_palette(UiPalette::Pearl, true);
        t
    }

    /// Ported from `:root` in `apps/desktop/src/styles/tokens.css`.
    pub fn light() -> Self {
        let mut t = Self::base_light();
        t.apply_ui_palette(UiPalette::Pearl, false);
        t
    }

    fn base_dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            is_dark: true,
            palette: UiPalette::Pearl,
            corner_style: CornerStyle::Large,
            layout_mode: LayoutMode::Classic,
            editor_theme: EditorThemeId::App,
            radius_sm: 6.0,
            radius_md: 6.0,
            radius_lg: 10.0,
            radius_xl: 14.0,
            ui_scale: 1.0,
            v1: v1_tokens(UiPalette::Pearl, true),
            bg_gutter: rgb(0x171719),
            bg_app: rgb(0x131416),
            bg_surface: rgb(0x1b1b1e),
            bg_sidebar: rgb(0x19191c),
            bg_elevated: rgb(0x2a2a2d),
            bg_editor: rgb(0x131416),
            bg_hover: rgb(0x2e2f33),
            bg_selected: rgb(0x22334b),
            bg_header: rgb(0x1b1b1e),
            bg_row_alt: rgb(0x17181b),
            bg_popover: rgb(0x1e1e20),

            border: rgba(0x6e6e7247),
            border_subtle: rgba(0x6e6e7226),
            border_focus: rgb(0x85868b),

            text_primary: rgb(0xd7d7db),
            text_secondary: rgb(0x97989d),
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
            editor: EditorChrome::from_tokens(&v1_tokens(UiPalette::Pearl, true), true),
            grid_types: DataGridTypeColors::dark(),
        }
    }

    fn base_light() -> Self {
        Self {
            mode: ThemeMode::Light,
            is_dark: false,
            palette: UiPalette::Pearl,
            corner_style: CornerStyle::Large,
            layout_mode: LayoutMode::Classic,
            editor_theme: EditorThemeId::App,
            radius_sm: 6.0,
            radius_md: 6.0,
            radius_lg: 10.0,
            radius_xl: 14.0,
            ui_scale: 1.0,
            v1: v1_tokens(UiPalette::Pearl, false),
            bg_gutter: rgb(0xf3f3f3),
            bg_app: rgb(0xffffff),
            bg_surface: rgb(0xffffff),
            bg_sidebar: rgb(0xfafafa),
            bg_elevated: rgb(0xf5f5f5),
            bg_editor: rgb(0xffffff),
            bg_hover: rgb(0xf5f5f5),
            bg_selected: rgb(0xe5effd),
            bg_header: rgb(0xfafafa),
            bg_row_alt: rgb(0xfafbfc),
            bg_popover: rgb(0xffffff),

            border: rgb(0xe5e5e5),
            border_subtle: rgb(0xf0f1f3),
            border_focus: rgb(0xa1a1a1),

            text_primary: rgb(0x0a0a0a),
            text_secondary: rgb(0x52525b),
            text_muted: rgb(0x737373),
            text_null: rgb(0xa1a1aa),

            primary_bg: rgb(0x171717),
            primary_fg: rgb(0xfafafa),
            accent: rgb(0x2563eb),
            accent_hover: rgb(0x1d4ed8),
            accent_soft: Hsla {
                h: 221.0 / 360.0,
                s: 0.83,
                l: 0.53,
                a: 0.12,
            },

            success: rgb(0x16a34a),
            success_bg: rgba(0x16a34a1f),
            warning: rgb(0xd97706),
            warning_bg: rgba(0xd9770624),
            danger: rgb(0xe7000b),
            danger_bg: rgba(0xe7000b1a),
            info: rgb(0x2563eb),

            sql_keyword: rgb(0x7c3aed),
            sql_function: rgb(0x2563eb),
            sql_string: rgb(0x15803d),
            sql_number: rgb(0xb45309),
            sql_comment: rgb(0x9ca3af),
            sql_type: rgb(0x0f766e),
            sql_identifier: rgb(0x0369a1),
            sql_operator: rgb(0x525252),
            editor: EditorChrome::from_tokens(&v1_tokens(UiPalette::Pearl, false), false),
            grid_types: DataGridTypeColors::light(),
        }
    }

    pub fn modal_backdrop(&self) -> Rgba {
        if self.is_dark {
            rgba(0x00000099)
        } else {
            rgba(0x00000040)
        }
    }
}

impl Default for DbxTheme {
    fn default() -> Self {
        Self::light()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_mode_cycles_light_dark_system() {
        assert_eq!(ThemeMode::Light.cycle(), ThemeMode::Dark);
        assert_eq!(ThemeMode::Dark.cycle(), ThemeMode::System);
        assert_eq!(ThemeMode::System.cycle(), ThemeMode::Light);
        assert!(ThemeMode::System.is_dark(true));
        assert!(!ThemeMode::System.is_dark(false));
    }

    #[test]
    fn all_14_palettes_and_20_editor_themes_resolve() {
        assert_eq!(UiPalette::ALL.len(), 14);
        assert_eq!(EditorThemeId::ALL.len(), 20);
        for &p in UiPalette::ALL {
            let t_light = DbxTheme::resolve(
                ThemeMode::Light,
                false,
                p,
                CornerStyle::Large,
                LayoutMode::Classic,
                EditorThemeId::App,
                100,
            );
            let t_dark = DbxTheme::resolve(
                ThemeMode::Dark,
                true,
                p,
                CornerStyle::None,
                LayoutMode::Separated,
                EditorThemeId::Nord,
                125,
            );
            assert!(!t_light.is_dark);
            assert!(t_dark.is_dark);
            assert_eq!(t_dark.radius_sm, 0.0);
            assert!((t_dark.ui_scale - 1.25).abs() < 0.001);
        }
    }
}
