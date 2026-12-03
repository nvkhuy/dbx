use dbx_core::storage::DesktopSettings;
use dbx_gpui_ui::{
    AccentPalette, CornerStyle, DbxIcon, DbxTheme, EditorThemeId, LayoutMode, TextFieldEvent,
    TextFieldView, ThemeMode, UiPalette, badge, danger_button, h_flex, highlight_sql_line, icon,
    kbd_chip, primary_button, toggle_switch, toolbar_button, v_flex,
};
use gpui::{
    ClipboardItem, Context, Entity, EventEmitter, SharedString, StyledText, Subscription, Window,
    div, prelude::*, px, rgb,
};
use gpui_tokio::Tokio;

use crate::core_bridge::{
    DbxCoreGlobal, GpuiWorkspacePrefs, SqlSnippet, load_settings_bundle, save_gpui_prefs,
    save_settings_bundle,
};

#[derive(Clone, Debug)]
pub enum SettingsEvent {
    ApplySettings {
        theme_mode: ThemeMode,
        accent: AccentPalette,
        prefs: GpuiWorkspacePrefs,
    },
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsSection {
    Appearance,
    Editor,
    SqlFormatter,
    Navigation,
    Data,
    DatabaseBackups,
    Tunnels,
    Shortcuts,
    Snippets,
    About,
}

const ALL_SECTIONS: &[(SettingsSection, &str)] = &[
    (SettingsSection::Appearance, "Appearance"),
    (SettingsSection::Editor, "Editor"),
    (SettingsSection::SqlFormatter, "SQL Formatter"),
    (SettingsSection::Navigation, "Navigation"),
    (SettingsSection::Data, "Data"),
    (SettingsSection::DatabaseBackups, "Database Backups"),
    (SettingsSection::Tunnels, "Tunnels"),
    (SettingsSection::Shortcuts, "Shortcuts"),
    (SettingsSection::Snippets, "Snippets"),
    (SettingsSection::About, "About"),
];

const BUILTIN_SNIPPETS: &[(&str, &str, &str)] = &[
    ("Select Top 100", "sel", "SELECT * FROM ${1:table} LIMIT 100;"),
    ("Insert Row", "ins", "INSERT INTO ${1:table} (${2:columns}) VALUES (${3:values});"),
    ("Update Where", "upd", "UPDATE ${1:table} SET ${2:column} = ${3:value} WHERE ${4:condition};"),
    ("CTE Query", "cte", "WITH ${1:name} AS (SELECT ${2:columns} FROM ${3:table}) SELECT * FROM ${1:name};"),
    ("Alter Add Column", "alt", "ALTER TABLE ${1:table} ADD COLUMN ${2:column} ${3:type};"),
    ("Case When", "case", "CASE WHEN ${1:condition} THEN ${2:value} ELSE ${3:default} END"),
    ("Create Table", "crt", "CREATE TABLE ${1:table} (id BIGINT PRIMARY KEY, created_at TIMESTAMPTZ DEFAULT NOW());"),
    ("Delete Where", "del", "DELETE FROM ${1:table} WHERE ${2:condition};"),
];

const SHORTCUTS_LIST: &[(&str, &str)] = &[
    ("Quick Open Objects", "⌘ P"),
    ("Command Palette", "⌘ K"),
    ("New Connection", "⌘ N"),
    ("New SQL Query Tab", "⌘ T"),
    ("Reopen Closed Tab", "⇧ ⌘ T"),
    ("Execute Statement at Cursor", "⌘ ↵"),
    ("Execute Full Script", "⌥ X"),
    ("Execute in New Result Tab", "⌘ \\"),
    ("Explain Execution Plan", "⌘ E"),
    ("Format SQL", "⇧ ⌘ F"),
    ("Toggle Line Comment", "⌘ /"),
    ("Toggle Bookmark", "⌘ F2"),
    ("Next Bookmark", "F2"),
    ("Find in SQL Editor", "⌘ F"),
    ("Find & Replace", "⌘ R"),
    ("Go to Line", "⌥ ⌘ G"),
    ("Toggle Left Sidebar", "⌘ B"),
    ("Toggle Right Dock", "⇧ ⌘ H"),
    ("Cycle Theme Mode", "⇧ ⌘ L"),
    ("Zen Mode", "⇧ ⌘ F12"),
    ("Zoom In / Out / Reset", "⌘ = / ⌘ - / ⌘ 0"),
    ("Open Settings", "⌘ ,"),
];

/// Full 10-Section v1-parity Settings System where every setting controls live runtime state.
pub struct SettingsView {
    theme: DbxTheme,
    theme_mode: ThemeMode,
    accent: AccentPalette,
    section: SettingsSection,
    desktop: DesktopSettings,
    prefs: GpuiWorkspacePrefs,
    data_dir_display: SharedString,

