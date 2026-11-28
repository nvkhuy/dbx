use dbx_core::db::redis_driver::{
    RedisBlob, RedisBlobEncoding, RedisDatabaseInfo, RedisKeyInfo, RedisValue, RedisValueData,
};
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge, danger_button, h_flex, icon,
    primary_button, toolbar_button, v_flex,
};
use gpui::{
    Context, Entity, SharedString, Subscription, UniformListScrollHandle, Window, div, prelude::*,
    px, uniform_list,
};
use gpui_tokio::Tokio;

use crate::core_bridge::{
    DbxCoreGlobal, redis_delete_key, redis_execute_command, redis_get_value, redis_list_databases,
    redis_scan_keys, redis_set_string,
};

/// Native GPUI Redis Key Browser, Value Inspector & CLI Console wired directly to `dbx-core::redis_ops`.
pub struct RedisBrowserView {
    theme: DbxTheme,
    connection_id: String,
    connection_name: SharedString,
    databases: Vec<RedisDatabaseInfo>,
    active_db: u32,

    pattern_input: Entity<TextFieldView>,
    value_edit_input: Entity<TextFieldView>,
    cli_input: Entity<TextFieldView>,
    _subs: Vec<Subscription>,

    keys: Vec<RedisKeyInfo>,
    total_keys: u64,
    selected_key_idx: Option<usize>,
    selected_value: Option<RedisValue>,
    list_scroll: UniformListScrollHandle,

    cli_output: Option<SharedString>,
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
        let value_edit_input = cx.new(|cx| {
            TextFieldView::new("redis-val-edit", "String value...", theme, cx).with_monospace(true)
        });
        let cli_input = cx.new(|cx| {
            TextFieldView::new("redis-cli-input", "Redis command (e.g. PING, INFO, GET key)", theme, cx)
                .with_monospace(true)
        });

        let sub1 = cx.subscribe(&pattern_input, |this, _f, ev: &TextFieldEvent, cx| {
            if matches!(ev, TextFieldEvent::Submit(_)) {
                this.scan_keys(cx);
            }
        });
        let sub2 = cx.subscribe(&cli_input, |this, _f, ev: &TextFieldEvent, cx| {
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
            pattern_input,
            value_edit_input,
            cli_input,
            _subs: vec![sub1, sub2],
            keys: Vec::new(),
            total_keys: 0,
            selected_key_idx: None,
            selected_value: None,
            list_scroll: UniformListScrollHandle::new(),
            cli_output: None,
            loading: false,
            status: SharedString::from("Loading Redis databases & keys..."),
        };

        view.load_databases(cx);
        view.scan_keys(cx);
        view
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.pattern_input.update(cx, |i, cx| i.set_theme(theme, cx));
        self.value_edit_input
            .update(cx, |i, cx| i.set_theme(theme, cx));
        self.cli_input.update(cx, |i, cx| i.set_theme(theme, cx));
        cx.notify();
    }

