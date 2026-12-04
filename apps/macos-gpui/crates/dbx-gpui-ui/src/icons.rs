use std::borrow::Cow;

use gpui::{AssetSource, Img, ObjectFit, Result, Rgba, SharedString, StyledImage, Svg, img, px, svg};

/// All built-in Lucide-style crisp vector UI icons embedded directly into the native binary
/// and rasterized into GPUI's `MetalAtlas` at Retina scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DbxIcon {
    Database,
    Table,
    Columns,
    Key,
    Play,
    Stop,
    Plus,
    Refresh,
    Search,
    Save,
    History,
    Bookmark,
    Sun,
    Moon,
    Edit,
    Trash,
    Copy,
    Download,
    ChevronRight,
    ChevronDown,
    Code,
    Sparkles,
    Undo,
    Redo,
    Check,
    X,
    Settings,
    PanelLeft,
    Home,
    FilePlus,
    Shield,
    Terminal,
    Layers,
    Activity,
    Lock,
    Braces,
    Sliders,
    ArrowLeftRight,
    GitCompare,
    Network,
    BarChart,
    Server,
    Upload,
    Folder,
    FolderPlus,
    FolderOpen,
}

impl DbxIcon {
    pub fn asset_path(self) -> &'static str {
        match self {
            Self::Database => "icons/database.svg",
            Self::Table => "icons/table.svg",
            Self::Columns => "icons/columns.svg",
            Self::Key => "icons/key.svg",
            Self::Play => "icons/play.svg",
            Self::Stop => "icons/stop.svg",
            Self::Plus => "icons/plus.svg",
            Self::Refresh => "icons/refresh.svg",
            Self::Search => "icons/search.svg",
            Self::Save => "icons/save.svg",
            Self::History => "icons/history.svg",
            Self::Bookmark => "icons/bookmark.svg",
            Self::Sun => "icons/sun.svg",
            Self::Moon => "icons/moon.svg",
            Self::Edit => "icons/edit.svg",
            Self::Trash => "icons/trash.svg",
            Self::Copy => "icons/copy.svg",
            Self::Download => "icons/download.svg",
            Self::ChevronRight => "icons/chevron-right.svg",
            Self::ChevronDown => "icons/chevron-down.svg",
            Self::Code => "icons/code.svg",
            Self::Sparkles => "icons/sparkles.svg",
            Self::Undo => "icons/undo.svg",
            Self::Redo => "icons/redo.svg",
            Self::Check => "icons/check.svg",
            Self::X => "icons/x.svg",
            Self::Settings => "icons/settings.svg",
            Self::PanelLeft => "icons/panel-left.svg",
            Self::Home => "icons/home.svg",
            Self::FilePlus => "icons/file-plus.svg",
            Self::Shield => "icons/shield.svg",
            Self::Terminal => "icons/terminal.svg",
            Self::Layers => "icons/layers.svg",
            Self::Activity => "icons/activity.svg",
            Self::Lock => "icons/lock.svg",
            Self::Braces => "icons/braces.svg",
            Self::Sliders => "icons/sliders.svg",
            Self::ArrowLeftRight => "icons/arrow-left-right.svg",
            Self::GitCompare => "icons/git-compare.svg",
            Self::Network => "icons/network.svg",
            Self::BarChart => "icons/bar-chart.svg",
            Self::Server => "icons/server.svg",
            Self::Upload => "icons/upload.svg",
            Self::Folder => "icons/folder.svg",
            Self::FolderPlus => "icons/folder-plus.svg",
            Self::FolderOpen => "icons/folder-open.svg",
        }
    }

    fn svg_bytes(path: &str) -> Option<&'static [u8]> {
        if let Some(db_bytes) = db_brand_asset_bytes(path) {
            return Some(db_bytes);
        }
        let content: &'static str = match path {
            "icons/database.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="12" cy="5" rx="9" ry="3"/><path d="M3 5V19A9 3 0 0 0 21 19V5"/><path d="M3 12A9 3 0 0 0 21 12"/></svg>"#,
            "icons/table.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 9h18"/><path d="M3 15h18"/><path d="M9 3v18"/></svg>"#,
            "icons/columns.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M12 3v18"/></svg>"#,
            "icons/key.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="7.5" cy="15.5" r="5.5"/><path d="m21 2-9.6 9.6"/><path d="m15.5 7.5 3 3L22 7l-3-3"/></svg>"#,
            "icons/play.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"><polygon points="6 3 20 12 6 21 6 3"/></svg>"#,
            "icons/stop.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor"><rect x="5" y="5" width="14" height="14" rx="2"/></svg>"#,
            "icons/plus.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M5 12h14"/><path d="M12 5v14"/></svg>"#,
            "icons/refresh.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M3 21v-5h5"/></svg>"#,
            "icons/search.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/></svg>"#,
            "icons/save.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7"/><path d="M7 3v4a1 1 0 0 0 1 1h7"/></svg>"#,
            "icons/history.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/></svg>"#,
            "icons/bookmark.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z"/></svg>"#,
            "icons/sun.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2"/><path d="M12 20v2"/><path d="m4.93 4.93 1.41 1.41"/><path d="m17.66 17.66 1.41 1.41"/><path d="M2 12h2"/><path d="M20 12h2"/><path d="m6.34 17.66-1.41 1.41"/><path d="m19.07 4.93-1.41 1.41"/></svg>"#,
            "icons/moon.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/></svg>"#,
            "icons/edit.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/></svg>"#,
            "icons/trash.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/></svg>"#,
            "icons/copy.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/></svg>"#,
            "icons/download.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" x2="12" y1="15" y2="3"/></svg>"#,
            "icons/chevron-right.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg>"#,
            "icons/chevron-down.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>"#,
            "icons/code.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>"#,
            "icons/sparkles.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l1.9 5.8L20 11l-6.1 2.2L12 19l-1.9-5.8L4 11l6.1-2.2z"/></svg>"#,
            "icons/undo.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7v6h6"/><path d="M21 17a9 9 0 0 0-9-9 9 9 0 0 0-6 2.3L3 13"/></svg>"#,
            "icons/redo.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 7v6h-6"/><path d="M3 17a9 9 0 0 1 9-9 9 9 0 0 1 6 2.3l3 2.7"/></svg>"#,
            "icons/check.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>"#,
            "icons/x.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>"#,
            "icons/settings.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>"#,
            "icons/panel-left.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/></svg>"#,
            "icons/home.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>"#,
            "icons/file-plus.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M9 15h6"/><path d="M12 18v-6"/></svg>"#,
            "icons/shield.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/></svg>"#,
            "icons/terminal.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" x2="20" y1="19" y2="19"/></svg>"#,
            "icons/layers.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 2 7 12 12 22 7 12 2"/><polyline points="2 17 12 22 22 17"/><polyline points="2 12 12 17 22 12"/></svg>"#,
            "icons/activity.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2"/></svg>"#,
            "icons/lock.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>"#,
            "icons/braces.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1"/><path d="M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1"/></svg>"#,
            "icons/sliders.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="4" x2="4" y1="21" y2="14"/><line x1="4" x2="4" y1="10" y2="3"/><line x1="12" x2="12" y1="21" y2="12"/><line x1="12" x2="12" y1="8" y2="3"/><line x1="20" x2="20" y1="21" y2="16"/><line x1="20" x2="20" y1="12" y2="3"/><line x1="2" x2="6" y1="14" y2="14"/><line x1="10" x2="14" y1="8" y2="8"/><line x1="18" x2="22" y1="16" y2="16"/></svg>"#,
            "icons/arrow-left-right.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M8 3 4 7l4 4"/><path d="M4 7h16"/><path d="m16 21 4-4-4-4"/><path d="M20 17H4"/></svg>"#,
            "icons/git-compare.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="18" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><path d="M13 6h3a2 2 0 0 1 2 2v7"/><path d="M11 18H8a2 2 0 0 1-2-2V9"/></svg>"#,
            "icons/network.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="16" y="16" width="6" height="6" rx="1"/><rect x="2" y="16" width="6" height="6" rx="1"/><rect x="9" y="2" width="6" height="6" rx="1"/><path d="M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3"/><path d="M12 12V8"/></svg>"#,
            "icons/bar-chart.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="12" x2="12" y1="20" y2="10"/><line x1="18" x2="18" y1="20" y2="4"/><line x1="6" x2="6" y1="20" y2="16"/></svg>"#,
            "icons/server.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="20" height="8" x="2" y="2" rx="2" ry="2"/><rect width="20" height="8" x="2" y="14" rx="2" ry="2"/><line x1="6" x2="6.01" y1="6" y2="6"/><line x1="6" x2="6.01" y1="18" y2="18"/></svg>"#,
            "icons/upload.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" x2="12" y1="3" y2="15"/></svg>"#,
            "icons/folder.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>"#,
            "icons/folder-plus.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 10v6"/><path d="M9 13h6"/><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>"#,
            "icons/folder-open.svg" => r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/></svg>"#,
            _ => return None,
        };
        Some(content.as_bytes())
    }
}