    search_input: Entity<TextFieldView>,
    snip_label_input: Entity<TextFieldView>,
    snip_trigger_input: Entity<TextFieldView>,
    snip_body_input: Entity<TextFieldView>,
    _search_sub: Subscription,
    search_query: String,

    saving: bool,
    status: Option<(bool, SharedString)>,
}

impl EventEmitter<SettingsEvent> for SettingsView {}

impl SettingsView {
    pub fn new(
        theme: DbxTheme,
        theme_mode: ThemeMode,
        prefs: GpuiWorkspacePrefs,
        cx: &mut Context<Self>,
    ) -> Self {
        let global = cx.global::<DbxCoreGlobal>();
        let state = global.state.clone();
        let data_dir = global.data_dir.clone();
        let data_dir_display = SharedString::from(data_dir.display().to_string());
        let accent = AccentPalette::from_key(&prefs.accent_palette);

        let search_input =
            cx.new(|cx| TextFieldView::new("settings-search", "Search all settings...", theme, cx));
        let snip_label_input =
            cx.new(|cx| TextFieldView::new("snip-label", "Snippet name", theme, cx));
        let snip_trigger_input = cx.new(|cx| {
            TextFieldView::new("snip-trigger", "Trigger (e.g. cnt)", theme, cx).with_monospace(true)
        });
        let snip_body_input = cx.new(|cx| {
            TextFieldView::new("snip-body", "SELECT COUNT(*) FROM ${1:table};", theme, cx)
                .with_monospace(true)
        });

        let _search_sub = cx.subscribe(&search_input, |this, _, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Changed(txt) = ev {
                this.search_query = txt.clone();
                cx.notify();
            }
        });

        let view = Self {
            theme,
            theme_mode,
            accent,
            section: SettingsSection::Appearance,
            desktop: DesktopSettings::default(),
            prefs,
            data_dir_display,
            search_input,
            snip_label_input,
            snip_trigger_input,
            snip_body_input,
            _search_sub,
            search_query: String::new(),
            saving: false,
            status: None,
        };

