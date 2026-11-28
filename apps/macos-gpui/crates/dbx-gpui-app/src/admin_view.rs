use dbx_core::models::connection::{ConnectionConfig, DatabaseType};
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge, h_flex, icon, primary_button,
    toolbar_button, v_flex,
};
use dbx_types::types::{ColumnInfo, TableInfo};
use gpui::{Context, Entity, EventEmitter, SharedString, Subscription, Window, div, prelude::*, px, rgb};
use gpui_tokio::Tokio;

use crate::core_bridge::{DbxCoreGlobal, execute_sql, redis_execute_command};

#[derive(Clone, Debug)]
pub enum AdminViewEvent {
    OpenTable { table: String },
    OpenSqlInEditor { title: String, sql: String },
    NewConnectionForEngine(DatabaseType),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminSubTab {
    Sessions,
    UsersRoles,
    GlobalSearch,
    MiddlewareHub,
}

/// Native GPUI Database Admin, Global Schema Search & Extended Middleware Console Hub:
/// - Active Sessions / Processlist (`pg_stat_activity`, `SHOW PROCESSLIST`, SQLite PRAGMAs, Redis INFO)
/// - Users & Roles (`pg_roles`, `mysql.user`)
/// - Global Table & Column Search across active database
/// - Extended Drivers & Middleware Hub (Nacos, Consul, etcd, ZooKeeper, Kafka/MQ, MQTT, Elasticsearch/Meilisearch/Solr, Qdrant/Milvus/Weaviate/ChromaDB)
pub struct AdminHubView {
    theme: DbxTheme,
    sub_tab: AdminSubTab,
    active_conn: Option<ConnectionConfig>,
    active_database: String,
    tables: Vec<TableInfo>,
    table_columns: std::collections::HashMap<String, Vec<ColumnInfo>>,

    search_input: Entity<TextFieldView>,
    _search_sub: Subscription,
    search_query: String,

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
        table_columns: std::collections::HashMap<String, Vec<ColumnInfo>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let search_input = cx.new(|cx| {
            TextFieldView::new("global-schema-search", "Search tables & columns across schema...", theme, cx)
        });
        let _search_sub = cx.subscribe(&search_input, |this, _f, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Changed(txt) = ev {
                this.search_query = txt.clone();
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
            _search_sub,
            search_query: String::new(),
            session_cols: Vec::new(),
            session_rows: Vec::new(),
            users_cols: Vec::new(),
            users_rows: Vec::new(),
            loading: false,
            status: SharedString::from("Ready"),
        };

        if matches!(initial_tab, AdminSubTab::Sessions | AdminSubTab::UsersRoles) {
            view.refresh_admin_data(cx);
        }
        view
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.search_input.update(cx, |i, cx| i.set_theme(theme, cx));
        cx.notify();
    }

    fn refresh_admin_data(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = self.active_conn.clone() else {
            self.status = SharedString::from("Connect to a database to inspect live sessions & roles");
            cx.notify();
            return;
        };
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let db = self.active_database.clone();
        let is_users = self.sub_tab == AdminSubTab::UsersRoles;

        self.loading = true;
        self.status = SharedString::from("Querying server metadata...");
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            if conn.db_type == DatabaseType::Redis {
                let res = redis_execute_command(&state, &conn.id, 0, "INFO").await?;
                let text = res.value.as_str().unwrap_or("").to_string();
                let rows: Vec<Vec<String>> = text
                    .lines()
                    .filter(|l| l.contains(':'))
                    .take(80)
                    .map(|l| {
                        let mut parts = l.splitn(2, ':');
                        vec![
                            parts.next().unwrap_or("").to_string(),
                            parts.next().unwrap_or("").to_string(),
                        ]
                    })
                    .collect();
                return Ok::<_, String>((vec!["Metric".to_string(), "Value".to_string()], rows));
            }

            let sql = if is_users {
                match conn.db_type {
                    DatabaseType::Postgres => {
                        "SELECT rolname AS role, rolsuper AS superuser, rolcanlogin AS can_login, rolconnlimit AS conn_limit FROM pg_roles ORDER BY rolname LIMIT 100;"
                    }
                    DatabaseType::Mysql => {
                        "SELECT user, host, account_locked FROM mysql.user LIMIT 100;"
                    }
                    DatabaseType::Sqlite => {
                        "PRAGMA database_list;"
                    }
                    _ => "SELECT CURRENT_USER AS current_user;",
                }
            } else {
                match conn.db_type {
                    DatabaseType::Postgres => {
                        "SELECT pid, usename, datname, state, left(query, 120) AS query FROM pg_stat_activity ORDER BY pid LIMIT 100;"
                    }
                    DatabaseType::Mysql => "SHOW FULL PROCESSLIST;",
                    DatabaseType::Sqlite => {
                        "SELECT type, name, tbl_name FROM sqlite_master ORDER BY type, name LIMIT 200;"
                    }
                    _ => "SELECT 1 AS status;",
                }
            };

            let res = execute_sql(&state, &conn.id, &db, None, sql, None, 200).await?;
            let rows: Vec<Vec<String>> = res
                .rows
                .iter()
                .map(|r| {
                    r.iter()
                        .map(|v| match v {
                            serde_json::Value::Null => "NULL".to_string(),
                            serde_json::Value::String(s) => s.clone(),
                            other => other.to_string(),
                        })
                        .collect()
                })
                .collect();
            Ok((res.columns.clone(), rows))
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((cols, rows))) => {
                let count = rows.len();
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    if is_users {
                        v.users_cols = cols;
                        v.users_rows = rows;
                    } else {
                        v.session_cols = cols;
                        v.session_rows = rows;
                    }
                    v.status = SharedString::from(format!("Loaded {count} record(s)"));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("Admin query failed: {err}"));
                    cx.notify();
                });
            }
            Err(err) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(err.to_string());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn render_table(theme: DbxTheme, cols: &[String], rows: &[Vec<String>]) -> gpui::AnyElement {
        if cols.is_empty() {
            return div()
                .p(px(16.0))
                .text_xs()
                .text_color(theme.text_muted)
                .child("No records loaded yet. Click 'Refresh' to query the active server.")
                .into_any_element();
        }
        let mut tbl = v_flex()
            .rounded(px(6.0))
            .border_1()
            .border_color(theme.border)
            .overflow_hidden();

        let mut hdr = h_flex()
            .px(px(10.0))
            .py(px(6.0))
            .gap(px(10.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border);
        for c in cols {
            hdr = hdr.child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_secondary)
                    .overflow_hidden()
                    .child(c.clone()),
            );
        }
        tbl = tbl.child(hdr);

        for (idx, row) in rows.iter().take(150).enumerate() {
            let mut r_el = h_flex()
                .px(px(10.0))
                .py(px(5.0))
                .gap(px(10.0))
                .bg(if idx % 2 == 1 {
                    theme.bg_row_alt
                } else {
                    theme.bg_surface
                })
                .border_b_1()
                .border_color(theme.border_subtle);
            for cell in row {
                r_el = r_el.child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_xs()
                        .font_family("Menlo")
                        .text_color(theme.text_primary)
                        .overflow_hidden()
                        .child(cell.clone()),
                );
            }
            tbl = tbl.child(r_el);
        }

        tbl.into_any_element()
    }
}