/// Official multi-color DBX brand SVG/PNG logos embedded directly into the native binary.
fn db_brand_asset_bytes(path: &str) -> Option<&'static [u8]> {
    match path {
        "db-icons/postgres.svg" => Some(include_bytes!("../assets/database/postgres.svg")),
        "db-icons/mysql.svg" => Some(include_bytes!("../assets/database/mysql.svg")),
        "db-icons/mariadb.svg" => Some(include_bytes!("../assets/database/mariadb.svg")),
        "db-icons/sqlite.svg" => Some(include_bytes!("../assets/database/sqlite.svg")),
        "db-icons/sqlserver.svg" => Some(include_bytes!("../assets/database/sqlserver.svg")),
        "db-icons/duckdb.svg" => Some(include_bytes!("../assets/database/duckdb.svg")),
        "db-icons/redis.svg" => Some(include_bytes!("../assets/database/redis.svg")),
        "db-icons/mongodb.svg" => Some(include_bytes!("../assets/database/mongodb.svg")),
        "db-icons/clickhouse.svg" => Some(include_bytes!("../assets/database/clickhouse.svg")),
        "db-icons/oracle.svg" => Some(include_bytes!("../assets/database/oracle.svg")),
        "db-icons/elasticsearch.svg" => Some(include_bytes!("../assets/database/elasticsearch.svg")),
        "db-icons/meilisearch.svg" => Some(include_bytes!("../assets/database/meilisearch.svg")),
        "db-icons/solr.svg" => Some(include_bytes!("../assets/database/solr.svg")),
        "db-icons/qdrant.svg" => Some(include_bytes!("../assets/database/qdrant.svg")),
        "db-icons/milvus.png" => Some(include_bytes!("../assets/database/milvus.png")),
        "db-icons/weaviate.svg" => Some(include_bytes!("../assets/database/weaviate.svg")),
        "db-icons/chromadb.svg" => Some(include_bytes!("../assets/database/chromadb.svg")),
        "db-icons/etcd.svg" => Some(include_bytes!("../assets/database/etcd.svg")),
        "db-icons/consul.svg" => Some(include_bytes!("../assets/database/consul.svg")),
        "db-icons/zookeeper.svg" => Some(include_bytes!("../assets/database/zookeeper.svg")),
        "db-icons/nacos.png" => Some(include_bytes!("../assets/database/nacos.png")),
        "db-icons/kafka.svg" => Some(include_bytes!("../assets/database/kafka.svg")),
        "db-icons/rabbitmq.svg" => Some(include_bytes!("../assets/database/rabbitmq.svg")),
        "db-icons/rocketmq.svg" => Some(include_bytes!("../assets/database/rocketmq.svg")),
        "db-icons/mqtt.svg" => Some(include_bytes!("../assets/database/mqtt.svg")),
        "db-icons/cockroachdb.svg" => Some(include_bytes!("../assets/database/cockroachdb.svg")),
        "db-icons/cassandra.svg" => Some(include_bytes!("../assets/database/cassandra.svg")),
        "db-icons/dynamodb.svg" => Some(include_bytes!("../assets/database/dynamodb.svg")),
        "db-icons/snowflake.svg" => Some(include_bytes!("../assets/database/snowflake.svg")),
        "db-icons/bigquery.svg" => Some(include_bytes!("../assets/database/bigquery.svg")),
        "db-icons/neo4j.svg" => Some(include_bytes!("../assets/database/neo4j.svg")),
        "db-icons/influxdb.svg" => Some(include_bytes!("../assets/database/influxdb.svg")),
        "db-icons/hbase.svg" => Some(include_bytes!("../assets/database/hbase.svg")),
        "db-icons/dolt.svg" => Some(include_bytes!("../assets/database/dolt.svg")),
        _ => None,
    }
}