        let task = Tokio::spawn(cx, async move { load_settings_bundle(&state).await });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok((desktop, _appearance))) = task.await {
                let _ = this.update(cx, |s, cx| {
                    s.desktop = desktop;
                    cx.notify();
                });
            }
        })
        .detach();

        view
    }

    pub fn set_theme(&mut self, theme: DbxTheme, mode: ThemeMode, cx: &mut Context<Self>) {
        self.theme = theme;
        self.theme_mode = mode;
        for f in [
            &self.search_input,
            &self.snip_label_input,
            &self.snip_trigger_input,
            &self.snip_body_input,
        ] {
            f.update(cx, |i, cx| i.set_theme(theme, cx));
        }
        cx.notify();
    }

    fn apply_and_persist(&mut self, close_after: bool, cx: &mut Context<Self>) {
        let global = cx.global::<DbxCoreGlobal>();
        let state = global.state.clone();
        let data_dir = global.data_dir.clone();
        let desktop = self.desktop.clone();
        self.prefs.accent_palette = self.accent.key().to_string();
        let prefs = self.prefs.clone();
        let mode_str = self.theme_mode.key().to_string();
        let mode = self.theme_mode;
        let accent = self.accent;

        self.saving = true;
        self.status = None;
        cx.notify();

        let _ = save_gpui_prefs(&data_dir, &prefs);
        let task =
            Tokio::spawn(cx, async move { save_settings_bundle(&state, &desktop, &mode_str).await });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(())) => {
                let _ = this.update(cx, |s, cx| {
                    s.saving = false;
                    s.status = Some((true, SharedString::from("Settings applied & saved")));
                    cx.emit(SettingsEvent::ApplySettings {
                        theme_mode: mode,
                        accent,
                        prefs,
                    });
                    if close_after {
                        cx.emit(SettingsEvent::Close);
                    }
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |s, cx| {
                    s.saving = false;
                    s.status = Some((false, SharedString::from(format!("Save failed: {err}"))));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn reset_defaults(&mut self, cx: &mut Context<Self>) {
        self.prefs = GpuiWorkspacePrefs::default();
        self.desktop = DesktopSettings::default();
        self.theme_mode = ThemeMode::System;
        self.accent = AccentPalette::Blue;
        self.apply_and_persist(false, cx);
    }

    fn toggle_row(
        &self,
        id: &'static str,
        title: &'static str,
        desc: &'static str,
        checked: bool,
        on_toggle: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let theme = self.theme;
        h_flex()
            .id(id)
            .p(px(10.0))
            .justify_between()
            .gap(px(12.0))
            .rounded(theme.r_sm())
            .bg(theme.bg_elevated)
            .border_1()
            .border_color(theme.border_subtle)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                on_toggle(this, cx);
                this.apply_and_persist(false, cx);
            }))
            .child(
                v_flex()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(title),
                    )
                    .child(div().text_xs().text_color(theme.text_muted).child(desc)),
            )
            .child(toggle_switch(format!("{id}-sw"), checked, &theme))
    }

    fn render_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let mut col = v_flex().p(px(18.0)).gap(px(14.0));

        match self.section {
            SettingsSection::Appearance => {
                // Theme Mode (Light / Dark / System)
                col = col
                    .child(
                        v_flex()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Theme Mode"),
                            )
                            .child(
                                h_flex().gap(px(6.0)).children(
                                    [ThemeMode::Light, ThemeMode::Dark, ThemeMode::System]
                                        .into_iter()
                                        .map(|m| {
                                            let active = self.theme_mode == m;
                                            div()
                                                .id(SharedString::from(format!(
                                                    "set-mode-{}",
                                                    m.key()
                                                )))
                                                .px(px(12.0))
                                                .py(px(6.0))
                                                .rounded(theme.r_sm())
                                                .text_xs()
                                                .cursor_pointer()
                                                .bg(if active {
                                                    theme.accent
                                                } else {
                                                    theme.bg_elevated
                                                })
                                                .text_color(if active {
                                                    rgb(0xffffff)
                                                } else {
                                                    theme.text_primary
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.theme_mode = m;
                                                    this.apply_and_persist(false, cx);
                                                }))
                                                .child(m.label())
                                        }),
                                ),
                            ),
                    )
                    // 14 UI Palettes
                    .child(
                        v_flex()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("UI Color Palette (14 Built-in v1 Palettes)"),
                            )
                            .child(
                                h_flex().gap(px(6.0)).flex_wrap().children(
                                    UiPalette::ALL.iter().copied().map(|p| {
                                        let active = UiPalette::from_key(&self.prefs.ui_palette) == p;
                                        div()
                                            .id(SharedString::from(format!("set-pal-{}", p.key())))
                                            .px(px(9.0))
                                            .py(px(4.0))
                                            .rounded(theme.r_sm())
                                            .text_xs()
                                            .cursor_pointer()
                                            .bg(if active {
                                                theme.bg_selected
                                            } else {
                                                theme.bg_elevated
                                            })
                                            .border_1()
                                            .border_color(if active {
                                                theme.accent
                                            } else {
                                                theme.border_subtle
                                            })
                                            .text_color(if active {
                                                theme.accent
                                            } else {
                                                theme.text_primary
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.prefs.ui_palette = p.key().to_string();
                                                this.apply_and_persist(false, cx);
                                            }))
                                            .child(p.label())
                                    }),
                                ),
                            ),
                    )
                    // 20 Editor Themes
                    .child(
                        v_flex()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("SQL Editor Color Theme (20 Themes)"),
                            )
                            .child(
                                h_flex().gap(px(5.0)).flex_wrap().children(
                                    EditorThemeId::ALL.iter().copied().map(|et| {
                                        let active =
                                            EditorThemeId::from_key(&self.prefs.editor_theme) == et;
                                        div()
                                            .id(SharedString::from(format!("set-et-{}", et.key())))
                                            .px(px(8.0))
                                            .py(px(3.0))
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
                                                this.prefs.editor_theme = et.key().to_string();
                                                this.apply_and_persist(false, cx);
                                            }))
                                            .child(et.label())
                                    }),
                                ),
                            ),
                    )
                    // Corner Style + Layout Mode + UI Scale
                    .child(
                        h_flex()
                            .gap(px(16.0))
                            .flex_wrap()
                            .child(
                                v_flex()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Corner Radius"),
                                    )
                                    .child(
                                        h_flex().gap(px(4.0)).children(
                                            [
                                                CornerStyle::None,
                                                CornerStyle::Small,
                                                CornerStyle::Large,
                                            ]
                                            .into_iter()
                                            .map(|c| {
                                                let active =
                                                    CornerStyle::from_key(&self.prefs.corner_style)
                                                        == c;
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "set-corner-{}",
                                                        c.key()
                                                    )))
                                                    .px(px(9.0))
                                                    .py(px(4.0))
                                                    .rounded(theme.r_sm())
                                                    .text_xs()
                                                    .cursor_pointer()
                                                    .bg(if active {
                                                        theme.accent
                                                    } else {
                                                        theme.bg_elevated
                                                    })
                                                    .text_color(if active {
                                                        rgb(0xffffff)
                                                    } else {
                                                        theme.text_primary
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.prefs.corner_style =
                                                            c.key().to_string();
                                                        this.apply_and_persist(false, cx);
                                                    }))
                                                    .child(c.label())
                                            }),
                                        ),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Layout Mode"),
                                    )
                                    .child(
                                        h_flex().gap(px(4.0)).children(
                                            [LayoutMode::Classic, LayoutMode::Separated]
                                                .into_iter()
                                                .map(|lm| {
                                                    let active =
                                                        LayoutMode::from_key(&self.prefs.layout_mode)
                                                            == lm;
                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "set-layout-{}",
                                                            lm.key()
                                                        )))
                                                        .px(px(9.0))
                                                        .py(px(4.0))
                                                        .rounded(theme.r_sm())
                                                        .text_xs()
                                                        .cursor_pointer()
                                                        .bg(if active {
                                                            theme.accent
                                                        } else {
                                                            theme.bg_elevated
                                                        })
                                                        .text_color(if active {
                                                            rgb(0xffffff)
                                                        } else {
                                                            theme.text_primary
                                                        })
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.prefs.layout_mode =
                                                                    lm.key().to_string();
                                                                this.prefs.floating_panels =
                                                                    lm == LayoutMode::Separated;
                                                                this.apply_and_persist(false, cx);
                                                            },
                                                        ))
                                                        .child(lm.label())
                                                }),
                                        ),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child(format!("UI Zoom ({}%)", self.prefs.ui_scale_pct)),
                                    )
                                    .child(
                                        h_flex().gap(px(4.0)).children(
                                            [85u16, 95, 100, 110, 125].into_iter().map(|pct| {
                                                let active = self.prefs.ui_scale_pct == pct;
                                                div()
                                                    .id(("set-scale", pct as usize))
                                                    .px(px(8.0))
                                                    .py(px(4.0))
                                                    .rounded(theme.r_sm())
                                                    .text_xs()
                                                    .cursor_pointer()
                                                    .bg(if active {
                                                        theme.accent
                                                    } else {
                                                        theme.bg_elevated
                                                    })
                                                    .text_color(if active {
                                                        rgb(0xffffff)
                                                    } else {
                                                        theme.text_primary
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.prefs.ui_scale_pct = pct;
                                                        this.apply_and_persist(false, cx);
                                                    }))
                                                    .child(format!("{pct}%"))
                                            }),
                                        ),
                                    ),
                            ),
                    );
            }
            SettingsSection::Editor => {
                col = col
                    .child(
                        h_flex()
                            .gap(px(12.0))
                            .child(
                                v_flex()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Font Size (px)"),
                                    )
                                    .child(h_flex().gap(px(4.0)).children(
                                        [11u16, 12, 13, 14, 15, 16, 18].into_iter().map(|sz| {
                                            let active = self.prefs.editor_font_size == sz;
                                            div()
                                                .id(("set-fsz", sz as usize))
                                                .px(px(8.0))
                                                .py(px(4.0))
                                                .rounded(theme.r_sm())
                                                .text_xs()
                                                .cursor_pointer()
                                                .bg(if active {
                                                    theme.accent
                                                } else {
                                                    theme.bg_elevated
                                                })
                                                .text_color(if active {
                                                    rgb(0xffffff)
                                                } else {
                                                    theme.text_primary
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.prefs.editor_font_size = sz;
                                                    this.apply_and_persist(false, cx);
                                                }))
                                                .child(format!("{sz}"))
                                        }),
                                    )),
                            )
                            .child(
                                v_flex()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Font Family"),
                                    )
                                    .child(h_flex().gap(px(4.0)).children(
                                        ["Menlo", "SF Mono", "JetBrains Mono", "Monaco"]
                                            .into_iter()
                                            .map(|fam| {
                                                let active = self.prefs.editor_font_family == fam;
                                                div()
                                                    .id(SharedString::from(format!("set-ff-{fam}")))
                                                    .px(px(8.0))
                                                    .py(px(4.0))
                                                    .rounded(theme.r_sm())
                                                    .text_xs()
                                                    .cursor_pointer()
                                                    .bg(if active {
                                                        theme.accent
                                                    } else {
                                                        theme.bg_elevated
                                                    })
                                                    .text_color(if active {
                                                        rgb(0xffffff)
                                                    } else {
                                                        theme.text_primary
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.prefs.editor_font_family =
                                                            fam.to_string();
                                                        this.apply_and_persist(false, cx);
                                                    }))
                                                    .child(fam)
                                            }),
                                    )),
                            ),
                    )
                    .child(self.toggle_row(
                        "set-line-nums",
                        "Show Line Numbers",
                        "Display line numbers and bookmark gutter in the SQL editor.",
                        self.prefs.show_line_numbers,
                        |s, _| s.prefs.show_line_numbers = !s.prefs.show_line_numbers,
                        cx,
                    ))
                    .child(self.toggle_row(
                        "set-word-wrap",
                        "Word Wrap",
                        "Wrap long SQL lines at the editor viewport edge.",
                        self.prefs.word_wrap,
                        |s, _| s.prefs.word_wrap = !s.prefs.word_wrap,
                        cx,
                    ))
                    .child(self.toggle_row(
                        "set-exec-cursor",
                        "Execute Statement at Cursor by Default",
                        "⌘↵ runs only the statement under the cursor (⌥X runs all).",
                        self.prefs.execute_at_cursor_default,
                        |s, _| s.prefs.execute_at_cursor_default = !s.prefs.execute_at_cursor_default,
                        cx,
                    ))
                    .child(self.toggle_row(
                        "set-auto-commit",
                        "Auto-Commit Mode (Tx:A)",
                        "Start new SQL query tabs in auto-commit mode instead of manual transactions.",
                        self.prefs.auto_commit,
                        |s, _| s.prefs.auto_commit = !s.prefs.auto_commit,
                        cx,
                    ));
            }
            SettingsSection::SqlFormatter => {
                let sample = if self.prefs.sql_uppercase_keywords {
                    "SELECT id, name\nFROM users\nWHERE plan = 'enterprise'\nORDER BY id DESC;"
                } else {
                    "select id, name\nfrom users\nwhere plan = 'enterprise'\norder by id desc;"
                };
                col = col
                    .child(self.toggle_row(
                        "set-fmt-upper",
                        "Uppercase SQL Keywords",
                        "Format SELECT, FROM, WHERE, JOIN in uppercase when formatting SQL (⇧⌘F).",
                        self.prefs.sql_uppercase_keywords,
                        |s, _| s.prefs.sql_uppercase_keywords = !s.prefs.sql_uppercase_keywords,
                        cx,
                    ))
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Indent Width:"),
                            )
                            .children([2u8, 4].into_iter().map(|n| {
                                let active = self.prefs.sql_indent_spaces == n;
                                div()
                                    .id(("set-indent", n as usize))
                                    .px(px(10.0))
                                    .py(px(4.0))
                                    .rounded(theme.r_sm())
                                    .text_xs()
                                    .cursor_pointer()
                                    .bg(if active {
                                        theme.accent
                                    } else {
                                        theme.bg_elevated
                                    })
                                    .text_color(if active {
                                        rgb(0xffffff)
                                    } else {
                                        theme.text_primary
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.prefs.sql_indent_spaces = n;
                                        this.apply_and_persist(false, cx);
                                    }))
                                    .child(format!("{n} spaces"))
                            })),
                    )
                    .child(
                        v_flex()
                            .p(px(10.0))
                            .gap(px(2.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_editor)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .font_family("Menlo")
                            .children(sample.lines().map(|l| {
                                let h = highlight_sql_line(l, &theme);
                                div()
                                    .text_xs()
                                    .child(StyledText::new(l.to_string()).with_highlights(h))
                            })),
                    );
            }
            SettingsSection::Navigation => {
                col = col
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Sidebar Activation:"),
                            )
                            .children(
                                [("single", "Single Click (V1 Default)"), ("double", "Double Click")]
                                    .into_iter()
                                    .map(|(k, lbl)| {
                                        let active = self.prefs.sidebar_activation == k;
                                        div()
                                            .id(SharedString::from(format!("set-act-{k}")))
                                            .px(px(10.0))
                                            .py(px(4.0))
                                            .rounded(theme.r_sm())
                                            .text_xs()
                                            .cursor_pointer()
                                            .bg(if active {
                                                theme.accent
                                            } else {
                                                theme.bg_elevated
                                            })
                                            .text_color(if active {
                                                rgb(0xffffff)
                                            } else {
                                                theme.text_secondary
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.prefs.sidebar_activation = k.to_string();
                                                this.prefs.double_click_opens_table = k == "double";
                                                this.apply_and_persist(false, cx);
                                            }))
                                            .child(lbl)
                                    }),
                            ),
                    )
                    .child(self.toggle_row(
                        "set-hover-sidebar",
                        "Hover-to-Reveal Collapsed Sidebar",
                        "Reveal the left explorer rail when hovering near the left window edge.",
                        self.prefs.sidebar_hover_reveal,
                        |s, _| s.prefs.sidebar_hover_reveal = !s.prefs.sidebar_hover_reveal,
                        cx,
                    ))
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Welcome Screen Mode:"),
                            )
                            .children(
                                [("workspace", "Workspace Dashboard"), ("intro", "Intro Hero")]
                                    .into_iter()
                                    .map(|(k, lbl)| {
                                        let active = self.prefs.welcome_page_mode == k;
                                        div()
                                            .id(SharedString::from(format!("set-wel-{k}")))
                                            .px(px(10.0))
                                            .py(px(4.0))
                                            .rounded(theme.r_sm())
                                            .text_xs()
                                            .cursor_pointer()
                                            .bg(if active {
                                                theme.accent
                                            } else {
                                                theme.bg_elevated
                                            })
                                            .text_color(if active {
                                                rgb(0xffffff)
                                            } else {
                                                theme.text_primary
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.prefs.welcome_page_mode = k.to_string();
                                                this.apply_and_persist(false, cx);
                                            }))
                                            .child(lbl)
                                    }),
                            ),
                    );
            }
            SettingsSection::Data => {
                col = col
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Default Page Size (Max Rows):"),
                            )
                            .children([100usize, 500, 1000, 5000, 10000].into_iter().map(|n| {
                                let active = self.prefs.default_max_rows == n;
                                div()
                                    .id(("set-maxrows", n))
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(theme.r_sm())
                                    .text_xs()
                                    .cursor_pointer()
                                    .bg(if active {
                                        theme.accent
                                    } else {
                                        theme.bg_elevated
                                    })
                                    .text_color(if active {
                                        rgb(0xffffff)
                                    } else {
                                        theme.text_primary
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.prefs.default_max_rows = n;
                                        this.apply_and_persist(false, cx);
                                    }))
                                    .child(format!("{n}"))
                            })),
                    )
                    .child(self.toggle_row(
                        "set-cell-colors",
                        "Data Grid Type Color Coding (9 SQL Types)",
                        "Color-code numbers, booleans, dates, UUIDs, JSON, binary, and NULL values.",
                        self.prefs.cell_color_coding,
                        |s, _| s.prefs.cell_color_coding = !s.prefs.cell_color_coding,
                        cx,
                    ))
                    .child(self.toggle_row(
                        "set-redis-safe",
                        "Block Dangerous Redis CLI Commands",
                        "Prevent FLUSHALL, FLUSHDB, SHUTDOWN, and CONFIG RESETSTAT in Redis CLI.",
                        self.prefs.block_dangerous_redis_commands,
                        |s, _| {
                            s.prefs.block_dangerous_redis_commands =
                                !s.prefs.block_dangerous_redis_commands
                        },
                        cx,
                    ))
                    .child(self.toggle_row(
                        "set-debug-log",
                        "Enable Debug Logging",
                        "Write verbose backend diagnostics to local DBX log files.",
                        self.desktop.debug_logging_enabled,
                        |s, _| s.desktop.debug_logging_enabled = !s.desktop.debug_logging_enabled,
                        cx,
                    ));
            }
            SettingsSection::DatabaseBackups => {
                col = col
                    .child(
                        div()
                            .p(px(12.0))
                            .rounded(theme.r_md())
                            .bg(theme.bg_elevated)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child(format!(
                                "Local backup storage directory: {}/backups\nUse the Transfer & Export tab to create full SQL, CSV, JSON, or Excel (.xlsx) backups.",
                                self.data_dir_display
                            )),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .child(
                                toolbar_button("set-exp-json", "Copy Settings JSON", &theme)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Ok(json) = serde_json::to_string_pretty(&this.prefs) {
                                            cx.write_to_clipboard(ClipboardItem::new_string(json));
                                            this.status = Some((
                                                true,
                                                SharedString::from("Copied settings JSON to clipboard"),
                                            ));
                                            cx.notify();
                                        }
                                    })),
                            ),
                    );
            }
            SettingsSection::Tunnels => {
                col = col.child(
                    div()
                        .p(px(12.0))
                        .rounded(theme.r_md())
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child("SSH Tunnel profiles are configured per-connection in the Connection Dialog → Transport (SSH) tab, supporting Password, Private Key, and SSH Agent authentication."),
                );
            }
            SettingsSection::Shortcuts => {
                let q = self.search_query.trim().to_ascii_lowercase();
                for (label, keys) in SHORTCUTS_LIST {
                    if !q.is_empty() && !label.to_ascii_lowercase().contains(&q) {
                        continue;
                    }
                    col = col.child(
                        h_flex()
                            .px(px(10.0))
                            .py(px(6.0))
                            .justify_between()
                            .rounded(theme.r_sm())
                            .bg(theme.bg_elevated)
                            .child(div().text_xs().text_color(theme.text_primary).child(*label))
                            .child(kbd_chip(*keys, &theme)),
                    );
                }
            }
            SettingsSection::Snippets => {
                col = col.child(
                    h_flex()
                        .p(px(8.0))
                        .gap(px(6.0))
                        .rounded(theme.r_sm())
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(div().w(px(120.0)).child(self.snip_label_input.clone()))
                        .child(div().w(px(90.0)).child(self.snip_trigger_input.clone()))
                        .child(div().flex_1().child(self.snip_body_input.clone()))
                        .child(
                            primary_button("snip-add", "+ Add", &theme).on_click(cx.listener(
                                |this, _, _, cx| {
                                    let label =
                                        this.snip_label_input.read(cx).value().trim().to_string();
                                    let trigger = this
                                        .snip_trigger_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .to_string();
                                    let body =
                                        this.snip_body_input.read(cx).value().trim().to_string();
                                    if !trigger.is_empty() && !body.is_empty() {
                                        this.prefs.custom_snippets.push(SqlSnippet {
                                            id: uuid::Uuid::new_v4().to_string(),
                                            label: if label.is_empty() {
                                                trigger.clone()
                                            } else {
                                                label
                                            },
                                            trigger,
                                            body,
                                            description: String::new(),
                                        });
                                        this.snip_label_input
                                            .update(cx, |f, cx| f.set_value("", cx));
                                        this.snip_trigger_input
                                            .update(cx, |f, cx| f.set_value("", cx));
                                        this.snip_body_input
                                            .update(cx, |f, cx| f.set_value("", cx));
                                        this.apply_and_persist(false, cx);
                                    }
                                },
                            )),
                        ),
                );
                for (i, snip) in self.prefs.custom_snippets.iter().enumerate() {
                    let id = snip.id.clone();
                    col = col.child(
                        h_flex()
                            .id(("custom-snip", i))
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_elevated)
                            .child(badge(snip.trigger.clone(), &theme))
                            .child(
                                div()
                                    .flex_1()
                                    .font_family("Menlo")
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(snip.body.clone()),
                            )
                            .child(danger_button(("snip-del", i), "Delete", &theme).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.prefs.custom_snippets.retain(|s| s.id != id);
                                    this.apply_and_persist(false, cx);
                                }),
                            )),
                    );
                }
                for (name, trig, body) in BUILTIN_SNIPPETS {
                    col = col.child(
                        h_flex()
                            .px(px(10.0))
                            .py(px(5.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_surface)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .child(badge(*trig, &theme))
                            .child(
                                div()
                                    .w(px(120.0))
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .child(*name),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .font_family("Menlo")
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .truncate()
                                    .child(*body),
                            ),
                    );
                }
            }
            SettingsSection::About => {
                col = col.child(
                    v_flex()
                        .p(px(16.0))
                        .gap(px(8.0))
                        .rounded(theme.r_md())
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(
                            div()
                                .text_base()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme.text_primary)
                                .child(format!("DBX v{} (Local-Only Native GPUI)", env!("CARGO_PKG_VERSION"))),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child("100% local macOS desktop client powered directly by pure-Rust dbx-core, dbx-data, and dbx-admin with zero telemetry, zero cloud sync, and zero IPC overhead."),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family("Menlo")
                                .text_color(theme.text_muted)
                                .child(format!("Data directory: {}", self.data_dir_display)),
                        ),
                );
            }
        }
        col
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let q = self.search_query.trim().to_ascii_lowercase();

        let mut rail = v_flex()
            .w(px(196.0))
            .h_full()
            .p(px(8.0))
            .gap(px(2.0))
            .bg(theme.bg_sidebar)
            .border_r_1()
            .border_color(theme.border)
            .child(div().mb(px(6.0)).child(self.search_input.clone()));

        for &(sec, label) in ALL_SECTIONS {
            if !q.is_empty() && !label.to_ascii_lowercase().contains(&q) && sec != self.section {
                continue;
            }
            let active = self.section == sec;
            rail = rail.child(
                div()
                    .id(SharedString::from(format!("set-nav-{label}")))
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(theme.r_sm())
                    .text_xs()
                    .font_weight(if active {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .cursor_pointer()
                    .bg(if active {
                        theme.bg_selected
                    } else {
                        theme.bg_sidebar
                    })
                    .text_color(if active {
                        theme.accent
                    } else {
                        theme.text_primary
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.section = sec;
                        cx.notify();
                    }))
                    .child(label),
            );
        }

        let header = h_flex()
            .h(px(40.0))
            .px(px(14.0))
            .justify_between()
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap(px(8.0))
                    .child(icon(DbxIcon::Settings, 14.0, theme.accent))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme.text_primary)
                            .child("Settings"),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(8.0))
                    .when_some(self.status.clone(), |el, (ok, msg)| {
                        el.child(
                            div()
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded(theme.r_sm())
                                .bg(if ok {
                                    theme.success_bg
                                } else {
                                    theme.danger_bg
                                })
                                .text_xs()
                                .text_color(if ok { theme.success } else { theme.danger })
                                .child(msg),
                        )
                    })
                    .child(
                        toolbar_button("settings-reset", "Reset Defaults", &theme)
                            .on_click(cx.listener(|this, _, _, cx| this.reset_defaults(cx))),
                    )
                    .child(
                        primary_button("settings-done", "Done", &theme).on_click(cx.listener(
                            |this, _, _, cx| this.apply_and_persist(true, cx),
                        )),
                    ),
            );

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(header)
            .child(
                h_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .items_stretch()
                    .child(rail)
                    .child(
                        div()
                            .id("settings-content-scroll")
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .child(self.render_section(cx)),
                    ),
            )
    }
}
