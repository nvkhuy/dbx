//! Shared V1 settings persisted in `dbx.db`, read and written exactly like the V1 Vue app.
//!
//! - Appearance (`themeMode`, `themePalette`, `cornerStyle`, `locale`) lives in
//!   `app_settings.settings_json.app_appearance` (`Storage::load_app_appearance_settings`).
//! - Editor/workspace settings live in `app_state['editor_settings']` as the camelCase
//!   `EditorSettings` object from `apps/desktop/src/stores/settingsStore.ts`.
//!
//! GPUI only models the keys it renders. Saving merges into the stored JSON object so that
//! every key V1 owns (and GPUI does not yet model) survives a round trip.

use std::sync::Arc;

use dbx_core::connection::AppState;
use dbx_core::storage::{AppAppearanceSettings, AppAppearanceSettingsPatch};
use gpui::Global;
use serde::{Deserialize, Serialize};

use crate::core_bridge::GpuiWorkspacePrefs;

/// Subset of V1 `EditorSettings` with V1 `DEFAULT_EDITOR_SETTINGS` defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct V1EditorSettings {
    pub app_layout: String,
    pub tab_placement: String,
    pub tab_layout: String,
    pub tab_max_width: u32,
    pub compact_tab_title: bool,
    pub colorize_connection_tabs: bool,
    pub colorize_connection_tabs_scope: String,
    pub welcome_page_mode: String,
    pub font_family: String,
    pub font_size: f32,
    pub ui_font_family: String,
    pub ui_scale: f32,
    pub table_font_family: String,
    pub table_font_size: f32,
    pub show_line_numbers: bool,
    pub word_wrap: bool,
    pub page_size: u32,
    pub colorize_data_grid_cell_types: bool,
    pub sidebar_activation: String,
    pub sidebar_font_size: f32,
    pub sidebar_indent: f32,
    pub sidebar_density: String,
    pub sidebar_hover_enabled: bool,
    pub sidebar_hover_delay: u32,
    pub sidebar_show_connection_endpoints: bool,
    pub sidebar_object_info_mode: String,
    pub sidebar_connection_icon_style: String,
    pub sidebar_global_search_local: bool,
    pub open_tabs_restore_mode: String,
    pub font_smoothing: bool,
    /// Editor theme key (`app` follows the UI palette).
    pub theme: String,
    pub show_insert_value_hints: bool,
    pub sql_semantic_diagnostics_mode: String,
}

impl Default for V1EditorSettings {
    fn default() -> Self {
        Self {
            app_layout: "classic".into(),
            tab_placement: "top".into(),
            tab_layout: "scroll".into(),
            tab_max_width: 0,
            compact_tab_title: true,
            colorize_connection_tabs: true,
            colorize_connection_tabs_scope: "all".into(),
            welcome_page_mode: "workspace".into(),
            font_family: "'Fira Code', 'Cascadia Code', 'JetBrains Mono', ui-monospace, SFMono-Regular, \"SF Mono\", Menlo, monospace".into(),
            font_size: 13.0,
            ui_font_family: "\"Geist Variable\", system-ui, sans-serif".into(),
            ui_scale: 1.0,
            table_font_family: "\"Geist Variable Tabular\", \"Geist Variable\", sans-serif".into(),
            table_font_size: 13.0,
            show_line_numbers: true,
            word_wrap: false,
            page_size: 100,
            colorize_data_grid_cell_types: false,
            sidebar_activation: "single".into(),
            sidebar_font_size: 14.0,
            sidebar_indent: 16.0,
            sidebar_density: "default".into(),
            sidebar_hover_enabled: true,
            sidebar_hover_delay: 300,
            sidebar_show_connection_endpoints: false,
            sidebar_object_info_mode: "comment-inline".into(),
            sidebar_connection_icon_style: "badge".into(),
            sidebar_global_search_local: false,
            open_tabs_restore_mode: "all".into(),
            font_smoothing: false,
            theme: "app".into(),
            show_insert_value_hints: true,
            sql_semantic_diagnostics_mode: "auto".into(),
        }
    }
}