/// Resolve a database type key (e.g. `"postgres"`, `"rabbitmq"`, `"kafka"`, `"mongodb"`) to its embedded asset path.
pub fn db_logo_asset_path(key: &str) -> &'static str {
    match key.to_ascii_lowercase().as_str() {
        "postgres" | "postgresql" | "pg" => "db-icons/postgres.svg",
        "mysql" => "db-icons/mysql.svg",
        "mariadb" => "db-icons/mariadb.svg",
        "sqlite" | "sqlite3" => "db-icons/sqlite.svg",
        "sqlserver" | "mssql" => "db-icons/sqlserver.svg",
        "duckdb" => "db-icons/duckdb.svg",
        "redis" | "valkey" => "db-icons/redis.svg",
        "mongodb" | "mongo" => "db-icons/mongodb.svg",
        "clickhouse" => "db-icons/clickhouse.svg",
        "oracle" => "db-icons/oracle.svg",
        "elasticsearch" | "opensearch" => "db-icons/elasticsearch.svg",
        "meilisearch" => "db-icons/meilisearch.svg",
        "solr" => "db-icons/solr.svg",
        "qdrant" => "db-icons/qdrant.svg",
        "milvus" => "db-icons/milvus.png",
        "weaviate" => "db-icons/weaviate.svg",
        "chromadb" => "db-icons/chromadb.svg",
        "etcd" => "db-icons/etcd.svg",
        "consul" => "db-icons/consul.svg",
        "zookeeper" => "db-icons/zookeeper.svg",
        "nacos" => "db-icons/nacos.png",
        "kafka" | "mq" => "db-icons/kafka.svg",
        "rabbitmq" => "db-icons/rabbitmq.svg",
        "rocketmq" => "db-icons/rocketmq.svg",
        "mqtt" => "db-icons/mqtt.svg",
        "cockroach" | "cockroachdb" => "db-icons/cockroachdb.svg",
        "cassandra" => "db-icons/cassandra.svg",
        "dynamodb" => "db-icons/dynamodb.svg",
        "snowflake" => "db-icons/snowflake.svg",
        "bigquery" => "db-icons/bigquery.svg",
        "neo4j" => "db-icons/neo4j.svg",
        "influxdb" => "db-icons/influxdb.svg",
        "hbase" => "db-icons/hbase.svg",
        "dolt" => "db-icons/dolt.svg",
        _ => "db-icons/postgres.svg",
    }
}

