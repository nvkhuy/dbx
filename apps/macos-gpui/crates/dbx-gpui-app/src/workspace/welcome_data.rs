//! Data for the V1 welcome dashboard, read from the storage V1 shares:
//! - Quick Start order: V1 `localStorage['dbx-recent-connection-ids-v1']` (`rankRecentConnections`).
//! - Query History: the SQL Library ranked like `rankSavedSqlHistory(files, { limit: 6 })`.
//! Opening a file mirrors `openSavedSqlFromWelcome` (+ `recordFileUsage`).

use std::collections::HashMap;

use dbx_core::persistence::saved_sql::{SavedSqlFile, SavedSqlFolder};
use gpui::{Context, SharedString};
use gpui_tokio::Tokio;

use super::DbxWorkspace;
use crate::core_bridge::DbxCoreGlobal;
use crate::welcome_view::WelcomeSqlItem;

const DAY_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;
const RECENCY_WINDOW_MS: f64 = 30.0 * DAY_MS;
const HISTORY_LIMIT: usize = 6;

fn timestamp_ms(value: Option<&str>) -> f64 {
    value
        .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
        .map(|t| t.timestamp_millis() as f64)
        .unwrap_or(0.0)
}

/// `savedSqlHistoryScore`.
fn history_score(file: &SavedSqlFile, now: f64) -> f64 {
    let open_count = file.open_count.max(0) as f64;
    let opened_at = timestamp_ms(file.opened_at.as_deref());
    let recency = if opened_at > 0.0 {
        (1.0 - (now - opened_at).max(0.0) / RECENCY_WINDOW_MS).max(0.0)
    } else {
        0.0
    };
    open_count * 1000.0 + recency * 999.0
}

/// `rankSavedSqlHistory` with no scope.
fn rank_saved_sql(files: &[SavedSqlFile], limit: usize) -> Vec<&SavedSqlFile> {
    let now = chrono::Utc::now().timestamp_millis() as f64;
    let mut ranked: Vec<(&SavedSqlFile, f64, f64, f64)> = files
        .iter()
        .map(|f| {
            (
                f,
                history_score(f, now),
                timestamp_ms(f.opened_at.as_deref()),
                timestamp_ms(Some(f.updated_at.as_str())),
            )
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then(b.2.total_cmp(&a.2))
            .then(b.3.total_cmp(&a.3))
            .then_with(|| a.0.name.to_lowercase().cmp(&b.0.name.to_lowercase()))
    });
    ranked.into_iter().take(limit).map(|r| r.0).collect()
}

fn folder_path(folders: &HashMap<&str, &SavedSqlFolder>, folder_id: Option<&str>) -> Option<String> {
    let mut parts = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut current = folder_id.and_then(|id| folders.get(id));
    while let Some(folder) = current {
        if !seen.insert(folder.id.as_str()) {
            break;
        }
        parts.insert(0, folder.name.clone());
        current = folder.parent_folder_id.as_deref().and_then(|id| folders.get(id));
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn parse_recent_ids(raw: Option<String>) -> Vec<String> {
    let ids: Vec<String> = raw
        .and_then(|r| serde_json::from_str::<Vec<serde_json::Value>>(&r).ok())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect();
    let mut out: Vec<String> = Vec::new();
    for id in ids {
        if !out.contains(&id) {
            out.push(id);
        }
        if out.len() == 5 {
            break;
        }
    }
    out
}

impl DbxWorkspace {
    /// Refresh the V1-backed welcome data (recent connections + SQL Library history).
    pub(super) fn refresh_welcome_v1_data(&self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let task = Tokio::spawn(cx, async move {
            let recent = parse_recent_ids(crate::v1_settings::v1_local_storage_get(
                "dbx-recent-connection-ids-v1",
            ));
            let library = state.storage.load_saved_sql_library_summary().await.ok();
            (recent, library)
        });
        cx.spawn(async move |this, cx| {
            let Ok((recent, library)) = task.await else {
                return;
            };
            let _ = this.update(cx, |ws, cx| {
                let items = library
                    .map(|lib| {
                        let folders: HashMap<&str, &SavedSqlFolder> =
                            lib.folders.iter().map(|f| (f.id.as_str(), f)).collect();
                        rank_saved_sql(&lib.files, HISTORY_LIMIT)
                            .into_iter()
                            .map(|file| WelcomeSqlItem {
                                id: file.id.clone(),
                                name: file.name.clone(),
                                connection_name: ws
                                    .connections
                                    .iter()
                                    .find(|c| c.id == file.connection_id)
                                    .map(|c| c.name.clone())
                                    .unwrap_or_else(|| "Unknown connection".into()),
                                database: Some(file.database.clone()).filter(|d| !d.is_empty()),
                                folder_name: folder_path(&folders, file.folder_id.as_deref()),
                                open_count: file.open_count,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                ws.welcome_view.update(cx, |w, cx| w.set_v1_library(recent, items, cx));
            });
        })
        .detach();
    }

    /// V1 `openConnectionQuery` (Quick Start row): a query tab on the connection's default
    /// database (`quickConnectionOpenTarget`), connecting in the background without expanding
    /// the sidebar. Workbench-only engines keep their dedicated surface.
    pub(super) fn open_connection_query(
        &mut self,
        config: dbx_core::models::connection::ConnectionConfig,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            config.db_type.as_str(),
            "mq" | "nacos" | "plugin" | "etcd" | "zookeeper" | "consul"
        ) {
            self.select_connection(config, cx);
            return;
        }
        self.active_connection_id = Some(config.id.clone());
        self.active_database = config
            .database
            .clone()
            .filter(|d| !d.trim().is_empty())
            .or_else(|| (config.db_type.as_str() == "postgres").then(|| "postgres".to_string()));
        self.active_schema = config.default_schema.clone().filter(|s| !s.trim().is_empty());
        self.add_sql_tab(config.name.clone(), None, "", cx);
        self.tree_connect_quiet(config, cx);
    }

    /// `openSavedSqlFromWelcome`: open the file in a query tab and record its usage.
    pub(super) fn open_saved_sql_from_welcome(&mut self, file_id: String, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let task = Tokio::spawn(cx, async move {
            let file = state.storage.load_saved_sql_file(&file_id).await.ok().flatten()?;
            let mut used = file.clone();
            used.open_count = used.open_count.max(0) + 1;
            used.opened_at = Some(chrono::Utc::now().to_rfc3339());
            let _ = state.storage.save_saved_sql_file(&used).await;
            Some(file)
        });
        cx.spawn(async move |this, cx| {
            let Ok(Some(file)) = task.await else {
                return;
            };
            let _ = this.update(cx, |ws, cx| {
                if ws.connections.iter().any(|c| c.id == file.connection_id) {
                    ws.active_connection_id = Some(file.connection_id.clone());
                    ws.active_database = Some(file.database.clone()).filter(|d| !d.is_empty());
                    ws.active_schema = file.schema.clone();
                }
                ws.add_sql_tab(file.name.clone(), None, &file.sql, cx);
                ws.show_toast(format!("Opened {}", file.name), cx);
                ws.status_message = SharedString::from(format!("Opened {}", file.name));
                ws.refresh_welcome_v1_data(cx);
            });
        })
        .detach();
    }
}
