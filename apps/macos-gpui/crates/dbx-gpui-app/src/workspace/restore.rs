//! Restore V1's persisted workspace tabs (`app_state['open_tabs']`, written by V1
//! `queryStore` with `openTabsRestoreMode`). Data tabs come back in V1's "Table data needs to
//! be reloaded" state; query tabs keep their SQL. The active tab's connection is connected and
//! its schema revealed in the sidebar, as V1 does on launch.

use gpui::Context;
use gpui_tokio::Tokio;
use serde_json::Value;

use super::DbxWorkspace;
use super::sidebar::RevealTarget;
use crate::core_bridge::DbxCoreGlobal;

impl DbxWorkspace {
    /// Called once, after the first successful connection load.
    pub(super) fn restore_v1_open_tabs(&mut self, cx: &mut Context<Self>) {
        if self.tabs_restored {
            return;
        }
        self.tabs_restored = true;
        if self.v1_open_tabs_restore_mode == "none" {
            return;
        }
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let task = Tokio::spawn(cx, async move { state.storage.load_open_tabs_state().await });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(saved))) = task.await else {
                return;
            };
            let _ = this.update(cx, |ws, cx| ws.apply_v1_open_tabs(&saved, cx));
        })
        .detach();
    }

    fn apply_v1_open_tabs(&mut self, saved: &Value, cx: &mut Context<Self>) {
        let Some(tabs) = saved.get("tabs").and_then(Value::as_array) else {
            return;
        };
        let active_id = saved.get("activeTabId").and_then(Value::as_str).unwrap_or_default();
        let str_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let mut active_index = None;
        let mut active_target: Option<RevealTarget> = None;
        let (prev_conn, prev_db, prev_schema) = (
            self.active_connection_id.clone(),
            self.active_database.clone(),
            self.active_schema.clone(),
        );

        for tab in tabs {
            let Some(conn_id) = str_of(tab, "connectionId") else {
                continue;
            };
            if !self.connections.iter().any(|c| c.id == conn_id) {
                continue;
            }
            let database = str_of(tab, "database").unwrap_or_default();
            let schema = str_of(tab, "schema").filter(|s| !s.is_empty());
            let mode = str_of(tab, "mode").unwrap_or_else(|| "query".into());
            let title = str_of(tab, "title").unwrap_or_else(|| "Query".into());
            let id = str_of(tab, "id").unwrap_or_default();

            // Point the single active context at the tab so the existing tab builders use it.
            self.active_connection_id = Some(conn_id.clone());
            self.active_database = Some(database.clone()).filter(|d| !d.is_empty());
            self.active_schema = schema.clone();

            let before = self.tabs.len();
            match mode.as_str() {
                "data" => {
                    let meta = tab.get("tableMeta");
                    let table = meta
                        .and_then(|m| m.get("tableName"))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| title.clone());
                    let column_hint = meta
                        .and_then(|m| m.get("columns"))
                        .and_then(Value::as_array)
                        .map(Vec::len);
                    self.open_table_data_tab_lazy(table, column_hint, cx);
                }
                "query" => {
                    let sql = str_of(tab, "sql").unwrap_or_default();
                    self.add_sql_tab(title, None, &sql, cx);
                }
                _ => continue,
            }
            if self.tabs.len() > before && id == active_id {
                active_index = Some(self.tabs.len() - 1);
                active_target = Some(RevealTarget {
                    conn_id: conn_id.clone(),
                    database: database.clone(),
                    schema: schema.clone(),
                    table: None,
                });
            }
        }

        self.active_connection_id = prev_conn;
        self.active_database = prev_db;
        self.active_schema = prev_schema;
        if self.tabs.is_empty() {
            return;
        }
        self.active_tab_index = active_index.unwrap_or(self.tabs.len() - 1);
        self.show_welcome = false;
        if let Some(target) = active_target.filter(|t| !t.database.is_empty()) {
            self.tree_reveal(target, cx);
        }
        cx.notify();
    }
}
