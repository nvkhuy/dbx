use std::collections::HashMap;

use dbx_core::models::connection::{ConnectionConfig, DatabaseType};
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge, danger_button, h_flex, icon,
    primary_button, toolbar_button, v_flex,
};
use dbx_types::types::{ColumnInfo, TableInfo};
use gpui::{Context, Entity, EventEmitter, SharedString, Subscription, Window, div, prelude::*, px};
use gpui_tokio::Tokio;

use crate::core_bridge::{DbxCoreGlobal, execute_sql, redis_execute_command, v1_engine_for_config};

#[derive(Clone, Debug)]
pub enum AdminViewEvent {
    OpenTable { table: String },
    OpenSqlInEditor { title: String, sql: String },
    NewConnectionForEngine(DatabaseType),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminSubTab {
    Dashboard,
    Sessions,
    UsersRoles,
    GlobalSearch,
}

/// v1-parity Database Administration Hub:
/// - Server Metrics Dashboard (PostgreSQL, MySQL/MariaDB, SQLite, SQL Server, ClickHouse, Redis)
/// - Process List / Active Sessions with Cancel Query & Terminate Session actions
/// - Users & Roles management with Create User / Grant SQL generator
/// - Global Schema Search across tables & columns
pub struct AdminHubView {
    theme: DbxTheme,
    sub_tab: AdminSubTab,
    active_conn: Option<ConnectionConfig>,
    active_database: String,
    tables: Vec<TableInfo>,
    table_columns: HashMap<String, Vec<ColumnInfo>>,

    search_input: Entity<TextFieldView>,
    session_filter_input: Entity<TextFieldView>,
    new_user_name: Entity<TextFieldView>,
    new_user_pass: Entity<TextFieldView>,
    _subs: Vec<Subscription>,
    search_query: String,
    session_filter: String,

    dashboard_metrics: Vec<(String, String)>,
    session_cols: Vec<String>,
    session_rows: Vec<Vec<String>>,
    users_cols: Vec<String>,
    users_rows: Vec<Vec<String>>,
    loading: bool,
    status: SharedString,
}

impl EventEmitter<AdminViewEvent> for AdminHubView {}

impl AdminHubView {
    pub fn new(
        theme: DbxTheme,
        initial_tab: AdminSubTab,
        active_conn: Option<ConnectionConfig>,
        active_database: String,
        tables: Vec<TableInfo>,
        table_columns: HashMap<String, Vec<ColumnInfo>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let search_input = cx.new(|cx| {
            TextFieldView::new(
                "global-schema-search",
                "Search tables & columns across schema...",
                theme,
                cx,
            )
        });
        let session_filter_input = cx.new(|cx| {
            TextFieldView::new(
                "session-filter",
                "Filter sessions by user, state, or query...",
                theme,
                cx,
            )
        });
        let new_user_name = cx.new(|cx| {
            TextFieldView::new("admin-new-user", "username", theme, cx).with_monospace(true)
        });
        let new_user_pass = cx.new(|cx| {
            TextFieldView::new("admin-new-pass", "password", theme, cx).with_masked(true)
        });

        let sub1 = cx.subscribe(&search_input, |this, _, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Changed(txt) = ev {
                this.search_query = txt.clone();
                cx.notify();
            }
        });
        let sub2 = cx.subscribe(&session_filter_input, |this, _, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Changed(txt) = ev {
                this.session_filter = txt.clone();
                cx.notify();
            }
        });

        let mut view = Self {
            theme,
            sub_tab: initial_tab,
            active_conn,
            active_database,
            tables,
            table_columns,
            search_input,
            session_filter_input,
            new_user_name,
            new_user_pass,
            _subs: vec![sub1, sub2],
            search_query: String::new(),
            session_filter: String::new(),
            dashboard_metrics: Vec::new(),
            session_cols: Vec::new(),
            session_rows: Vec::new(),
            users_cols: Vec::new(),
            users_rows: Vec::new(),
            loading: false,
            status: SharedString::from("Ready"),
        };