impl V1EditorSettings {
    pub fn is_separated(&self) -> bool {
        self.app_layout == "separated"
    }
}

/// Appearance + editor settings snapshot shared with V1.
#[derive(Clone, Debug, Default)]
pub struct V1SharedSettings {
    pub appearance: AppAppearanceSettings,
    pub editor: V1EditorSettings,
    /// Raw stored editor settings object (kept to merge unknown V1 keys on save).
    pub editor_raw: serde_json::Map<String, serde_json::Value>,
}

impl V1SharedSettings {
    pub fn theme_mode_key(&self) -> &str {
        self.appearance.theme_mode.as_deref().unwrap_or("light")
    }
    pub fn palette_key(&self) -> &str {
        self.appearance.theme_palette.as_deref().unwrap_or("pearl")
    }
    pub fn corner_key(&self) -> &str {
        self.appearance.corner_style.as_deref().unwrap_or("large")
    }
}

/// V1 settings loaded synchronously before the first window opens (no theme flash).
pub struct V1SettingsGlobal(pub V1SharedSettings);

impl Global for V1SettingsGlobal {}

impl V1SharedSettings {
    /// Copy V1 values into the GPUI prefs that the existing views read.
    pub fn apply_to_prefs(&self, prefs: &mut GpuiWorkspacePrefs) {
        let e = &self.editor;
        prefs.ui_palette = self.palette_key().to_string();
        prefs.corner_style = self.corner_key().to_string();
        prefs.layout_mode = if e.is_separated() { "separated" } else { "classic" }.to_string();
        prefs.floating_panels = e.is_separated();
        prefs.welcome_page_mode = e.welcome_page_mode.clone();
        prefs.editor_font_size = e.font_size.round().clamp(8.0, 40.0) as u16;
        prefs.show_line_numbers = e.show_line_numbers;
        prefs.word_wrap = e.word_wrap;
        prefs.ui_scale_pct = (e.ui_scale * 100.0).round().clamp(75.0, 175.0) as u16;
        prefs.cell_color_coding = e.colorize_data_grid_cell_types;
        prefs.sidebar_activation = e.sidebar_activation.clone();
        prefs.sidebar_hover_reveal = e.sidebar_hover_enabled;
        prefs.editor_theme = e.theme.clone();
        prefs.result_page_size = (e.page_size as usize).clamp(1, 1_000_000);
        prefs.v1_insert_value_hints = e.show_insert_value_hints;
        prefs.v1_semantic_diagnostics = e.sql_semantic_diagnostics_mode == "enabled";
    }

    /// Fold GPUI prefs edits back into the V1 model before saving.
    pub fn update_from_prefs(&mut self, prefs: &GpuiWorkspacePrefs, theme_mode: &str) {
        self.appearance.theme_mode = Some(theme_mode.to_string());
        self.appearance.theme_palette = Some(prefs.ui_palette.clone());
        self.appearance.corner_style = Some(prefs.corner_style.clone());
        let e = &mut self.editor;
        e.app_layout = if prefs.layout_mode == "separated" { "separated" } else { "classic" }.to_string();
        e.welcome_page_mode = prefs.welcome_page_mode.clone();
        e.font_size = prefs.editor_font_size as f32;
        e.show_line_numbers = prefs.show_line_numbers;
        e.word_wrap = prefs.word_wrap;
        e.ui_scale = prefs.ui_scale_pct as f32 / 100.0;
        e.colorize_data_grid_cell_types = prefs.cell_color_coding;
        e.sidebar_activation = prefs.sidebar_activation.clone();
        e.sidebar_hover_enabled = prefs.sidebar_hover_reveal;
        e.show_insert_value_hints = prefs.v1_insert_value_hints;
        e.page_size = prefs.result_page_size.min(1_000_000) as u32;
        e.sql_semantic_diagnostics_mode = if prefs.v1_semantic_diagnostics { "enabled" } else { "disabled" }.into();
        e.theme = if prefs.editor_theme == "auto" { "app".into() } else { prefs.editor_theme.clone() };
    }
}