    fn load_databases(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let task = Tokio::spawn(cx, async move { redis_list_databases(&state, &conn_id).await });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(dbs)) = task.await {
                let _ = this.update(cx, |view, cx| {
                    view.databases = dbs;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn switch_db(&mut self, db: u32, cx: &mut Context<Self>) {
        self.active_db = db;
        self.selected_key_idx = None;
        self.selected_value = None;
        self.scan_keys(cx);
    }

    pub fn scan_keys(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.active_db;
        let pat = {
            let v = self.pattern_input.read(cx).value().trim().to_string();
            if v.is_empty() { "*".to_string() } else { v }
        };

        self.loading = true;
        self.status = SharedString::from(format!("Scanning db{db} matching '{pat}'..."));
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            redis_scan_keys(&state, &conn_id, db, 0, &pat, 500).await
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(res)) => {
                let _ = this.update(cx, |view, cx| {
                    view.loading = false;
                    view.total_keys = res.total_keys;
                    view.keys = res.keys;
                    view.status = SharedString::from(format!(
                        "db{} • Loaded {} keys (total ~{})",
                        view.active_db,
                        view.keys.len(),
                        view.total_keys
                    ));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |view, cx| {
                    view.loading = false;
                    view.status = SharedString::from(format!("Redis scan failed: {err}"));
                    cx.notify();
                });
            }
            Err(err) => {
                let _ = this.update(cx, |view, cx| {
                    view.loading = false;
                    view.status = SharedString::from(err.to_string());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn select_key(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(info) = self.keys.get(idx).cloned() else {
            return;
        };
        self.selected_key_idx = Some(idx);
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.active_db;
        let key_raw = info.key_raw.clone();

        self.status = SharedString::from(format!("Fetching key '{}'...", info.key_display));
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            redis_get_value(&state, &conn_id, db, &key_raw).await
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(val)) => {
                let _ = this.update(cx, |view, cx| {
                    if let RedisValueData::String { ref content, .. } = val.data {
                        let decoded = decode_redis_blob(content);
                        view.value_edit_input
                            .update(cx, |inp, cx| inp.set_value(decoded, cx));
                    }
                    view.status = SharedString::from(format!(
                        "Key '{}' ({}) TTL: {}",
                        val.key_display, val.redis_type, val.ttl
                    ));
                    view.selected_value = Some(val);
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |view, cx| {
                    view.status = SharedString::from(format!("GET failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn save_selected_string(&mut self, cx: &mut Context<Self>) {
        let Some(val) = self.selected_value.clone() else {
            return;
        };
        let new_val = self.value_edit_input.read(cx).value().to_string();
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.active_db;
        let key_raw = val.key_raw.clone();
        let ttl = if val.ttl > 0 { Some(val.ttl) } else { None };

        let task = Tokio::spawn(cx, async move {
            redis_set_string(&state, &conn_id, db, &key_raw, &new_val, ttl).await
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(())) => {
                let _ = this.update(cx, |view, cx| {
                    view.status = SharedString::from(format!("Saved key '{}'", val.key_display));
                    if let Some(idx) = view.selected_key_idx {
                        view.select_key(idx, cx);
                    }
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |view, cx| {
                    view.status = SharedString::from(format!("SET failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn delete_selected_key(&mut self, cx: &mut Context<Self>) {
        let Some(val) = self.selected_value.clone() else {
            return;
        };
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.active_db;
        let key_raw = val.key_raw.clone();

        let task = Tokio::spawn(cx, async move {
            redis_delete_key(&state, &conn_id, db, &key_raw).await
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(())) => {
                let _ = this.update(cx, |view, cx| {
                    view.selected_value = None;
                    view.selected_key_idx = None;
                    view.status = SharedString::from(format!("Deleted key '{}'", val.key_display));
                    view.scan_keys(cx);
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |view, cx| {
                    view.status = SharedString::from(format!("DEL failed: {err}"));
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
        let conn_id = self.connection_id.clone();
        let db = self.active_db;
        let cmd_clone = cmd.clone();

        self.status = SharedString::from(format!("> {cmd}"));
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            redis_execute_command(&state, &conn_id, db, &cmd_clone).await
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(res)) => {
                let formatted =
                    serde_json::to_string_pretty(&res.value).unwrap_or_else(|_| res.value.to_string());
                let _ = this.update(cx, |view, cx| {
                    view.cli_output = Some(SharedString::from(format!("> {}\n{}", res.command, formatted)));
                    view.status = SharedString::from(format!("Executed '{}'", res.command));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |view, cx| {
                    view.cli_output = Some(SharedString::from(format!("ERR: {err}")));
                    view.status = SharedString::from(format!("Command error: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }
}

impl Render for RedisBrowserView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let key_count = self.keys.len();

        let mut db_bar = h_flex().gap(px(4.0)).flex_wrap();
        if self.databases.is_empty() {
            db_bar = db_bar.child(badge(format!("db{}", self.active_db), &theme));
        } else {
            for (idx, db) in self.databases.iter().take(16).enumerate() {
                let is_cur = db.db == self.active_db;
                let db_idx = db.db;
                let label = match db.keys {
                    Some(k) => format!("db{db_idx} ({k})"),
                    None => format!("db{db_idx}"),
                };
                db_bar = db_bar.child(
                    div()
                        .id(("redis-db", idx))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .bg(if is_cur {
                            theme.accent
                        } else {
                            theme.bg_elevated
                        })
                        .text_xs()
                        .text_color(if is_cur {
                            gpui::rgb(0xffffff)
                        } else {
                            theme.text_secondary
                        })
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            this.switch_db(db_idx, cx);
                        }))
                        .child(label),
                );
            }
        }

        let key_list = if key_count == 0 {
            div()
                .p(px(14.0))
                .text_xs()
                .text_color(theme.text_muted)
                .child(if self.loading {
                    "Scanning Redis keys..."
                } else {
                    "No keys matched pattern."
                })
                .into_any_element()
        } else {
            uniform_list(
                "redis-key-list",
                key_count,
                cx.processor(|view, range: std::ops::Range<usize>, _window, cx| {
                    let theme = view.theme;
                    range
                        .map(|idx| {
                            let info = &view.keys[idx];
                            let selected = view.selected_key_idx == Some(idx);
                            let ttl_label = if info.ttl < 0 {
                                "∞".to_string()
                            } else {
                                format!("{}s", info.ttl)
                            };
                            h_flex()
                                .id(("redis-key-row", idx))
                                .h(px(30.0))
                                .w_full()
                                .px(px(8.0))
                                .gap(px(6.0))
                                .cursor_pointer()
                                .bg(if selected {
                                    theme.bg_selected
                                } else if idx % 2 == 1 {
                                    theme.bg_row_alt
                                } else {
                                    theme.bg_app
                                })
                                .hover(move |s| s.bg(theme.bg_hover))
                                .on_click(cx.listener(move |this, _ev, _window, cx| {
                                    this.select_key(idx, cx);
                                }))
                                .child(
                                    div()
                                        .px(px(4.0))
                                        .py(px(1.0))
                                        .rounded(px(3.0))
                                        .bg(theme.bg_elevated)
                                        .text_xs()
                                        .text_color(theme.info)
                                        .child(if info.key_type.is_empty() {
                                            "key".to_string()
                                        } else {
                                            info.key_type.clone()
                                        }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.text_primary)
                                        .overflow_hidden()
                                        .child(info.key_display.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child(ttl_label),
                                )
                        })
                        .collect()
                }),
            )
            .track_scroll(&self.list_scroll)
            .flex_1()
            .w_full()
            .into_any_element()
        };

        let inspector = if let Some(val) = &self.selected_value {
            let value_body: gpui::AnyElement = match &val.data {
                RedisValueData::String { .. } => v_flex()
                    .gap(px(8.0))
                    .child(self.value_edit_input.clone())
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .child(
                                primary_button("redis-save-str", "Save String (SET)", &theme)
                                    .on_click(cx.listener(|this, _ev, _window, cx| {
                                        this.save_selected_string(cx);
                                    })),
                            ),
                    )
                    .into_any_element(),
                RedisValueData::Json { value } => div()
                    .p(px(10.0))
                    .rounded(px(6.0))
                    .bg(theme.bg_editor)
                    .border_1()
                    .border_color(theme.border)
                    .text_xs()
                    .font_family("Menlo")
                    .text_color(theme.text_primary)
                    .child(value.clone())
                    .into_any_element(),
                RedisValueData::Hash { items, total, .. } => {
                    let mut list = v_flex().gap(px(3.0)).child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(format!("Hash ({} / {} fields)", items.len(), total)),
                    );
                    for item in items.iter().take(200) {
                        list = list.child(
                            h_flex()
                                .p(px(6.0))
                                .gap(px(10.0))
                                .rounded(px(4.0))
                                .bg(theme.bg_app)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .child(
                                    div()
                                        .w(px(180.0))
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.sql_identifier)
                                        .overflow_hidden()
                                        .child(decode_redis_blob(&item.field)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.text_primary)
                                        .overflow_hidden()
                                        .child(decode_redis_blob(&item.value)),
                                ),
                        );
                    }
                    list.into_any_element()
                }
                RedisValueData::List { items, total, .. } => {
                    let mut list = v_flex().gap(px(3.0)).child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(format!("List ({} / {} items)", items.len(), total)),
                    );
                    for item in items.iter().take(200) {
                        list = list.child(
                            h_flex()
                                .p(px(6.0))
                                .gap(px(8.0))
                                .rounded(px(4.0))
                                .bg(theme.bg_app)
                                .child(badge(format!("#{}", item.index), &theme))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.text_primary)
                                        .child(decode_redis_blob(&item.value)),
                                ),
                        );
                    }
                    list.into_any_element()
                }
                RedisValueData::Set { items, total, .. } => {
                    let mut list = v_flex().gap(px(3.0)).child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(format!("Set ({} / {} members)", items.len(), total)),
                    );
                    for item in items.iter().take(200) {
                        list = list.child(
                            div()
                                .p(px(6.0))
                                .rounded(px(4.0))
                                .bg(theme.bg_app)
                                .text_xs()
                                .font_family("Menlo")
                                .text_color(theme.text_primary)
                                .child(decode_redis_blob(&item.member)),
                        );
                    }
                    list.into_any_element()
                }
                RedisValueData::Zset { items, total, .. } => {
                    let mut list = v_flex().gap(px(3.0)).child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(format!("Sorted Set ({} / {} members)", items.len(), total)),
                    );
                    for item in items.iter().take(200) {
                        list = list.child(
                            h_flex()
                                .p(px(6.0))
                                .gap(px(8.0))
                                .rounded(px(4.0))
                                .bg(theme.bg_app)
                                .child(badge(item.score.clone(), &theme))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.text_primary)
                                        .child(decode_redis_blob(&item.member)),
                                ),
                        );
                    }
                    list.into_any_element()
                }
                other => div()
                    .p(px(10.0))
                    .rounded(px(6.0))
                    .bg(theme.bg_editor)
                    .text_xs()
                    .font_family("Menlo")
                    .text_color(theme.text_secondary)
                    .child(format!("{other:?}"))
                    .into_any_element(),
            };

            v_flex()
                .flex_1()
                .h_full()
                .p(px(12.0))
                .gap(px(10.0))
                .child(
                    h_flex()
                        .justify_between()
                        .pb(px(8.0))
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .child(badge(val.redis_type.clone(), &theme))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_family("Menlo")
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(theme.text_primary)
                                        .child(val.key_display.clone()),
                                )
                                .child(badge(
                                    if val.ttl < 0 {
                                        "TTL: ∞".to_string()
                                    } else {
                                        format!("TTL: {}s", val.ttl)
                                    },
                                    &theme,
                                )),
                        )
                        .child(
                            danger_button("redis-del-key", "Delete Key", &theme).on_click(
                                cx.listener(|this, _ev, _window, cx| {
                                    this.delete_selected_key(cx);
                                }),
                            ),
                        ),
                )
                .child(
                    div()
                        .id("redis-val-scroll")
                        .flex_1()
                        .min_h(px(0.0))
                        .overflow_y_scroll()
                        .child(value_body),
                )
                .into_any_element()
        } else {
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(theme.text_muted)
                .child("Select a Redis key on the left to inspect or edit its value.")
                .into_any_element()
        };

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            // Top bar: connection badge + DB chips + Pattern search
            .child(
                h_flex()
                    .px(px(10.0))
                    .py(px(6.0))
                    .gap(px(8.0))
                    .bg(theme.bg_header)
                    .border_b_1()
                    .border_color(theme.border)
                    .child(icon(DbxIcon::Key, 14.0, theme.danger))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme.text_primary)
                            .child(self.connection_name.clone()),
                    )
                    .child(db_bar)
                    .child(div().flex_1())
                    .child(div().w(px(200.0)).child(self.pattern_input.clone()))
                    .child(
                        primary_button("redis-scan-btn", "Scan", &theme).on_click(cx.listener(
                            |this, _ev, _window, cx| {
                                this.scan_keys(cx);
                            },
                        )),
                    ),
            )
            // Split: Key list (left) + Value inspector (right)
            .child(
                h_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(
                        v_flex()
                            .w(px(300.0))
                            .h_full()
                            .border_r_1()
                            .border_color(theme.border)
                            .child(key_list),
                    )
                    .child(inspector),
            )
            // Bottom Redis CLI bar
            .child(
                v_flex()
                    .p(px(8.0))
                    .gap(px(6.0))
                    .bg(theme.bg_header)
                    .border_t_1()
                    .border_color(theme.border)
                    .when_some(self.cli_output.clone(), |el, out| {
                        el.child(
                            div()
                                .id("redis-cli-out")
                                .max_h(px(110.0))
                                .overflow_y_scroll()
                                .p(px(6.0))
                                .rounded(px(4.0))
                                .bg(theme.bg_editor)
                                .text_xs()
                                .font_family("Menlo")
                                .text_color(theme.sql_string)
                                .child(out),
                        )
                    })
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .child(icon(DbxIcon::Terminal, 13.0, theme.text_muted))
                            .child(div().flex_1().child(self.cli_input.clone()))
                            .child(
                                toolbar_button("redis-cli-run", "Run CLI", &theme).on_click(
                                    cx.listener(|this, _ev, _window, cx| {
                                        this.run_cli_command(cx);
                                    }),
                                ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(self.status.clone()),
                            ),
                    ),
            )
    }
}

fn decode_redis_blob(blob: &RedisBlob) -> String {
    let bytes = decode_base64(&blob.raw_base64);
    match blob.encoding {
        RedisBlobEncoding::Utf8 => String::from_utf8_lossy(&bytes).to_string(),
        RedisBlobEncoding::Binary => format!("<binary {} bytes>", bytes.len()),
    }
}

fn decode_base64(input: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    out
}
