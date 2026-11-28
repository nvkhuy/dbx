use dbx_core::db::redis_driver::{
    RedisBlob, RedisDatabaseInfo, RedisKeyInfo, RedisValue, RedisValueData,
};
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge, danger_button, h_flex, icon,
    primary_button, toolbar_button, v_flex,
};
use gpui::{
    ClipboardItem, Context, Entity, SharedString, Subscription, UniformListScrollHandle, Window,
    div, prelude::*, px, uniform_list,
};
use gpui_tokio::Tokio;

use crate::core_bridge::{
    DbxCoreGlobal, redis_delete_key, redis_execute_command_checked, redis_get_value,
    redis_hash_del, redis_hash_set, redis_list_databases, redis_list_push, redis_list_remove,
    redis_rename_key, redis_scan_keys, redis_set_add, redis_set_remove, redis_set_string,
    redis_set_ttl, redis_zadd, redis_zrem,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RedisTab {
    Browser,
    Cli,
    Slowlog,
    Dashboard,
}

/// v1-parity Redis Key Browser, Multi-Type Value Editor (String/Hash/List/Set/ZSet/Stream),
/// TTL & Rename controls, Safe CLI Console, Slowlog, and Server Dashboard.
pub struct RedisBrowserView {
    theme: DbxTheme,
    connection_id: String,
    connection_name: SharedString,
    databases: Vec<RedisDatabaseInfo>,
    active_db: u32,
    active_tab: RedisTab,
    block_dangerous_commands: bool,

    pattern_input: Entity<TextFieldView>,
    type_filter: String,
    scan_cursor: u64,

    // Create / Rename / TTL / Value editor inputs
    show_create_key: bool,
    new_key_name: Entity<TextFieldView>,
    new_key_type: String,
    new_key_val: Entity<TextFieldView>,
    ttl_input: Entity<TextFieldView>,
    rename_input: Entity<TextFieldView>,
    value_edit_input: Entity<TextFieldView>,
    sub_field_input: Entity<TextFieldView>,
    sub_value_input: Entity<TextFieldView>,
    cli_input: Entity<TextFieldView>,
    _subs: Vec<Subscription>,

    keys: Vec<RedisKeyInfo>,
    total_keys: u64,
    selected_key_idx: Option<usize>,
    selected_value: Option<RedisValue>,
    list_scroll: UniformListScrollHandle,

    cli_history: Vec<(String, String)>,
    slowlog_output: SharedString,
    info_sections: Vec<(String, Vec<(String, String)>)>,
    loading: bool,
    status: SharedString,
}

impl RedisBrowserView {
    pub fn new(
        connection_id: String,
        connection_name: String,
        active_db: u32,
        theme: DbxTheme,
        cx: &mut Context<Self>,
    ) -> Self {
        let pattern_input = cx.new(|cx| {
            TextFieldView::new("redis-pattern", "MATCH pattern (e.g. user:*)", theme, cx)
                .with_value("*")
                .with_monospace(true)
        });
        let new_key_name = cx.new(|cx| {
            TextFieldView::new("redis-new-key", "new:key:name", theme, cx).with_monospace(true)
        });
        let new_key_val = cx.new(|cx| {
            TextFieldView::new("redis-new-val", "initial value", theme, cx).with_monospace(true)
        });
        let ttl_input = cx.new(|cx| {
            TextFieldView::new("redis-ttl", "TTL sec (-1 persist)", theme, cx).with_monospace(true)
        });
        let rename_input = cx.new(|cx| {
            TextFieldView::new("redis-rename", "Rename key...", theme, cx).with_monospace(true)
        });
        let value_edit_input = cx.new(|cx| {
            TextFieldView::new("redis-val-edit", "String value...", theme, cx).with_monospace(true)
        });
        let sub_field_input = cx.new(|cx| {
            TextFieldView::new("redis-sub-field", "Field / Score", theme, cx).with_monospace(true)
        });
        let sub_value_input = cx.new(|cx| {
            TextFieldView::new("redis-sub-val", "Value / Member", theme, cx).with_monospace(true)
        });
        let cli_input = cx.new(|cx| {
            TextFieldView::new(
                "redis-cli-input",
                "Redis command (e.g. PING, INFO, GET key, HGETALL key)",
                theme,
                cx,
            )
            .with_monospace(true)
        });

        let sub1 = cx.subscribe(&pattern_input, |this, _, ev: &TextFieldEvent, cx| {
            if matches!(ev, TextFieldEvent::Submit(_)) {
                this.scan_cursor = 0;
                this.scan_keys(false, cx);
            }
        });
        let sub2 = cx.subscribe(&cli_input, |this, _, ev: &TextFieldEvent, cx| {
            if matches!(ev, TextFieldEvent::Submit(_)) {
                this.run_cli_command(cx);
            }
        });

        let mut view = Self {
            theme,
            connection_id,
            connection_name: SharedString::from(connection_name),
            databases: Vec::new(),
            active_db,
            active_tab: RedisTab::Browser,
            block_dangerous_commands: true,
            pattern_input,
            type_filter: "all".to_string(),
            scan_cursor: 0,
            show_create_key: false,
            new_key_name,
            new_key_type: "string".to_string(),
            new_key_val,
            ttl_input,
            rename_input,
            value_edit_input,
            sub_field_input,
            sub_value_input,
            cli_input,
            _subs: vec![sub1, sub2],
            keys: Vec::new(),
            total_keys: 0,
            selected_key_idx: None,
            selected_value: None,
            list_scroll: UniformListScrollHandle::new(),
            cli_history: Vec::new(),
            slowlog_output: SharedString::default(),
            info_sections: Vec::new(),
            loading: false,
            status: SharedString::from("Loading Redis databases & keys..."),
        };

        view.load_databases(cx);
        view.scan_keys(false, cx);
        view
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        for f in [
            &self.pattern_input,
            &self.new_key_name,
            &self.new_key_val,
            &self.ttl_input,
            &self.rename_input,
            &self.value_edit_input,
            &self.sub_field_input,
            &self.sub_value_input,
            &self.cli_input,
        ] {
            f.update(cx, |i, cx| i.set_theme(theme, cx));
        }
        cx.notify();
    }

    pub fn set_block_dangerous(&mut self, block: bool) {
        self.block_dangerous_commands = block;
    }

    fn blob_text(blob: &RedisBlob) -> String {
        use base64::Engine;
        match base64::engine::general_purpose::STANDARD.decode(&blob.raw_base64) {
            Ok(bytes) => String::from_utf8(bytes).unwrap_or_else(|e| {
                let raw = e.into_bytes();
                format!(
                    "<binary {} bytes: {}>",
                    raw.len(),
                    raw.iter()
                        .take(32)
                        .map(|b| format!("{b:02x}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                )
            }),
            Err(_) => blob.raw_base64.clone(),
        }
    }

    fn format_cmd_value(val: &serde_json::Value) -> String {
        val.as_str()
            .map(str::to_string)
            .unwrap_or_else(|| serde_json::to_string_pretty(val).unwrap_or_else(|_| val.to_string()))
    }

    fn load_databases(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let task = Tokio::spawn(cx, async move { redis_list_databases(&state, &conn_id).await });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(dbs)) = task.await {
                let _ = this.update(cx, |v, cx| {
                    v.databases = dbs;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn scan_keys(&mut self, append: bool, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.active_db;
        let cursor = if append { self.scan_cursor } else { 0 };
        let pattern = {
            let p = self.pattern_input.read(cx).value().trim().to_string();
            if p.is_empty() { "*".to_string() } else { p }
        };
        self.loading = true;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            redis_scan_keys(&state, &conn_id, db, cursor, &pattern, 200).await
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(res)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.scan_cursor = res.cursor;
                    v.total_keys = res.total_keys;
                    if append {
                        v.keys.extend(res.keys);
                    } else {
                        v.keys = res.keys;
                        v.selected_key_idx = None;
                        v.selected_value = None;
                    }
                    v.status = SharedString::from(format!(
                        "db{} • {} loaded (total {})",
                        v.active_db,
                        v.keys.len(),
                        v.total_keys
                    ));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("Scan error: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn select_key(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(key_info) = self.keys.get(idx).cloned() else {
            return;
        };
        self.selected_key_idx = Some(idx);
        let key_raw = key_info.key_raw.clone();
        let key_display = key_info.key_display.clone();
        self.rename_input
            .update(cx, |f, cx| f.set_value(key_display, cx));

        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.active_db;

        let task =
            Tokio::spawn(cx, async move { redis_get_value(&state, &conn_id, db, &key_raw).await });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(val)) => {
                let _ = this.update(cx, |v, cx| {
                    v.ttl_input
                        .update(cx, |f, cx| f.set_value(val.ttl.to_string(), cx));
                    if let RedisValueData::String { ref content, .. } = val.data {
                        let s = Self::blob_text(content);
                        v.value_edit_input.update(cx, |f, cx| f.set_value(s, cx));
                    } else if let RedisValueData::Json { ref value } = val.data {
                        let s = value.clone();
                        v.value_edit_input.update(cx, |f, cx| f.set_value(s, cx));
                    }
                    v.selected_value = Some(val);
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.status = SharedString::from(format!("Get value failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn create_new_key(&mut self, cx: &mut Context<Self>) {
        let key = self.new_key_name.read(cx).value().trim().to_string();
        let val = self.new_key_val.read(cx).value().to_string();
        if key.is_empty() {
            return;
        }
        let ktype = self.new_key_type.clone();
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let cid = self.connection_id.clone();
        let db = self.active_db;

        let task = Tokio::spawn(cx, async move {
            match ktype.as_str() {
                "hash" => redis_hash_set(&state, &cid, db, &key, "field1", &val).await,
                "list" => redis_list_push(&state, &cid, db, &key, &val, false).await,
                "set" => redis_set_add(&state, &cid, db, &key, &val).await,
                "zset" => redis_zadd(&state, &cid, db, &key, 1.0, &val).await,
                _ => redis_set_string(&state, &cid, db, &key, &val, None).await,
            }
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(())) => {
                let _ = this.update(cx, |v, cx| {
                    v.show_create_key = false;
                    v.new_key_name.update(cx, |f, cx| f.set_value("", cx));
                    v.status = SharedString::from("Created Redis key");
                    v.scan_keys(false, cx);
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.status = SharedString::from(format!("Create key failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn run_cli_command(&mut self, cx: &mut Context<Self>) {
        let cmd = self.cli_input.read(cx).value().trim().to_string();
        if cmd.is_empty() {
            return;
        }
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let cid = self.connection_id.clone();
        let db = self.active_db;
        let block = self.block_dangerous_commands;
        self.cli_input.update(cx, |f, cx| f.set_value("", cx));

        let cmd_c = cmd.clone();
        let task = Tokio::spawn(cx, async move {
            redis_execute_command_checked(&state, &cid, db, &cmd_c, block).await
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(res)) => {
                let out = Self::format_cmd_value(&res.value);
                let _ = this.update(cx, |v, cx| {
                    v.cli_history.insert(0, (cmd, out));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.cli_history.insert(0, (cmd, format!("ERROR: {err}")));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn load_dashboard_info(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let cid = self.connection_id.clone();
        let db = self.active_db;
        let task = Tokio::spawn(cx, async move {
            redis_execute_command_checked(&state, &cid, db, "INFO ALL", true).await
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(res)) = task.await {
                let text = Self::format_cmd_value(&res.value);
                let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
                let mut cur_name = "General".to_string();
                let mut cur_rows = Vec::new();
                for line in text.lines() {
                    let t = line.trim();
                    if let Some(hdr) = t.strip_prefix('#') {
                        if !cur_rows.is_empty() {
                            sections.push((cur_name, cur_rows));
                            cur_rows = Vec::new();
                        }
                        cur_name = hdr.trim().to_string();
                    } else if let Some((k, v)) = t.split_once(':') {
                        cur_rows.push((k.trim().to_string(), v.trim().to_string()));
                    }
                }
                if !cur_rows.is_empty() {
                    sections.push((cur_name, cur_rows));
                }
                let _ = this.update(cx, |v, cx| {
                    v.info_sections = sections;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn load_slowlog(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let cid = self.connection_id.clone();
        let db = self.active_db;
        let task = Tokio::spawn(cx, async move {
            redis_execute_command_checked(&state, &cid, db, "SLOWLOG GET 32", true).await
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(res)) = task.await {
                let out = Self::format_cmd_value(&res.value);
                let _ = this.update(cx, |v, cx| {
                    v.slowlog_output = SharedString::from(out);
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

impl Render for RedisBrowserView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;

        let tabs = [
            (RedisTab::Browser, "Key Browser"),
            (RedisTab::Cli, "CLI Console"),
            (RedisTab::Slowlog, "Slowlog"),
            (RedisTab::Dashboard, "Dashboard (INFO)"),
        ];

        let mut header = h_flex()
            .h(px(38.0))
            .px(px(12.0))
            .gap(px(6.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(icon(DbxIcon::Database, 14.0, theme.danger))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_primary)
                    .child(format!("{} (db{})", self.connection_name, self.active_db)),
            );

        for (t, lbl) in tabs {
            let active = self.active_tab == t;
            header = header.child(
                div()
                    .id(SharedString::from(format!("redis-tab-{lbl}")))
                    .px(px(8.0))
                    .py(px(3.0))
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
                        this.active_tab = t;
                        match t {
                            RedisTab::Dashboard => this.load_dashboard_info(cx),
                            RedisTab::Slowlog => this.load_slowlog(cx),
                            _ => cx.notify(),
                        }
                    }))
                    .child(lbl),
            );
        }

        header = header
            .child(div().flex_1())
            .child(badge(self.status.clone(), &theme))
            .child(
                toolbar_button("redis-toggle-create", "+ New Key", &theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.show_create_key = !this.show_create_key;
                        cx.notify();
                    },
                )),
            );

        let body: gpui::AnyElement = match self.active_tab {
            RedisTab::Browser => {
                let filtered_indices: Vec<usize> = self
                    .keys
                    .iter()
                    .enumerate()
                    .filter(|(_, k)| {
                        self.type_filter == "all"
                            || k.key_type.eq_ignore_ascii_case(&self.type_filter)
                    })
                    .map(|(i, _)| i)
                    .collect();

                let visible_count = filtered_indices.len();
                let list_entity = cx.entity().clone();
                let filtered_for_list = filtered_indices.clone();

                let key_list = uniform_list(
                    "redis-key-list",
                    visible_count,
                    move |range, _window, cx| {
                        let view = list_entity.read(cx);
                        let theme = view.theme;
                        range
                            .map(|row_idx| {
                                let orig_idx = filtered_for_list[row_idx];
                                let k = &view.keys[orig_idx];
                                let selected = view.selected_key_idx == Some(orig_idx);
                                let view_handle = list_entity.clone();
                                h_flex()
                                    .id(("rkey", orig_idx))
                                    .h(px(28.0))
                                    .px(px(8.0))
                                    .gap(px(6.0))
                                    .cursor_pointer()
                                    .bg(if selected {
                                        theme.bg_selected
                                    } else {
                                        theme.bg_sidebar
                                    })
                                    .hover(move |s| {
                                        s.bg(if selected {
                                            theme.bg_selected
                                        } else {
                                            theme.bg_hover
                                        })
                                    })
                                    .on_click(move |_, _, cx| {
                                        view_handle.update(cx, |v, cx| v.select_key(orig_idx, cx));
                                    })
                                    .child(badge(k.key_type.clone(), &theme))
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_xs()
                                            .font_family("Menlo")
                                            .text_color(theme.text_primary)
                                            .truncate()
                                            .child(k.key_display.clone()),
                                    )
                            })
                            .collect()
                    },
                )
                .track_scroll(&self.list_scroll)
                .flex_1()
                .w_full();

                let mut db_bar = h_flex().gap(px(3.0)).flex_wrap().px(px(6.0)).py(px(4.0));
                for db in self.databases.iter().take(16) {
                    let db_num = db.db;
                    let active = self.active_db == db_num;
                    db_bar = db_bar.child(
                        div()
                            .id(("rdb", db_num as usize))
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(theme.r_sm())
                            .text_xs()
                            .cursor_pointer()
                            .bg(if active {
                                theme.bg_selected
                            } else {
                                theme.bg_elevated
                            })
                            .text_color(if active {
                                theme.accent
                            } else {
                                theme.text_secondary
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.active_db = db_num;
                                this.scan_cursor = 0;
                                this.scan_keys(false, cx);
                            }))
                            .child(format!("db{db_num}")),
                    );
                }

                let left_pane = v_flex()
                    .w(px(300.0))
                    .h_full()
                    .bg(theme.bg_sidebar)
                    .border_r_1()
                    .border_color(theme.border)
                    .child(db_bar)
                    .child(
                        h_flex()
                            .p(px(6.0))
                            .gap(px(4.0))
                            .child(div().flex_1().child(self.pattern_input.clone()))
                            .child(
                                primary_button("redis-scan-btn", "Scan", &theme).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.scan_cursor = 0;
                                        this.scan_keys(false, cx);
                                    }),
                                ),
                            ),
                    )
                    .child(
                        h_flex()
                            .px(px(6.0))
                            .pb(px(4.0))
                            .gap(px(3.0))
                            .flex_wrap()
                            .children(
                                ["all", "string", "hash", "list", "set", "zset", "stream"]
                                    .into_iter()
                                    .map(|tf| {
                                        let active = self.type_filter == tf;
                                        div()
                                            .id(SharedString::from(format!("rtype-{tf}")))
                                            .px(px(5.0))
                                            .py(px(2.0))
                                            .rounded(theme.r_sm())
                                            .text_xs()
                                            .cursor_pointer()
                                            .bg(if active {
                                                theme.bg_selected
                                            } else {
                                                theme.bg_elevated
                                            })
                                            .text_color(if active {
                                                theme.accent
                                            } else {
                                                theme.text_muted
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.type_filter = tf.to_string();
                                                cx.notify();
                                            }))
                                            .child(tf)
                                    }),
                            ),
                    )
                    .child(key_list)
                    .when(self.scan_cursor != 0, |el| {
                        el.child(
                            div().p(px(6.0)).child(
                                toolbar_button("redis-load-more", "Load More Keys...", &theme)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.scan_keys(true, cx);
                                    })),
                            ),
                        )
                    });

                let right_pane = if let Some(val) = self.selected_value.clone() {
                    let key_raw = val.key_raw.clone();
                    let key_raw_ttl = val.key_raw.clone();
                    let key_raw_ren = val.key_raw.clone();
                    let key_raw_del = val.key_raw.clone();
                    let key_raw_sub = val.key_raw.clone();

                    let meta_bar = h_flex()
                        .p(px(8.0))
                        .gap(px(6.0))
                        .flex_wrap()
                        .bg(theme.bg_elevated)
                        .border_b_1()
                        .border_color(theme.border_subtle)
                        .child(badge(val.redis_type.clone(), &theme))
                        .child(div().w(px(180.0)).child(self.rename_input.clone()))
                        .child(
                            toolbar_button("redis-do-rename", "Rename", &theme).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    let new_k =
                                        this.rename_input.read(cx).value().trim().to_string();
                                    let state = cx.global::<DbxCoreGlobal>().state.clone();
                                    let cid = this.connection_id.clone();
                                    let db = this.active_db;
                                    let old_k = key_raw_ren.clone();
                                    let task = Tokio::spawn(cx, async move {
                                        redis_rename_key(&state, &cid, db, &old_k, &new_k).await
                                    });
                                    cx.spawn(async move |this, cx| {
                                        if let Ok(Ok(())) = task.await {
                                            let _ = this.update(cx, |v, cx| {
                                                v.status = SharedString::from("Renamed key");
                                                v.scan_keys(false, cx);
                                            });
                                        }
                                    })
                                    .detach();
                                }),
                            ),
                        )
                        .child(div().w(px(90.0)).child(self.ttl_input.clone()))
                        .child(
                            toolbar_button("redis-set-ttl", "Set TTL", &theme).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    let ttl = this
                                        .ttl_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .parse::<i64>()
                                        .unwrap_or(-1);
                                    let state = cx.global::<DbxCoreGlobal>().state.clone();
                                    let cid = this.connection_id.clone();
                                    let db = this.active_db;
                                    let kr = key_raw_ttl.clone();
                                    let task = Tokio::spawn(cx, async move {
                                        redis_set_ttl(&state, &cid, db, &kr, ttl).await
                                    });
                                    cx.spawn(async move |this, cx| {
                                        if let Ok(Ok(())) = task.await {
                                            let _ = this.update(cx, |v, cx| {
                                                v.status = SharedString::from(format!("Updated TTL={ttl}"));
                                                cx.notify();
                                            });
                                        }
                                    })
                                    .detach();
                                }),
                            ),
                        )
                        .child(div().flex_1())
                        .child(
                            danger_button("redis-del-key", "Delete Key", &theme).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    let state = cx.global::<DbxCoreGlobal>().state.clone();
                                    let cid = this.connection_id.clone();
                                    let db = this.active_db;
                                    let kr = key_raw_del.clone();
                                    let task = Tokio::spawn(cx, async move {
                                        redis_delete_key(&state, &cid, db, &kr).await
                                    });
                                    cx.spawn(async move |this, cx| {
                                        if let Ok(Ok(())) = task.await {
                                            let _ = this.update(cx, |v, cx| {
                                                v.selected_value = None;
                                                v.selected_key_idx = None;
                                                v.scan_keys(false, cx);
                                            });
                                        }
                                    })
                                    .detach();
                                }),
                            ),
                        );

                    let editor_area: gpui::AnyElement = match &val.data {
                        RedisValueData::String { content, .. } => {
                            let raw_str = Self::blob_text(content);
                            let pretty_str = serde_json::from_str::<serde_json::Value>(&raw_str)
                                .ok()
                                .and_then(|v| serde_json::to_string_pretty(&v).ok())
                                .unwrap_or_else(|| raw_str.clone());
                            let copy_s = pretty_str.clone();
                            v_flex()
                                .flex_1()
                                .min_h(px(0.0))
                                .p(px(12.0))
                                .gap(px(8.0))
                                .child(
                                    h_flex()
                                        .gap(px(6.0))
                                        .child(div().flex_1().child(self.value_edit_input.clone()))
                                        .child(
                                            primary_button("redis-save-str", "Save String", &theme)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let new_v = this
                                                        .value_edit_input
                                                        .read(cx)
                                                        .value()
                                                        .to_string();
                                                    let state =
                                                        cx.global::<DbxCoreGlobal>().state.clone();
                                                    let cid = this.connection_id.clone();
                                                    let db = this.active_db;
                                                    let kr = key_raw.clone();
                                                    let task = Tokio::spawn(cx, async move {
                                                        redis_set_string(
                                                            &state, &cid, db, &kr, &new_v, None,
                                                        )
                                                        .await
                                                    });
                                                    cx.spawn(async move |this, cx| {
                                                        if let Ok(Ok(())) = task.await {
                                                            let _ = this.update(cx, |v, cx| {
                                                                v.status = SharedString::from(
                                                                    "Saved string value",
                                                                );
                                                                if let Some(i) = v.selected_key_idx {
                                                                    v.select_key(i, cx);
                                                                }
                                                            });
                                                        }
                                                    })
                                                    .detach();
                                                })),
                                        )
                                        .child(
                                            toolbar_button("redis-copy-str", "Copy", &theme)
                                                .on_click(cx.listener(move |_, _, _, cx| {
                                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                                        copy_s.clone(),
                                                    ));
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("redis-str-preview")
                                        .flex_1()
                                        .min_h(px(0.0))
                                        .overflow_y_scroll()
                                        .p(px(10.0))
                                        .rounded(theme.r_sm())
                                        .bg(theme.bg_editor)
                                        .font_family("Menlo")
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .child(pretty_str),
                                )
                                .into_any_element()
                        }
                        RedisValueData::Hash { items: entries, .. } => {
                            let mut rows = v_flex().p(px(10.0)).gap(px(4.0));
                            rows = rows.child(
                                h_flex()
                                    .gap(px(6.0))
                                    .mb(px(6.0))
                                    .child(div().w(px(160.0)).child(self.sub_field_input.clone()))
                                    .child(div().flex_1().child(self.sub_value_input.clone()))
                                    .child(
                                        primary_button("redis-hset", "HSET", &theme).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                let f = this
                                                    .sub_field_input
                                                    .read(cx)
                                                    .value()
                                                    .trim()
                                                    .to_string();
                                                let v = this
                                                    .sub_value_input
                                                    .read(cx)
                                                    .value()
                                                    .to_string();
                                                let state =
                                                    cx.global::<DbxCoreGlobal>().state.clone();
                                                let cid = this.connection_id.clone();
                                                let db = this.active_db;
                                                let kr = key_raw_sub.clone();
                                                let task = Tokio::spawn(cx, async move {
                                                    redis_hash_set(&state, &cid, db, &kr, &f, &v)
                                                        .await
                                                });
                                                cx.spawn(async move |this, cx| {
                                                    if let Ok(Ok(())) = task.await {
                                                        let _ = this.update(cx, |v, cx| {
                                                            if let Some(i) = v.selected_key_idx {
                                                                v.select_key(i, cx);
                                                            }
                                                        });
                                                    }
                                                })
                                                .detach();
                                            }),
                                        ),
                                    ),
                            );
                            for (i, entry) in entries.iter().enumerate() {
                                let fname = Self::blob_text(&entry.field);
                                let fval = Self::blob_text(&entry.value);
                                let fdel = fname.clone();
                                let kr = val.key_raw.clone();
                                rows = rows.child(
                                    h_flex()
                                        .id(("rhash", i))
                                        .px(px(8.0))
                                        .py(px(5.0))
                                        .gap(px(8.0))
                                        .rounded(theme.r_sm())
                                        .bg(theme.bg_elevated)
                                        .child(
                                            div()
                                                .w(px(160.0))
                                                .text_xs()
                                                .font_family("Menlo")
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.sql_keyword)
                                                .truncate()
                                                .child(fname),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .text_xs()
                                                .font_family("Menlo")
                                                .text_color(theme.text_primary)
                                                .truncate()
                                                .child(fval),
                                        )
                                        .child(
                                            danger_button(("rhash-del", i), "HDEL", &theme)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let state =
                                                        cx.global::<DbxCoreGlobal>().state.clone();
                                                    let cid = this.connection_id.clone();
                                                    let db = this.active_db;
                                                    let kr = kr.clone();
                                                    let fd = fdel.clone();
                                                    let task = Tokio::spawn(cx, async move {
                                                        redis_hash_del(&state, &cid, db, &kr, &fd)
                                                            .await
                                                    });
                                                    cx.spawn(async move |this, cx| {
                                                        if let Ok(Ok(())) = task.await {
                                                            let _ = this.update(cx, |v, cx| {
                                                                if let Some(i) = v.selected_key_idx {
                                                                    v.select_key(i, cx);
                                                                }
                                                            });
                                                        }
                                                    })
                                                    .detach();
                                                })),
                                        ),
                                );
                            }
                            div()
                                .id("rhash-scroll")
                                .flex_1()
                                .min_h(px(0.0))
                                .overflow_y_scroll()
                                .child(rows)
                                .into_any_element()
                        }
                        RedisValueData::List { items, .. } => {
                            let mut rows = v_flex().p(px(10.0)).gap(px(4.0));
                            rows = rows.child(
                                h_flex()
                                    .gap(px(6.0))
                                    .mb(px(6.0))
                                    .child(div().flex_1().child(self.sub_value_input.clone()))
                                    .child(
                                        primary_button("redis-rpush", "RPUSH", &theme).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                let v = this
                                                    .sub_value_input
                                                    .read(cx)
                                                    .value()
                                                    .to_string();
                                                let state =
                                                    cx.global::<DbxCoreGlobal>().state.clone();
                                                let cid = this.connection_id.clone();
                                                let db = this.active_db;
                                                let kr = key_raw_sub.clone();
                                                let task = Tokio::spawn(cx, async move {
                                                    redis_list_push(&state, &cid, db, &kr, &v, false)
                                                        .await
                                                });
                                                cx.spawn(async move |this, cx| {
                                                    if let Ok(Ok(())) = task.await {
                                                        let _ = this.update(cx, |v, cx| {
                                                            if let Some(i) = v.selected_key_idx {
                                                                v.select_key(i, cx);
                                                            }
                                                        });
                                                    }
                                                })
                                                .detach();
                                            }),
                                        ),
                                    ),
                            );
                            for (i, item) in items.iter().enumerate() {
                                let text = Self::blob_text(&item.value);
                                let list_idx = item.index as i64;
                                let kr = val.key_raw.clone();
                                rows = rows.child(
                                    h_flex()
                                        .id(("rlist", i))
                                        .px(px(8.0))
                                        .py(px(5.0))
                                        .gap(px(8.0))
                                        .rounded(theme.r_sm())
                                        .bg(theme.bg_elevated)
                                        .child(badge(format!("[{}]", item.index), &theme))
                                        .child(
                                            div()
                                                .flex_1()
                                                .text_xs()
                                                .font_family("Menlo")
                                                .text_color(theme.text_primary)
                                                .child(text),
                                        )
                                        .child(
                                            danger_button(("rlist-rem", i), "LREM", &theme)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let state =
                                                        cx.global::<DbxCoreGlobal>().state.clone();
                                                    let cid = this.connection_id.clone();
                                                    let db = this.active_db;
                                                    let kr = kr.clone();
                                                    let task = Tokio::spawn(cx, async move {
                                                        redis_list_remove(
                                                            &state, &cid, db, &kr, list_idx,
                                                        )
                                                        .await
                                                    });
                                                    cx.spawn(async move |this, cx| {
                                                        if let Ok(Ok(())) = task.await {
                                                            let _ = this.update(cx, |v, cx| {
                                                                if let Some(i) = v.selected_key_idx {
                                                                    v.select_key(i, cx);
                                                                }
                                                            });
                                                        }
                                                    })
                                                    .detach();
                                                })),
                                        ),
                                );
                            }
                            div()
                                .id("rlist-scroll")
                                .flex_1()
                                .min_h(px(0.0))
                                .overflow_y_scroll()
                                .child(rows)
                                .into_any_element()
                        }
                        RedisValueData::Set { items: members, .. } => {
                            let mut rows = v_flex().p(px(10.0)).gap(px(4.0));
                            rows = rows.child(
                                h_flex()
                                    .gap(px(6.0))
                                    .mb(px(6.0))
                                    .child(div().flex_1().child(self.sub_value_input.clone()))
                                    .child(
                                        primary_button("redis-sadd", "SADD", &theme).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                let m = this
                                                    .sub_value_input
                                                    .read(cx)
                                                    .value()
                                                    .to_string();
                                                let state =
                                                    cx.global::<DbxCoreGlobal>().state.clone();
                                                let cid = this.connection_id.clone();
                                                let db = this.active_db;
                                                let kr = key_raw_sub.clone();
                                                let task = Tokio::spawn(cx, async move {
                                                    redis_set_add(&state, &cid, db, &kr, &m).await
                                                });
                                                cx.spawn(async move |this, cx| {
                                                    if let Ok(Ok(())) = task.await {
                                                        let _ = this.update(cx, |v, cx| {
                                                            if let Some(i) = v.selected_key_idx {
                                                                v.select_key(i, cx);
                                                            }
                                                        });
                                                    }
                                                })
                                                .detach();
                                            }),
                                        ),
                                    ),
                            );
                            for (i, m) in members.iter().enumerate() {
                                let text = Self::blob_text(&m.member);
                                let rem = text.clone();
                                let kr = val.key_raw.clone();
                                rows = rows.child(
                                    h_flex()
                                        .id(("rset", i))
                                        .px(px(8.0))
                                        .py(px(5.0))
                                        .gap(px(8.0))
                                        .rounded(theme.r_sm())
                                        .bg(theme.bg_elevated)
                                        .child(
                                            div()
                                                .flex_1()
                                                .text_xs()
                                                .font_family("Menlo")
                                                .text_color(theme.text_primary)
                                                .child(text),
                                        )
                                        .child(
                                            danger_button(("rset-rem", i), "SREM", &theme)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let state =
                                                        cx.global::<DbxCoreGlobal>().state.clone();
                                                    let cid = this.connection_id.clone();
                                                    let db = this.active_db;
                                                    let kr = kr.clone();
                                                    let rm = rem.clone();
                                                    let task = Tokio::spawn(cx, async move {
                                                        redis_set_remove(&state, &cid, db, &kr, &rm)
                                                            .await
                                                    });
                                                    cx.spawn(async move |this, cx| {
                                                        if let Ok(Ok(())) = task.await {
                                                            let _ = this.update(cx, |v, cx| {
                                                                if let Some(i) = v.selected_key_idx {
                                                                    v.select_key(i, cx);
                                                                }
                                                            });
                                                        }
                                                    })
                                                    .detach();
                                                })),
                                        ),
                                );
                            }
                            div()
                                .id("rset-scroll")
                                .flex_1()
                                .min_h(px(0.0))
                                .overflow_y_scroll()
                                .child(rows)
                                .into_any_element()
                        }
                        RedisValueData::Zset { items: entries, .. } => {
                            let mut rows = v_flex().p(px(10.0)).gap(px(4.0));
                            rows = rows.child(
                                h_flex()
                                    .gap(px(6.0))
                                    .mb(px(6.0))
                                    .child(div().w(px(100.0)).child(self.sub_field_input.clone()))
                                    .child(div().flex_1().child(self.sub_value_input.clone()))
                                    .child(
                                        primary_button("redis-zadd", "ZADD", &theme).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                let sc = this
                                                    .sub_field_input
                                                    .read(cx)
                                                    .value()
                                                    .trim()
                                                    .parse::<f64>()
                                                    .unwrap_or(0.0);
                                                let m = this
                                                    .sub_value_input
                                                    .read(cx)
                                                    .value()
                                                    .to_string();
                                                let state =
                                                    cx.global::<DbxCoreGlobal>().state.clone();
                                                let cid = this.connection_id.clone();
                                                let db = this.active_db;
                                                let kr = key_raw_sub.clone();
                                                let task = Tokio::spawn(cx, async move {
                                                    redis_zadd(&state, &cid, db, &kr, sc, &m).await
                                                });
                                                cx.spawn(async move |this, cx| {
                                                    if let Ok(Ok(())) = task.await {
                                                        let _ = this.update(cx, |v, cx| {
                                                            if let Some(i) = v.selected_key_idx {
                                                                v.select_key(i, cx);
                                                            }
                                                        });
                                                    }
                                                })
                                                .detach();
                                            }),
                                        ),
                                    ),
                            );
                            for (i, e) in entries.iter().enumerate() {
                                let m = Self::blob_text(&e.member);
                                let rem = m.clone();
                                let kr = val.key_raw.clone();
                                rows = rows.child(
                                    h_flex()
                                        .id(("rzset", i))
                                        .px(px(8.0))
                                        .py(px(5.0))
                                        .gap(px(8.0))
                                        .rounded(theme.r_sm())
                                        .bg(theme.bg_elevated)
                                        .child(badge(format!("{}", e.score), &theme))
                                        .child(
                                            div()
                                                .flex_1()
                                                .text_xs()
                                                .font_family("Menlo")
                                                .text_color(theme.text_primary)
                                                .child(m),
                                        )
                                        .child(
                                            danger_button(("rzset-rem", i), "ZREM", &theme)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let state =
                                                        cx.global::<DbxCoreGlobal>().state.clone();
                                                    let cid = this.connection_id.clone();
                                                    let db = this.active_db;
                                                    let kr = kr.clone();
                                                    let rm = rem.clone();
                                                    let task = Tokio::spawn(cx, async move {
                                                        redis_zrem(&state, &cid, db, &kr, &rm).await
                                                    });
                                                    cx.spawn(async move |this, cx| {
                                                        if let Ok(Ok(())) = task.await {
                                                            let _ = this.update(cx, |v, cx| {
                                                                if let Some(i) = v.selected_key_idx {
                                                                    v.select_key(i, cx);
                                                                }
                                                            });
                                                        }
                                                    })
                                                    .detach();
                                                })),
                                        ),
                                );
                            }
                            div()
                                .id("rzset-scroll")
                                .flex_1()
                                .min_h(px(0.0))
                                .overflow_y_scroll()
                                .child(rows)
                                .into_any_element()
                        }
                        other => div()
                            .id("rother-scroll")
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .p(px(12.0))
                            .font_family("Menlo")
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(format!("{other:#?}"))
                            .into_any_element(),
                    };

                    v_flex()
                        .flex_1()
                        .h_full()
                        .min_h(px(0.0))
                        .child(meta_bar)
                        .child(editor_area)
                } else {
                    v_flex()
                        .flex_1()
                        .h_full()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child("Select a Redis key on the left to inspect or edit."),
                        )
                };

                h_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .items_stretch()
                    .child(left_pane)
                    .child(right_pane)
                    .into_any_element()
            }
            RedisTab::Cli => {
                let mut log = v_flex().p(px(12.0)).gap(px(8.0));
                for (i, (cmd, out)) in self.cli_history.iter().enumerate() {
                    log = log.child(
                        v_flex()
                            .id(("rcli", i))
                            .p(px(8.0))
                            .gap(px(4.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_editor)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .child(
                                div()
                                    .font_family("Menlo")
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme.accent)
                                    .child(format!("> {cmd}")),
                            )
                            .child(
                                div()
                                    .font_family("Menlo")
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .child(out.clone()),
                            ),
                    );
                }
                v_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(
                        h_flex()
                            .p(px(8.0))
                            .gap(px(6.0))
                            .bg(theme.bg_elevated)
                            .border_b_1()
                            .border_color(theme.border_subtle)
                            .child(div().flex_1().child(self.cli_input.clone()))
                            .child(badge(
                                if self.block_dangerous_commands {
                                    "Safe CLI"
                                } else {
                                    "Unrestricted"
                                },
                                &theme,
                            ))
                            .child(
                                primary_button("redis-cli-run", "Run", &theme)
                                    .on_click(cx.listener(|this, _, _, cx| this.run_cli_command(cx))),
                            ),
                    )
                    .child(
                        div()
                            .id("redis-cli-scroll")
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .child(log),
                    )
                    .into_any_element()
            }
            RedisTab::Slowlog => div()
                .id("redis-slowlog-scroll")
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .p(px(12.0))
                .bg(theme.bg_editor)
                .font_family("Menlo")
                .text_xs()
                .text_color(theme.text_primary)
                .child(if self.slowlog_output.is_empty() {
                    SharedString::from("No slowlog entries returned.")
                } else {
                    self.slowlog_output.clone()
                })
                .into_any_element(),
            RedisTab::Dashboard => {
                let mut col = v_flex().p(px(12.0)).gap(px(12.0));
                for (sec_name, rows) in &self.info_sections {
                    let mut grid = v_flex()
                        .p(px(10.0))
                        .gap(px(3.0))
                        .rounded(theme.r_md())
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme.accent)
                                .child(sec_name.clone()),
                        );
                    for (k, v) in rows.iter().take(24) {
                        grid = grid.child(
                            h_flex()
                                .justify_between()
                                .child(div().text_xs().text_color(theme.text_secondary).child(k.clone()))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.text_primary)
                                        .child(v.clone()),
                                ),
                        );
                    }
                    col = col.child(grid);
                }
                div()
                    .id("redis-dash-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(col)
                    .into_any_element()
            }
        };

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(header)
            .when(self.show_create_key, |el| {
                el.child(
                    h_flex()
                        .p(px(8.0))
                        .gap(px(6.0))
                        .bg(theme.bg_elevated)
                        .border_b_1()
                        .border_color(theme.border_subtle)
                        .children(["string", "hash", "list", "set", "zset"].into_iter().map(|t| {
                            let active = self.new_key_type == t;
                            div()
                                .id(SharedString::from(format!("rnew-type-{t}")))
                                .px(px(6.0))
                                .py(px(3.0))
                                .rounded(theme.r_sm())
                                .text_xs()
                                .cursor_pointer()
                                .bg(if active {
                                    theme.bg_selected
                                } else {
                                    theme.bg_surface
                                })
                                .text_color(if active {
                                    theme.accent
                                } else {
                                    theme.text_secondary
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.new_key_type = t.to_string();
                                    cx.notify();
                                }))
                                .child(t)
                        }))
                        .child(div().w(px(180.0)).child(self.new_key_name.clone()))
                        .child(div().flex_1().child(self.new_key_val.clone()))
                        .child(
                            primary_button("redis-do-create-key", "Create", &theme)
                                .on_click(cx.listener(|this, _, _, cx| this.create_new_key(cx))),
                        ),
                )
            })
            .child(body)
    }
}