/// Render an authentic full-color database brand logo at the given pixel size.
/// V1 `DatabaseIcon.vue`: an `object-contain` logo in a `size_px` box, visually scaled
/// (`transform: scale(1.35)`, impala 1.55, solr 1.02) without changing layout.
pub fn database_icon(key: &str, size_px: f32) -> gpui::Div {
    use gpui::{ParentElement as _, Styled as _};
    let scale = match key.to_ascii_lowercase().as_str() {
        "impala" => 1.55,
        "solr" => 1.02,
        _ => 1.35,
    };
    let inner = size_px * scale;
    let offset = (size_px - inner) / 2.0;
    gpui::div().relative().flex_shrink_0().size(px(size_px)).child(
        img(db_logo_asset_path(key))
            .absolute()
            .left(px(offset))
            .top(px(offset))
            .size(px(inner))
            .object_fit(ObjectFit::Contain),
    )
}

pub fn db_logo(key: &str, size_px: f32) -> Img {
    use gpui::Styled as _;
    img(db_logo_asset_path(key))
        .size(px(size_px))
        .object_fit(ObjectFit::Contain)
        .flex_shrink_0()
}

/// Render a crisp Metal-rasterized monochrome SVG UI icon at the given pixel size and tint color.
pub fn icon(kind: DbxIcon, size_px: f32, color: Rgba) -> Svg {
    use gpui::Styled as _;
    svg()
        .path(kind.asset_path())
        .size(px(size_px))
        .text_color(color)
        .flex_shrink_0()
}

/// Render a V1 Lucide icon by its kebab-case name (e.g. `"database-zap"`), exactly as
/// `@lucide/vue` draws it in V1. Names come from `scripts/gen_lucide.py`.
pub fn lucide(name: &str, size_px: f32, color: Rgba) -> Svg {
    use gpui::Styled as _;
    svg()
        .path(SharedString::from(format!("lucide/{name}.svg")))
        .size(px(size_px))
        .text_color(color)
        .flex_shrink_0()
}

/// AssetSource supplying DBX's embedded Lucide UI icons & multi-color Database brand logos to GPUI.
pub struct DbxAssets;

impl AssetSource for DbxAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(DbxIcon::svg_bytes(path)
            .or_else(|| crate::lucide_assets::lucide_svg_bytes(path))
            .or_else(|| crate::badge_assets::sidebar_badge_svg_bytes(path))
            .map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
}