        if matches!(
            initial_tab,
            AdminSubTab::Dashboard | AdminSubTab::Sessions | AdminSubTab::UsersRoles
        ) {
            view.refresh_admin_data(cx);
        }
        view
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        for f in [
            &self.search_input,
            &self.session_filter_input,
            &self.new_user_name,
            &self.new_user_pass,
        ] {
            f.update(cx, |i, cx| i.set_theme(theme, cx));
        }
        cx.notify();
    }

    fn refresh_admin_data(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = self.active_conn.clone() else {
            self.status = SharedString::from("Connect to a database to inspect live metrics & sessions");
            cx.notify();
            return;
        };
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let db = self.active_database.clone();
        let tab = self.sub_tab;

        self.loading = true;
        self.status = SharedString::from("Querying live server diagnostics...");
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            if conn.db_type == DatabaseType::Redis {
                let res = redis_execute_command(&state, &conn.id, 0, "INFO").await?;
                let out_str = res
                    .value
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| res.value.to_string());
                let mut metrics = Vec::new();
                let mut rows = Vec::new();
                for line in out_str.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        let k = k.trim();
                        let v = v.trim();
                        if matches!(
                            k,
                            "redis_version"
                                | "uptime_in_seconds"
                                | "connected_clients"
                                | "used_memory_human"
                                | "instantaneous_ops_per_sec"
                                | "total_commands_processed"
                                | "keyspace_hits"
                                | "keyspace_misses"
                        ) {
                            metrics.push((k.to_string(), v.to_string()));
                        }
                        rows.push(vec![k.to_string(), v.to_string()]);
                    }
                }
                return Ok::<_, String>((
                    metrics,
                    vec!["Metric".to_string(), "Value".to_string()],
                    rows,
                ));
            }

            let sql = match tab {
                AdminSubTab::Dashboard => match conn.db_type {
                    DatabaseType::Postgres => {
                        "SELECT 'Version' AS metric, current_setting('server_version') AS value \
                         UNION ALL SELECT 'Active Sessions', count(*)::text FROM pg_stat_activity \
                         UNION ALL SELECT 'Database Size', pg_size_pretty(pg_database_size(current_database())) \
                         UNION ALL SELECT 'Cache Hit Ratio', coalesce(round(sum(blks_hit)*100.0/nullif(sum(blks_hit+blks_read),0),2)::text || '%', 'N/A') FROM pg_stat_database \
                         UNION ALL SELECT 'Commits', coalesce(sum(xact_commit)::text, '0') FROM pg_stat_database \
                         UNION ALL SELECT 'Rollbacks', coalesce(sum(xact_rollback)::text, '0') FROM pg_stat_database \
                         UNION ALL SELECT 'Max Connections', current_setting('max_connections') \
                         UNION ALL SELECT 'Shared Buffers', current_setting('shared_buffers');"
                    }
                    DatabaseType::Mysql => "SHOW GLOBAL STATUS WHERE Variable_name IN ('Threads_connected','Threads_running','Questions','Queries','Uptime','Slow_queries','Bytes_received','Bytes_sent','Innodb_buffer_pool_pages_free','Innodb_buffer_pool_pages_total');",
                    DatabaseType::ClickHouse => "SELECT metric, toString(value) AS value FROM system.metrics LIMIT 24;",
                    DatabaseType::SqlServer => "SELECT 'Server' AS metric, @@SERVERNAME AS value UNION ALL SELECT 'Version', LEFT(@@VERSION, 60) UNION ALL SELECT 'Sessions', CAST(COUNT(*) AS VARCHAR(32)) FROM sys.dm_exec_sessions;",
                    DatabaseType::Sqlite => "SELECT 'SQLite Version' AS metric, sqlite_version() AS value UNION ALL SELECT 'Tables', CAST(COUNT(*) AS TEXT) FROM sqlite_master WHERE type='table' UNION ALL SELECT 'Views', CAST(COUNT(*) AS TEXT) FROM sqlite_master WHERE type='view' UNION ALL SELECT 'Indexes', CAST(COUNT(*) AS TEXT) FROM sqlite_master WHERE type='index';",
                    _ => "SELECT 'Status' AS metric, 'Connected' AS value;",
                },
                AdminSubTab::Sessions => match conn.db_type {
                    DatabaseType::Postgres => {
                        "SELECT pid, usename, datname, state, now() - query_start AS duration, left(query, 140) AS query FROM pg_stat_activity ORDER BY query_start DESC NULLS LAST LIMIT 100;"
                    }
                    DatabaseType::Mysql => "SHOW FULL PROCESSLIST;",
                    DatabaseType::ClickHouse => "SELECT query_id, user, elapsed, read_rows, left(query, 120) AS query FROM system.processes LIMIT 100;",
                    DatabaseType::SqlServer => "SELECT session_id, login_name, status, host_name, program_name FROM sys.dm_exec_sessions WHERE is_user_process = 1;",
                    DatabaseType::Sqlite => "PRAGMA database_list;",
                    _ => "SELECT 1 AS status;",
                },
                AdminSubTab::UsersRoles => match conn.db_type {
                    DatabaseType::Postgres => {
                        "SELECT rolname AS role, rolsuper AS superuser, rolcreaterole AS create_role, rolcreatedb AS create_db, rolcanlogin AS can_login FROM pg_roles ORDER BY rolname LIMIT 150;"
                    }
                    DatabaseType::Mysql => "SELECT User, Host, account_locked FROM mysql.user ORDER BY User LIMIT 150;",
                    DatabaseType::SqlServer => "SELECT name, type_desc, is_disabled FROM sys.server_principals WHERE type IN ('S','U','R') ORDER BY name;",
                    DatabaseType::ClickHouse => "SELECT name, storage FROM system.users LIMIT 100;",
                    _ => "SELECT 'N/A' AS role, 'User roles not supported on embedded engine' AS detail;",
                },
                AdminSubTab::GlobalSearch => "SELECT 1;",
            };

            let res = execute_sql(&state, &conn.id, &db, None, sql, None, 200).await?;
            let rows: Vec<Vec<String>> = res
                .rows
                .iter()
                .map(|r| {
                    r.iter()
                        .map(|v| match v {
                            serde_json::Value::String(s) => s.clone(),
                            serde_json::Value::Null => "NULL".to_string(),
                            other => other.to_string(),
                        })
                        .collect()
                })
                .collect();
            let metrics: Vec<(String, String)> = if tab == AdminSubTab::Dashboard {
                rows.iter()
                    .filter_map(|r| Some((r.first()?.clone(), r.get(1)?.clone())))
                    .take(8)
                    .collect()
            } else {
                Vec::new()
            };
            Ok((metrics, res.columns.clone(), rows))
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((metrics, cols, rows))) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("Loaded {} row(s)", rows.len()));
                    match tab {
                        AdminSubTab::Dashboard => {
                            v.dashboard_metrics = metrics;
                            v.session_cols = cols;
                            v.session_rows = rows;
                        }
                        AdminSubTab::Sessions => {
                            v.session_cols = cols;
                            v.session_rows = rows;
                        }
                        AdminSubTab::UsersRoles => {
                            v.users_cols = cols;
                            v.users_rows = rows;
                        }
                        AdminSubTab::GlobalSearch => {}
                    }
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("Error: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn terminate_session(&mut self, pid: String, kill_connection: bool, cx: &mut Context<Self>) {
        let Some(conn) = self.active_conn.clone() else {
            return;
        };
        let sql = match conn.db_type {
            DatabaseType::Postgres => {
                if kill_connection {
                    format!("SELECT pg_terminate_backend({pid});")
                } else {
                    format!("SELECT pg_cancel_backend({pid});")
                }
            }
            DatabaseType::Mysql => {
                if kill_connection {
                    format!("KILL {pid};")
                } else {
                    format!("KILL QUERY {pid};")
                }
            }
            DatabaseType::SqlServer => format!("KILL {pid};"),
            DatabaseType::ClickHouse => format!("KILL QUERY WHERE query_id = '{pid}';"),
            _ => return,
        };
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let db = self.active_database.clone();
        self.status = SharedString::from(format!("Running {sql}"));
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            execute_sql(&state, &conn.id, &db, None, &sql, None, 10).await
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(_)) => {
                let _ = this.update(cx, |v, cx| {
                    v.status = SharedString::from(format!("Terminated/cancelled session {pid}"));
                    v.refresh_admin_data(cx);
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.status = SharedString::from(format!("Failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn open_create_user_sql(&self, cx: &mut Context<Self>) {
        let user = self.new_user_name.read(cx).value().trim().to_string();
        let pass = self.new_user_pass.read(cx).value().to_string();
        if user.is_empty() {
            return;
        }
        let db_type = self
            .active_conn
            .as_ref()
            .map(|c| c.db_type)
            .unwrap_or(DatabaseType::Postgres);
        let sql = match db_type {
            DatabaseType::Postgres => format!(
                "CREATE ROLE \"{user}\" LOGIN PASSWORD '{}';\n-- GRANT CONNECT ON DATABASE \"{}\" TO \"{user}\";",
                pass.replace('\'', "''"),
                self.active_database
            ),
            DatabaseType::Mysql => format!(
                "CREATE USER '{user}'@'%' IDENTIFIED BY '{}';\n-- GRANT SELECT, INSERT, UPDATE, DELETE ON `{}`.* TO '{user}'@'%';",
                pass.replace('\'', "''"),
                self.active_database
            ),
            DatabaseType::SqlServer => format!(
                "CREATE LOGIN [{user}] WITH PASSWORD = '{}';\nCREATE USER [{user}] FOR LOGIN [{user}];",
                pass.replace('\'', "''")
            ),
            _ => format!("-- CREATE USER {user}"),
        };
        cx.emit(AdminViewEvent::OpenSqlInEditor {
            title: format!("Create User {user}"),
            sql,
        });
    }
}

impl Render for AdminHubView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let conn_label = self
            .active_conn
            .as_ref()
            .map(|c| format!("{} ({})", c.name, v1_engine_for_config(c).label))
            .unwrap_or_else(|| "No active connection".to_string());

        let tabs = [
            (AdminSubTab::Dashboard, "Server Dashboard"),
            (AdminSubTab::Sessions, "Process List"),
            (AdminSubTab::UsersRoles, "Users & Roles"),
            (AdminSubTab::GlobalSearch, "Schema Search"),
        ];

        let mut header = h_flex()
            .h(px(38.0))
            .px(px(12.0))
            .gap(px(6.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(icon(DbxIcon::Activity, 14.0, theme.accent))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_primary)
                    .child("Admin Hub"),
            )
            .child(badge(conn_label, &theme));

        for (t, lbl) in tabs {
            let active = self.sub_tab == t;
            header = header.child(
                div()
                    .id(SharedString::from(format!("admin-tab-{lbl}")))
                    .px(px(9.0))
                    .py(px(4.0))
                    .rounded(theme.r_sm())
                    .text_xs()
                    .cursor_pointer()
                    .bg(if active {
                        theme.bg_selected
                    } else {
                        theme.bg_header
                    })
                    .text_color(if active {
                        theme.accent
                    } else {
                        theme.text_secondary
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.sub_tab = t;
                        if t != AdminSubTab::GlobalSearch {
                            this.refresh_admin_data(cx);
                        } else {
                            cx.notify();
                        }
                    }))
                    .child(lbl),
            );
        }

        header = header
            .child(div().flex_1())
            .child(badge(self.status.clone(), &theme))
            .when(self.sub_tab != AdminSubTab::GlobalSearch, |el| {
                el.child(
                    primary_button(
                        "admin-refresh",
                        if self.loading { "Loading..." } else { "Refresh" },
                        &theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_admin_data(cx))),
                )
            });

        let body: gpui::AnyElement = match self.sub_tab {
            AdminSubTab::Dashboard => {
                let mut cards = h_flex().flex_wrap().gap(px(10.0));
                for (k, v) in &self.dashboard_metrics {
                    cards = cards.child(
                        v_flex()
                            .w(px(210.0))
                            .p(px(12.0))
                            .gap(px(4.0))
                            .rounded(theme.r_md())
                            .bg(theme.bg_elevated)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .truncate()
                                    .child(k.clone()),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .font_family("Menlo")
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(v.clone()),
                            ),
                    );
                }

                let mut table = v_flex().gap(px(3.0));
                for (idx, row) in self.session_rows.iter().take(60).enumerate() {
                    table = table.child(
                        h_flex()
                            .px(px(10.0))
                            .py(px(5.0))
                            .gap(px(12.0))
                            .rounded(theme.r_sm())
                            .bg(if idx % 2 == 1 {
                                theme.bg_row_alt
                            } else {
                                theme.bg_surface
                            })
                            .children(row.iter().map(|cell| {
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_family("Menlo")
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(cell.clone())
                            })),
                    );
                }

                div()
                    .id("admin-dash-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .p(px(14.0))
                    .child(v_flex().gap(px(14.0)).child(cards).child(table))
                    .into_any_element()
            }
            AdminSubTab::Sessions => {
                let q = self.session_filter.trim().to_ascii_lowercase();
                let mut rows_box = v_flex().p(px(12.0)).gap(px(4.0));
                rows_box = rows_box.child(
                    h_flex()
                        .mb(px(6.0))
                        .gap(px(8.0))
                        .child(div().w(px(280.0)).child(self.session_filter_input.clone()))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child("Cancel sends a soft cancel; Kill terminates the backend session."),
                        ),
                );
                if !self.session_cols.is_empty() {
                    rows_box = rows_box.child(
                        h_flex()
                            .px(px(8.0))
                            .py(px(5.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_elevated)
                            .children(self.session_cols.iter().map(|c| {
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_secondary)
                                    .truncate()
                                    .child(c.clone())
                            }))
                            .child(
                                div()
                                    .w(px(120.0))
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_secondary)
                                    .child("Actions"),
                            ),
                    );
                }
                for (idx, row) in self.session_rows.iter().enumerate() {
                    if !q.is_empty()
                        && !row.iter().any(|c| c.to_ascii_lowercase().contains(&q))
                    {
                        continue;
                    }
                    let pid = row.first().cloned().unwrap_or_default();
                    let pid_cancel = pid.clone();
                    let pid_kill = pid.clone();
                    rows_box = rows_box.child(
                        h_flex()
                            .id(("sess-row", idx))
                            .px(px(8.0))
                            .py(px(5.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(if idx % 2 == 1 {
                                theme.bg_row_alt
                            } else {
                                theme.bg_surface
                            })
                            .border_1()
                            .border_color(theme.border_subtle)
                            .children(row.iter().map(|cell| {
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_family("Menlo")
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(cell.clone())
                            }))
                            .child(
                                h_flex()
                                    .w(px(120.0))
                                    .gap(px(4.0))
                                    .child(
                                        toolbar_button(("sess-cancel", idx), "Cancel", &theme)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.terminate_session(
                                                    pid_cancel.clone(),
                                                    false,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        danger_button(("sess-kill", idx), "Kill", &theme).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.terminate_session(
                                                    pid_kill.clone(),
                                                    true,
                                                    cx,
                                                );
                                            }),
                                        ),
                                    ),
                            ),
                    );
                }
                div()
                    .id("admin-sess-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(rows_box)
                    .into_any_element()
            }
            AdminSubTab::UsersRoles => {
                let mut list = v_flex().p(px(12.0)).gap(px(6.0));
                list = list.child(
                    h_flex()
                        .p(px(8.0))
                        .gap(px(8.0))
                        .rounded(theme.r_sm())
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(div().w(px(180.0)).child(self.new_user_name.clone()))
                        .child(div().w(px(180.0)).child(self.new_user_pass.clone()))
                        .child(
                            primary_button("admin-gen-user-sql", "Generate CREATE USER SQL", &theme)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_create_user_sql(cx);
                                })),
                        ),
                );
                if !self.users_cols.is_empty() {
                    list = list.child(
                        h_flex()
                            .px(px(8.0))
                            .py(px(5.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_elevated)
                            .children(self.users_cols.iter().map(|c| {
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_secondary)
                                    .child(c.clone())
                            })),
                    );
                }
                for (idx, row) in self.users_rows.iter().enumerate() {
                    list = list.child(
                        h_flex()
                            .px(px(8.0))
                            .py(px(5.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(if idx % 2 == 1 {
                                theme.bg_row_alt
                            } else {
                                theme.bg_surface
                            })
                            .border_1()
                            .border_color(theme.border_subtle)
                            .children(row.iter().map(|cell| {
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_family("Menlo")
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(cell.clone())
                            })),
                    );
                }
                div()
                    .id("admin-users-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(list)
                    .into_any_element()
            }
            AdminSubTab::GlobalSearch => {
                let q = self.search_query.trim().to_ascii_lowercase();
                let mut hits = v_flex().p(px(12.0)).gap(px(4.0));
                hits = hits.child(div().mb(px(8.0)).child(self.search_input.clone()));
                let mut count = 0usize;
                for tbl in &self.tables {
                    if q.is_empty() || tbl.name.to_ascii_lowercase().contains(&q) {
                        let tname = tbl.name.clone();
                        hits = hits.child(
                            h_flex()
                                .id(("gsearch-tbl", count))
                                .px(px(10.0))
                                .py(px(6.0))
                                .gap(px(8.0))
                                .rounded(theme.r_sm())
                                .bg(theme.bg_elevated)
                                .cursor_pointer()
                                .hover(move |s| s.bg(theme.bg_hover))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(AdminViewEvent::OpenTable {
                                        table: tname.clone(),
                                    });
                                }))
                                .child(badge(tbl.table_type.clone(), &theme))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(tbl.name.clone()),
                                ),
                        );
                        count += 1;
                    }
                    if let Some(cols) = self.table_columns.get(&tbl.name) {
                        for col in cols {
                            if !q.is_empty() && col.name.to_ascii_lowercase().contains(&q) {
                                let tname = tbl.name.clone();
                                hits = hits.child(
                                    h_flex()
                                        .id(("gsearch-col", count))
                                        .px(px(10.0))
                                        .py(px(5.0))
                                        .gap(px(8.0))
                                        .rounded(theme.r_sm())
                                        .bg(theme.bg_surface)
                                        .border_1()
                                        .border_color(theme.border_subtle)
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(theme.bg_hover))
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.emit(AdminViewEvent::OpenTable {
                                                table: tname.clone(),
                                            });
                                        }))
                                        .child(badge("COLUMN", &theme))
                                        .child(
                                            div()
                                                .flex_1()
                                                .text_xs()
                                                .font_family("Menlo")
                                                .text_color(theme.text_primary)
                                                .child(format!("{}.{}", tbl.name, col.name)),
                                        )
                                        .child(badge(col.data_type.clone(), &theme)),
                                );
                                count += 1;
                            }
                        }
                    }
                }
                div()
                    .id("admin-search-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(hits)
                    .into_any_element()
            }
        };

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(header)
            .child(body)
    }
}