impl Render for AdminHubView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let tabs = [
            (AdminSubTab::Sessions, "Sessions & Activity", DbxIcon::Activity),
            (AdminSubTab::UsersRoles, "Users & Roles", DbxIcon::Shield),
            (AdminSubTab::GlobalSearch, "Global Schema Search", DbxIcon::Search),
            (AdminSubTab::MiddlewareHub, "Middleware & Extended Drivers", DbxIcon::Server),
        ];

        let mut header = h_flex()
            .px(px(12.0))
            .py(px(8.0))
            .gap(px(6.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border);

        for (idx, (t, lbl, ic)) in tabs.into_iter().enumerate() {
            let sel = self.sub_tab == t;
            header = header.child(
                h_flex()
                    .id(("admin-tab", idx))
                    .px(px(10.0))
                    .py(px(5.0))
                    .gap(px(5.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if sel { theme.accent } else { theme.bg_elevated })
                    .text_xs()
                    .text_color(if sel { rgb(0xffffff) } else { theme.text_primary })
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.sub_tab = t;
                        if matches!(t, AdminSubTab::Sessions | AdminSubTab::UsersRoles) {
                            this.refresh_admin_data(cx);
                        } else {
                            cx.notify();
                        }
                    }))
                    .child(icon(ic, 12.0, if sel { rgb(0xffffff) } else { theme.text_secondary }))
                    .child(lbl),
            );
        }

        header = header
            .child(div().flex_1())
            .when(
                matches!(self.sub_tab, AdminSubTab::Sessions | AdminSubTab::UsersRoles),
                |el| {
                    el.child(
                        primary_button(
                            "admin-refresh",
                            if self.loading { "Refreshing..." } else { "Refresh" },
                            &theme,
                        )
                        .on_click(cx.listener(|this, _ev, _window, cx| {
                            this.refresh_admin_data(cx);
                        })),
                    )
                },
            )
            .child(div().text_xs().text_color(theme.text_muted).child(self.status.clone()));

        let body: gpui::AnyElement = match self.sub_tab {
            AdminSubTab::Sessions => Self::render_table(theme, &self.session_cols, &self.session_rows),
            AdminSubTab::UsersRoles => Self::render_table(theme, &self.users_cols, &self.users_rows),
            AdminSubTab::GlobalSearch => {
                let needle = self.search_query.trim().to_ascii_lowercase();
                let mut matches_col = v_flex().gap(px(4.0));
                let mut total = 0usize;

                for (idx, tbl) in self.tables.iter().enumerate() {
                    let tbl_match =
                        needle.is_empty() || tbl.name.to_ascii_lowercase().contains(&needle);
                    if tbl_match {
                        total += 1;
                        let name_open = tbl.name.clone();
                        matches_col = matches_col.child(
                            h_flex()
                                .id(("gsearch-tbl", idx))
                                .px(px(10.0))
                                .py(px(6.0))
                                .gap(px(8.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .bg(theme.bg_surface)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .hover(move |s| s.bg(theme.bg_hover))
                                .on_click(cx.listener(move |_this, _ev, _window, cx| {
                                    cx.emit(AdminViewEvent::OpenTable {
                                        table: name_open.clone(),
                                    });
                                }))
                                .child(badge("TABLE", &theme))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.text_primary)
                                        .child(tbl.name.clone()),
                                )
                                .child(div().text_xs().text_color(theme.text_muted).child("Open →")),
                        );
                    }
                    if let Some(cols) = self.table_columns.get(&tbl.name) {
                        for (cidx, col) in cols.iter().enumerate() {
                            if !needle.is_empty()
                                && col.name.to_ascii_lowercase().contains(&needle)
                            {
                                total += 1;
                                let sql = format!(
                                    "SELECT \"{}\" FROM \"{}\" LIMIT 200;",
                                    col.name.replace('"', "\"\""),
                                    tbl.name.replace('"', "\"\"")
                                );
                                let title = format!("{}.{}", tbl.name, col.name);
                                matches_col = matches_col.child(
                                    h_flex()
                                        .id(("gsearch-col", idx * 1000 + cidx))
                                        .px(px(10.0))
                                        .py(px(6.0))
                                        .gap(px(8.0))
                                        .rounded(px(5.0))
                                        .cursor_pointer()
                                        .bg(theme.bg_surface)
                                        .border_1()
                                        .border_color(theme.border_subtle)
                                        .hover(move |s| s.bg(theme.bg_hover))
                                        .on_click(cx.listener(move |_this, _ev, _window, cx| {
                                            cx.emit(AdminViewEvent::OpenSqlInEditor {
                                                title: title.clone(),
                                                sql: sql.clone(),
                                            });
                                        }))
                                        .child(badge("COLUMN", &theme))
                                        .child(
                                            div()
                                                .flex_1()
                                                .text_xs()
                                                .font_family("Menlo")
                                                .text_color(theme.sql_identifier)
                                                .child(format!("{}.{}", tbl.name, col.name)),
                                        )
                                        .child(badge(col.data_type.clone(), &theme)),
                                );
                            }
                        }
                    }
                }

                v_flex()
                    .gap(px(12.0))
                    .child(
                        h_flex()
                            .gap(px(10.0))
                            .child(div().flex_1().child(self.search_input.clone()))
                            .child(badge(format!("{total} match(es)"), &theme)),
                    )
                    .child(matches_col)
                    .into_any_element()
            }
            AdminSubTab::MiddlewareHub => {
                let ecosystem: &[(&str, &str, DatabaseType, &str)] = &[
                    ("Nacos", "Config & Service Discovery (dbx-core::admin::nacos)", DatabaseType::Nacos, "8848"),
                    ("Consul", "KV Store & Service Mesh", DatabaseType::Consul, "8500"),
                    ("etcd", "Distributed Key-Value Store (gRPC)", DatabaseType::Etcd, "2379"),
                    ("ZooKeeper", "Hierarchical ZNode Coordination", DatabaseType::ZooKeeper, "2181"),
                    ("Elasticsearch", "Full-Text Search & Index Browser", DatabaseType::Elasticsearch, "9200"),
                    ("Meilisearch", "Instant Search Index Console", DatabaseType::Meilisearch, "7700"),
                    ("Qdrant", "Vector Similarity Collection Browser", DatabaseType::Qdrant, "6333"),
                    ("ClickHouse", "Columnar OLAP Analytics", DatabaseType::ClickHouse, "8123"),
                    ("Oracle", "Enterprise RDBMS (Thin/OCI)", DatabaseType::Oracle, "1521"),
                ];

                let mut grid = v_flex().gap(px(8.0)).child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child("DBX's pure-Rust driver manifest includes native support for distributed middleware, search engines, vector DBs, and OLAP clusters. Click Connect to configure any engine directly in the native GPUI Connection Dialog:"),
                );

                for (idx, &(name, desc, engine, port)) in ecosystem.iter().enumerate() {
                    grid = grid.child(
                        h_flex()
                            .p(px(12.0))
                            .gap(px(12.0))
                            .rounded(px(6.0))
                            .bg(theme.bg_surface)
                            .border_1()
                            .border_color(theme.border)
                            .child(icon(DbxIcon::Server, 16.0, theme.accent))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .gap(px(2.0))
                                    .child(
                                        h_flex()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(theme.text_primary)
                                                    .child(name),
                                            )
                                            .child(badge(format!("default :{port}"), &theme)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .child(desc),
                                    ),
                            )
                            .child(
                                toolbar_button(("mw-connect", idx), "New Connection →", &theme)
                                    .on_click(cx.listener(move |_this, _ev, _window, cx| {
                                        cx.emit(AdminViewEvent::NewConnectionForEngine(engine));
                                    })),
                            ),
                    );
                }
                grid.into_any_element()
            }
        };

        v_flex()
            .size_full()
            .bg(theme.bg_app)
            .child(header)
            .child(
                div()
                    .id("admin-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .p(px(16.0))
                    .child(body),
            )
    }
}