pub async fn load_v1_shared_settings(state: &Arc<AppState>) -> V1SharedSettings {
    let appearance = state
        .storage
        .load_app_appearance_settings()
        .await
        .unwrap_or_default();
    let editor_raw = match state.storage.load_editor_settings().await {
        Ok(Some(serde_json::Value::Object(map))) => map,
        _ => serde_json::Map::new(),
    };
    let editor = serde_json::from_value::<V1EditorSettings>(serde_json::Value::Object(
        editor_raw.clone(),
    ))
    .unwrap_or_default();
    V1SharedSettings {
        appearance,
        editor,
        editor_raw,
    }
}

/// Persist the appearance fields GPUI controls (same patch API V1 uses).
pub async fn save_v1_appearance(
    state: &Arc<AppState>,
    theme_mode: &str,
    theme_palette: &str,
    corner_style: &str,
) -> Result<(), String> {
    let patch = AppAppearanceSettingsPatch {
        theme_mode: Some(theme_mode.to_string()),
        theme_palette: Some(theme_palette.to_string()),
        corner_style: Some(corner_style.to_string()),
        ..Default::default()
    };
    state.storage.update_app_appearance_settings(&patch).await
}

/// Merge GPUI-modelled editor settings into the stored V1 object and save it.
pub async fn save_v1_editor_settings(
    state: &Arc<AppState>,
    editor: &V1EditorSettings,
) -> Result<(), String> {
    let mut merged = match state.storage.load_editor_settings().await? {
        Some(serde_json::Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    };
    if let serde_json::Value::Object(ours) =
        serde_json::to_value(editor).map_err(|e| e.to_string())?
    {
        for (k, v) in ours {
            merged.insert(k, v);
        }
    }
    state
        .storage
        .save_editor_settings(&serde_json::Value::Object(merged))
        .await
}

/// Read a value V1 keeps in its WebView `localStorage` (e.g. `dbx-sidebar-width`), read-only.
/// WebKit stores values as UTF-16LE blobs in `LocalStorage/localstorage.sqlite3`.
pub fn v1_local_storage_get(key: &str) -> Option<String> {
    let root = dirs::home_dir()?.join("Library/WebKit/com.dbx.app/WebsiteData/Default");
    let mut stack = vec![root];
    let mut db_path = None;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().is_some_and(|n| n == "localstorage.sqlite3") {
                db_path = Some(path);
            }
        }
    }
    let conn = rusqlite::Connection::open_with_flags(
        db_path?,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let blob: Vec<u8> = conn
        .query_row("SELECT value FROM ItemTable WHERE key = ?1", [key], |row| row.get(0))
        .ok()?;
    let units: Vec<u16> = blob.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16(&units).ok()
}

/// V1 `usePanelResize` sidebar width (`restoredPanelWidth("dbx-sidebar-width", 260)`).
pub fn v1_sidebar_width() -> f32 {
    v1_local_storage_get("dbx-sidebar-width")
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|w| w.is_finite() && *w > 0.0)
        .unwrap_or(260.0)
        .max(240.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_v1_camel_case_and_keeps_defaults() {
        let raw = serde_json::json!({
            "appLayout": "separated",
            "sidebarFontSize": 15,
            "unknownV1Key": true
        });
        let s: V1EditorSettings = serde_json::from_value(raw).unwrap();
        assert!(s.is_separated());
        assert_eq!(s.sidebar_font_size, 15.0);
        assert_eq!(s.sidebar_indent, 16.0);
        assert_eq!(s.tab_placement, "top");
    }
}
