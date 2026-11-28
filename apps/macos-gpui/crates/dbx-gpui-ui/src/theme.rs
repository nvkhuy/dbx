use gpui::{Hsla, Pixels, Rgba, px, rgb, rgba};
use serde::{Deserialize, Serialize};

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

    pub fn radii(self) -> (f32, f32, f32) {
        match self {
            Self::None => (0.0, 0.0, 0.0),
            Self::Small => (4.0, 6.0, 6.0),
            Self::Large => (6.0, 10.0, 14.0),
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
    pub ui_scale: f32,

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

    // 9 Data Grid Type Colors
    pub grid_types: DataGridTypeColors,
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
        let (r_sm, r_md, r_lg) = corner_style.radii();
        t.radius_sm = r_sm;
        t.radius_md = r_md;
        t.radius_lg = r_lg;
        t.ui_scale = (ui_scale_pct.clamp(75, 175) as f32) / 100.0;

        t.apply_ui_palette(palette, dark);
        t.apply_editor_theme(editor_theme, dark);
        t
    }

    fn apply_ui_palette(&mut self, palette: UiPalette, dark: bool) {
        match (palette, dark) {
            (UiPalette::Pearl, _) => {}
            (UiPalette::Mist, false) => {
                self.bg_app = rgb(0xfafbfd);
                self.bg_sidebar = rgb(0xeff2f6);
                self.bg_gutter = rgb(0xe5eaf1);
                self.bg_header = rgb(0xeceff5);
                self.bg_elevated = rgb(0xedf1f6);
                self.bg_hover = rgb(0xe2e9f2);
                self.border = rgb(0xd0d7e0);
                self.accent = rgb(0x2e5fa6);
                self.accent_hover = rgb(0x244c87);
                self.border_focus = rgb(0x6e809a);
            }
            (UiPalette::Mist, true) => {
                self.bg_app = rgb(0x1f2125);
                self.bg_editor = rgb(0x212429);
                self.bg_sidebar = rgb(0x22252a);
                self.bg_gutter = rgb(0x1b1e22);
                self.bg_header = rgb(0x272b31);
                self.bg_surface = rgb(0x26292e);
                self.bg_hover = rgb(0x373c45);
                self.accent = rgb(0x9db1cd);
                self.accent_hover = rgb(0xb3c4dc);
                self.border_focus = rgb(0x8a94a4);
            }
            (UiPalette::Graphite, false) => {
                self.bg_app = rgb(0xf9fafc);
                self.bg_sidebar = rgb(0xebeef3);
                self.bg_gutter = rgb(0xe0e5ed);
                self.bg_header = rgb(0xe8ecf2);
                self.bg_hover = rgb(0xe2e6ec);
                self.border = rgb(0xd2d7e0);
                self.accent = rgb(0x48505d);
                self.accent_hover = rgb(0x373e49);
                self.border_focus = rgb(0x747d8b);
            }
            (UiPalette::Graphite, true) => {
                self.bg_app = rgb(0x1e2024);
                self.bg_editor = rgb(0x202227);
                self.bg_sidebar = rgb(0x212328);
                self.bg_gutter = rgb(0x1b1d21);
                self.bg_header = rgb(0x26292f);
                self.bg_hover = rgb(0x373a42);
                self.accent = rgb(0xaeb5c0);
                self.accent_hover = rgb(0xc4cad4);
                self.border_focus = rgb(0x8a919e);
            }
            (UiPalette::Cobalt, false) => {
                self.bg_app = rgb(0xf7fafd);
                self.bg_sidebar = rgb(0xe8eff8);
                self.bg_gutter = rgb(0xdae5f3);
                self.bg_header = rgb(0xe4ecf7);
                self.bg_hover = rgb(0xd8e5f6);
                self.border = rgb(0xc8d4e5);
                self.accent = rgb(0x2b63b7);
                self.accent_hover = rgb(0x214e94);
                self.border_focus = rgb(0x5577a5);
            }
            (UiPalette::Cobalt, true) => {
                self.bg_app = rgb(0x191f2a);
                self.bg_editor = rgb(0x1b222e);
                self.bg_sidebar = rgb(0x1c2330);
                self.bg_gutter = rgb(0x161c26);
                self.bg_header = rgb(0x202836);
                self.bg_hover = rgb(0x313e52);
                self.accent = rgb(0x89addf);
                self.accent_hover = rgb(0xa2c0ea);
                self.border_focus = rgb(0x859ab8);
            }
            (UiPalette::Sage, false) => {
                self.bg_app = rgb(0xf8faf8);
                self.bg_sidebar = rgb(0xebf2ee);
                self.bg_gutter = rgb(0xdde9e3);
                self.bg_header = rgb(0xe7efeb);
                self.bg_hover = rgb(0xdbeae3);
                self.border = rgb(0xcbd9d3);
                self.accent = rgb(0x3a7b6a);
                self.accent_hover = rgb(0x2d6254);
                self.border_focus = rgb(0x588777);
            }
            (UiPalette::Sage, true) => {
                self.bg_app = rgb(0x1b2321);
                self.bg_editor = rgb(0x1d2623);
                self.bg_sidebar = rgb(0x1e2724);
                self.bg_gutter = rgb(0x181f1d);
                self.bg_header = rgb(0x222d29);
                self.bg_hover = rgb(0x32413c);
                self.accent = rgb(0x8ab8a9);
                self.accent_hover = rgb(0xa2cbbd);
                self.border_focus = rgb(0x849f95);
            }
            (UiPalette::Amber, false) => {
                self.bg_app = rgb(0xfffcf2);
                self.bg_sidebar = rgb(0xf7eed5);
                self.bg_gutter = rgb(0xebdbb5);
                self.bg_header = rgb(0xf4e9cb);
                self.bg_hover = rgb(0xefdbae);
                self.border = rgb(0xe0cfa8);
                self.accent = rgb(0x955f1c);
                self.accent_hover = rgb(0x784c15);
                self.border_focus = rgb(0xa6772f);
            }
            (UiPalette::Amber, true) => {
                self.bg_app = rgb(0x25221b);
                self.bg_editor = rgb(0x27241c);
                self.bg_sidebar = rgb(0x29251d);
                self.bg_gutter = rgb(0x201d17);
                self.bg_header = rgb(0x302b21);
                self.bg_hover = rgb(0x473d2b);
                self.accent = rgb(0xd5a94b);
                self.accent_hover = rgb(0xe1bc6b);
                self.border_focus = rgb(0xb99754);
            }
            (UiPalette::Blush, false) => {
                self.bg_app = rgb(0xfff8fb);
                self.bg_sidebar = rgb(0xf6e8ef);
                self.bg_gutter = rgb(0xefd5e2);
                self.bg_header = rgb(0xf4e2eb);
                self.bg_hover = rgb(0xefd5e2);
                self.border = rgb(0xe2cad6);
                self.accent = rgb(0xb8567b);
                self.accent_hover = rgb(0x9a4263);
                self.border_focus = rgb(0xbc6f8d);
            }
            (UiPalette::Blush, true) => {
                self.bg_app = rgb(0x261d22);
                self.bg_editor = rgb(0x281f24);
                self.bg_sidebar = rgb(0x2c2227);
                self.bg_gutter = rgb(0x20181c);
                self.bg_header = rgb(0x34282e);
                self.bg_hover = rgb(0x493740);
                self.accent = rgb(0xdf8aa8);
                self.accent_hover = rgb(0xe9a3bc);
                self.border_focus = rgb(0xc27792);
            }
            (UiPalette::Vscode, false) => {
                self.bg_sidebar = rgb(0xf3f3f3);
                self.bg_gutter = rgb(0xdddddd);
                self.accent = rgb(0x007acc);
                self.accent_hover = rgb(0x005fa3);
                self.border_focus = rgb(0x007acc);
            }
            (UiPalette::Vscode, true) => {
                self.bg_app = rgb(0x1e1e1e);
                self.bg_editor = rgb(0x1e1e1e);
                self.bg_sidebar = rgb(0x252526);
                self.bg_header = rgb(0x2d2d2d);
                self.accent = rgb(0x3794ff);
                self.accent_hover = rgb(0x5aa8ff);
                self.border_focus = rgb(0x007fd4);
            }
            (UiPalette::Idea, false) => {
                self.bg_sidebar = rgb(0xf2f2f2);
                self.accent = rgb(0x3574f0);
                self.accent_hover = rgb(0x265fd4);
                self.border_focus = rgb(0x3574f0);
            }
            (UiPalette::Idea, true) => {
                self.bg_app = rgb(0x2b2b2b);
                self.bg_editor = rgb(0x2b2b2b);
                self.bg_sidebar = rgb(0x3c3f41);
                self.bg_header = rgb(0x3c3f41);
                self.accent = rgb(0x548af7);
                self.accent_hover = rgb(0x6e9df9);
                self.border_focus = rgb(0x548af7);
            }
            (UiPalette::Xcode, false) => {
                self.bg_sidebar = rgb(0xf5f5f7);
                self.accent = rgb(0x007aff);
                self.accent_hover = rgb(0x0062cc);
                self.border_focus = rgb(0x007aff);
            }
            (UiPalette::Xcode, true) => {
                self.bg_app = rgb(0x1f1f24);
                self.bg_editor = rgb(0x1f1f24);
                self.bg_sidebar = rgb(0x26262c);
                self.accent = rgb(0x0a84ff);
                self.accent_hover = rgb(0x3a9cff);
                self.border_focus = rgb(0x0a84ff);
            }
            (UiPalette::Jetbrains, false) => {
                self.bg_sidebar = rgb(0xf7f8fa);
                self.accent = rgb(0x3574f0);
                self.accent_hover = rgb(0x255fd4);
                self.border_focus = rgb(0x3574f0);
            }
            (UiPalette::Jetbrains, true) => {
                self.bg_app = rgb(0x1e1f22);
                self.bg_editor = rgb(0x1e1f22);
                self.bg_sidebar = rgb(0x2b2d30);
                self.bg_header = rgb(0x2b2d30);
                self.accent = rgb(0x548af7);
                self.accent_hover = rgb(0x6e9df9);
                self.border_focus = rgb(0x548af7);
            }
            (UiPalette::Cursor, false) => {
                self.bg_sidebar = rgb(0xf7f7f8);
                self.accent = rgb(0x7c3aed);
                self.accent_hover = rgb(0x6d28d9);
                self.border_focus = rgb(0x7c3aed);
            }
            (UiPalette::Cursor, true) => {
                self.bg_app = rgb(0x18181b);
                self.bg_editor = rgb(0x18181b);
                self.bg_sidebar = rgb(0x1e1e22);
                self.accent = rgb(0x8b5cf6);
                self.accent_hover = rgb(0xa78bfa);
                self.border_focus = rgb(0x8b5cf6);
            }
            (UiPalette::Claude, false) => {
                self.bg_app = rgb(0xfaf9f5);
                self.bg_sidebar = rgb(0xf3f1ea);
                self.bg_header = rgb(0xf0ede4);
                self.border = rgb(0xe4dfd3);
                self.accent = rgb(0xc96442);
                self.accent_hover = rgb(0xb05334);
                self.border_focus = rgb(0xc96442);
            }
            (UiPalette::Claude, true) => {
                self.bg_app = rgb(0x262624);
                self.bg_editor = rgb(0x262624);
                self.bg_sidebar = rgb(0x1f1f1d);
                self.bg_header = rgb(0x2c2b28);
                self.accent = rgb(0xd97757);
                self.accent_hover = rgb(0xe68c6e);
                self.border_focus = rgb(0xd97757);
            }
            (UiPalette::Custom, false) => {
                self.accent = rgb(0x4f46e5);
                self.accent_hover = rgb(0x4338ca);
                self.border_focus = rgb(0x4f46e5);
            }
            (UiPalette::Custom, true) => {
                self.accent = rgb(0x818cf8);
                self.accent_hover = rgb(0xa5b4fc);
                self.border_focus = rgb(0x818cf8);
            }
        }
    }

    fn apply_editor_theme(&mut self, editor_theme: EditorThemeId, dark: bool) {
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
                self.sql_keyword = rgb(0xad3da4);
                self.sql_function = rgb(0x3e8087);
                self.sql_string = rgb(0xd12f1b);
                self.sql_number = rgb(0x272ad8);
                self.sql_comment = rgb(0x707f8c);
                self.sql_type = rgb(0x4b21b0);
                self.sql_identifier = rgb(0x0f68a0);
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
            ui_scale: 1.0,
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
            grid_types: DataGridTypeColors::dark(),
        }
    }

    /// Ported from `:root` in `apps/desktop/src/styles/tokens.css`.
    pub fn light() -> Self {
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
            ui_scale: 1.0,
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
