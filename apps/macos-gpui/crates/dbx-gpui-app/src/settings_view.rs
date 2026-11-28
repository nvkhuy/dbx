use dbx_core::storage::DesktopSettings;
use dbx_gpui_ui::{
    AccentPalette, DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, ThemeMode, badge, h_flex,
    highlight_sql_line, icon, primary_button, toolbar_button, v_flex,
};
use gpui::{
    ClipboardItem, Context, Entity, EventEmitter, SharedString, StyledText, Subscription, Window,
    div, prelude::*, px, rgb,
};
use gpui_tokio::Tokio;

use crate::core_bridge::{
    DbxCoreGlobal, GpuiWorkspacePrefs, load_settings_bundle, save_gpui_prefs, save_settings_bundle,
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
    ("sel", "sel", "SELECT * FROM ${1:table} LIMIT 100;"),
    ("insert into", "ins", "INSERT INTO ${1:table} (${2:columns}) VALUES (${3:values});"),
    ("update set", "upd", "UPDATE ${1:table} SET ${2:column} = ${3:value} WHERE ${4:condition};"),
    ("common table expression", "cte", "WITH ${1:name} AS (SELECT ${2:columns} FROM ${3:table}) SELECT * FROM ${1:name};"),
    ("alter table add", "alt", "ALTER TABLE ${1:table} ADD COLUMN ${2:column} ${3:type};"),
    ("case when", "case", "CASE WHEN ${1:condition} THEN ${2:value} ELSE ${3:default} END"),
    ("create table", "crt", "CREATE TABLE ${1:table} (id BIGINT PRIMARY KEY, created_at TIMESTAMPTZ DEFAULT NOW());"),
    ("delete where", "del", "DELETE FROM ${1:table} WHERE ${2:condition};"),
    ("not exists", "nex", "WHERE NOT EXISTS (SELECT 1 FROM ${1:table} WHERE ${2:condition})"),
];

const SHORTCUTS_LIST: &[(&str, &str)] = &[
    ("Execute statement at cursor", "⌘ ↵"),
    ("Execute full SQL script", "⇧ ⌘ ↵"),
    ("Quick Open palette", "⌘ K"),
    ("New Database Connection", "⌘ N"),
    ("New SQL Query tab", "⌘ T"),
    ("Open Settings", "⌘ ,"),
    ("Toggle Left Sidebar", "⌘ B"),
    ("Toggle History & Saved SQL Dock", "⇧ ⌘ H"),
    ("Toggle Dark / Light Theme", "⇧ ⌘ L"),
    ("Find in SQL Editor", "⌘ F"),
    ("Format SQL", "⇧ ⌘ F"),
    ("Schema Autocomplete", "⌃ Space"),
    ("Undo / Redo", "⌘ Z / ⇧ ⌘ Z"),
    ("Save SQL Snippet", "⌘ S"),
    ("Edit Grid Cell", "Double-Click / ↵"),
];

/// Full 10-Section Native GPUI Settings System matching DBX main (`EditorSettingsPage`).
pub struct SettingsView {
    theme: DbxTheme,
    theme_mode: ThemeMode,
    accent: AccentPalette,
    section: SettingsSection,
    desktop: DesktopSettings,
    prefs: GpuiWorkspacePrefs,
    data_dir_display: SharedString,

    search_input: Entity<TextFieldView>,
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
            cx.new(|cx| TextFieldView::new("settings-search", "Search settings", theme, cx));
        let _search_sub = cx.subscribe(&search_input, |this, _f, ev: &TextFieldEvent, cx| {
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
        self.search_input.update(cx, |i, cx| i.set_theme(theme, cx));
        cx.notify();
    }

    fn apply_and_persist(&mut self, close_after: bool, cx: &mut Context<Self>) {
        let global = cx.global::<DbxCoreGlobal>();
        let state = global.state.clone();
        let data_dir = global.data_dir.clone();
        let desktop = self.desktop.clone();
        self.prefs.accent_palette = self.accent.key().to_string();
        let prefs = self.prefs.clone();
        let mode_str = match self.theme_mode {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        }
        .to_string();
        let mode = self.theme_mode;
        let accent = self.accent;

        self.saving = true;
        self.status = None;
        cx.notify();

        let _ = save_gpui_prefs(&data_dir, &prefs);
        let task = Tokio::spawn(cx, async move {
            save_settings_bundle(&state, &desktop, &mode_str).await
        });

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
        self.theme_mode = ThemeMode::Light;
        self.accent = AccentPalette::Blue;
        self.apply_and_persist(false, cx);
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let needle = self.search_query.trim().to_ascii_lowercase();

        let seg_btn = |id: &'static str, label: &'static str, selected: bool| {
            div()
                .id(id)
                .px(px(11.0))
                .py(px(5.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .bg(if selected {
                    theme.bg_selected
                } else {
                    theme.bg_surface
                })
                .border_1()
                .border_color(if selected {
                    theme.accent
                } else {
                    theme.border
                })
                .text_xs()
                .font_weight(if selected {
                    gpui::FontWeight::SEMIBOLD
                } else {
                    gpui::FontWeight::NORMAL
                })
                .text_color(if selected {
                    theme.accent
                } else {
                    theme.text_primary
                })
                .whitespace_nowrap()
                .child(label)
        };

        let toggle_row = |id: &'static str, title: &'static str, desc: &'static str, on: bool| {
            h_flex()
                .id(id)
                .justify_between()
                .py(px(8.0))
                .cursor_pointer()
                .border_b_1()
                .border_color(theme.border_subtle)
                .child(
                    v_flex()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .child(title),
                        )
                        .child(div().text_xs().text_color(theme.text_muted).child(desc)),
                )
                .child(
                    div()
                        .w(px(36.0))
                        .h(px(20.0))
                        .p(px(2.0))
                        .rounded(px(10.0))
                        .flex()
                        .items_center()
                        .when(on, |el| el.justify_end().bg(theme.accent))
                        .when(!on, |el| el.justify_start().bg(theme.border))
                        .child(div().size(px(16.0)).rounded(px(8.0)).bg(rgb(0xffffff))),
                )
        };

        // Left Navigation Menu (all 10 DBX main sections!)
        let mut nav_col = v_flex()
            .w(px(185.0))
            .h_full()
            .p(px(10.0))
            .gap(px(2.0))
            .bg(theme.bg_surface)
            .border_r_1()
            .border_color(theme.border_subtle);

        for (idx, &(sec, label)) in ALL_SECTIONS.iter().enumerate() {
            let active = self.section == sec;
            nav_col = nav_col.child(
                div()
                    .id(("set-nav", idx))
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if active {
                        theme.accent
                    } else {
                        theme.bg_surface
                    })
                    .hover(move |s| s.bg(if active { theme.accent } else { theme.bg_hover }))
                    .text_xs()
                    .font_weight(if active {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(if active {
                        rgb(0xffffff)
                    } else {
                        theme.text_primary
                    })
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.section = sec;
                        cx.notify();
                    }))
                    .child(label),
            );
        }

        // Right Section Body
        let body: gpui::AnyElement = match self.section {
            SettingsSection::Appearance => {
                let accents = [
                    AccentPalette::Blue,
                    AccentPalette::Violet,
                    AccentPalette::Emerald,
                    AccentPalette::Amber,
                    AccentPalette::Rose,
                    AccentPalette::Neutral,
                ];
                let mut swatches = h_flex().gap(px(8.0));
                for (idx, pal) in accents.into_iter().enumerate() {
                    let sel = self.accent == pal;
                    swatches = swatches.child(
                        div()
                            .id(("set-accent", idx))
                            .size(px(22.0))
                            .rounded(px(11.0))
                            .cursor_pointer()
                            .bg(pal.swatch_rgb())
                            .border_2()
                            .border_color(if sel {
                                theme.text_primary
                            } else {
                                theme.bg_surface
                            })
                            .on_click(cx.listener(move |this, _ev, _window, cx| {
                                this.accent = pal;
                                this.apply_and_persist(false, cx);
                            })),
                    );
                }

                v_flex()
                    .gap(px(16.0))
                    .child(
                        h_flex()
                            .gap(px(24.0))
                            .items_start()
                            .child(
                                v_flex()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Language / 语言"),
                                    )
                                    .child(
                                        h_flex()
                                            .gap(px(6.0))
                                            .child(
                                                seg_btn("lang-en", "English", self.prefs.language == "English")
                                                    .on_click(cx.listener(|this, _ev, _w, cx| {
                                                        this.prefs.language = "English".to_string();
                                                        cx.notify();
                                                    })),
                                            )
                                            .child(
                                                seg_btn("lang-zh", "简体中文", self.prefs.language != "English")
                                                    .on_click(cx.listener(|this, _ev, _w, cx| {
                                                        this.prefs.language = "简体中文".to_string();
                                                        cx.notify();
                                                    })),
                                            ),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Color Theme"),
                                    )
                                    .child(swatches),
                            )
                            .child(
                                v_flex()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("UI Scale"),
                                    )
                                    .child(
                                        h_flex()
                                            .gap(px(4.0))
                                            .child(seg_btn("scale-90", "90%", self.prefs.ui_scale_pct == 90).on_click(cx.listener(|this, _e, _w, cx| { this.prefs.ui_scale_pct = 90; cx.notify(); })))
                                            .child(seg_btn("scale-100", "100%", self.prefs.ui_scale_pct == 100).on_click(cx.listener(|this, _e, _w, cx| { this.prefs.ui_scale_pct = 100; cx.notify(); })))
                                            .child(seg_btn("scale-110", "110%", self.prefs.ui_scale_pct == 110).on_click(cx.listener(|this, _e, _w, cx| { this.prefs.ui_scale_pct = 110; cx.notify(); }))),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(24.0))
                            .child(
                                v_flex()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Appearance"),
                                    )
                                    .child(
                                        h_flex()
                                            .gap(px(6.0))
                                            .child(
                                                seg_btn("app-light", "Light", self.theme_mode == ThemeMode::Light)
                                                    .on_click(cx.listener(|this, _ev, _w, cx| {
                                                        this.theme_mode = ThemeMode::Light;
                                                        this.apply_and_persist(false, cx);
                                                    })),
                                            )
                                            .child(
                                                seg_btn("app-dark", "Dark", self.theme_mode == ThemeMode::Dark)
                                                    .on_click(cx.listener(|this, _ev, _w, cx| {
                                                        this.theme_mode = ThemeMode::Dark;
                                                        this.apply_and_persist(false, cx);
                                                    })),
                                            ),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Corner Style"),
                                    )
                                    .child(
                                        h_flex()
                                            .gap(px(6.0))
                                            .child(seg_btn("corner-sq", "Square", self.prefs.corner_style == "square").on_click(cx.listener(|this, _e, _w, cx| { this.prefs.corner_style = "square".to_string(); cx.notify(); })))
                                            .child(seg_btn("corner-sm", "Small", self.prefs.corner_style == "small").on_click(cx.listener(|this, _e, _w, cx| { this.prefs.corner_style = "small".to_string(); cx.notify(); })))
                                            .child(seg_btn("corner-lg", "Large", self.prefs.corner_style == "large").on_click(cx.listener(|this, _e, _w, cx| { this.prefs.corner_style = "large".to_string(); cx.notify(); }))),
                                    ),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Interface Layout"),
                            )
                            .child(
                                h_flex()
                                    .gap(px(10.0))
                                    .child(
                                        v_flex()
                                            .id("layout-modern")
                                            .flex_1()
                                            .p(px(12.0))
                                            .gap(px(3.0))
                                            .rounded(px(8.0))
                                            .cursor_pointer()
                                            .bg(if self.prefs.floating_panels {
                                                theme.bg_selected
                                            } else {
                                                theme.bg_surface
                                            })
                                            .border_1()
                                            .border_color(if self.prefs.floating_panels {
                                                theme.accent
                                            } else {
                                                theme.border
                                            })
                                            .on_click(cx.listener(|this, _e, _w, cx| {
                                                this.prefs.floating_panels = true;
                                                this.apply_and_persist(false, cx);
                                            }))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(theme.text_primary)
                                                    .child("Modern separated"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_muted)
                                                    .child("Floating panel cards with gutter spacing."),
                                            ),
                                    )
                                    .child(
                                        v_flex()
                                            .id("layout-classic")
                                            .flex_1()
                                            .p(px(12.0))
                                            .gap(px(3.0))
                                            .rounded(px(8.0))
                                            .cursor_pointer()
                                            .bg(if !self.prefs.floating_panels {
                                                theme.bg_selected
                                            } else {
                                                theme.bg_surface
                                            })
                                            .border_1()
                                            .border_color(if !self.prefs.floating_panels {
                                                theme.accent
                                            } else {
                                                theme.border
                                            })
                                            .on_click(cx.listener(|this, _e, _w, cx| {
                                                this.prefs.floating_panels = false;
                                                this.apply_and_persist(false, cx);
                                            }))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(theme.text_primary)
                                                    .child("Classic compact"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_muted)
                                                    .child("Clean full-bleed docked layout with hairline borders."),
                                            ),
                                    ),
                            ),
                    )
                    .into_any_element()
            }

            SettingsSection::Editor => {
                let sample_lines = [
                    "SELECT u.id, u.name, COUNT(o.id) AS total_orders",
                    "FROM users u",
                    "LEFT JOIN orders o ON o.user_id = u.id",
                    "WHERE o.total_cents > 2500",
                    "ORDER BY u.id LIMIT 50;",
                ];
                let mut preview = v_flex()
                    .p(px(12.0))
                    .gap(px(3.0))
                    .rounded(px(6.0))
                    .bg(theme.bg_header)
                    .border_1()
                    .border_color(theme.border)
                    .font_family("Menlo");
                for (i, line) in sample_lines.iter().enumerate() {
                    let hl = highlight_sql_line(line, &theme);
                    preview = preview.child(
                        h_flex()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(18.0))
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(format!("{}", i + 1)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .child(StyledText::new(SharedString::from(*line)).with_highlights(hl)),
                            ),
                    );
                }

                v_flex()
                    .gap(px(14.0))
                    .child(preview)
                    .child(
                        h_flex()
                            .gap(px(16.0))
                            .child(
                                v_flex()
                                    .gap(px(6.0))
                                    .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_primary).child("Font Size"))
                                    .child(
                                        h_flex()
                                            .gap(px(4.0))
                                            .child(seg_btn("fs-12", "12 px", self.prefs.editor_font_size == 12).on_click(cx.listener(|this, _e, _w, cx| { this.prefs.editor_font_size = 12; cx.notify(); })))
                                            .child(seg_btn("fs-13", "13 px", self.prefs.editor_font_size == 13).on_click(cx.listener(|this, _e, _w, cx| { this.prefs.editor_font_size = 13; cx.notify(); })))
                                            .child(seg_btn("fs-14", "14 px", self.prefs.editor_font_size == 14).on_click(cx.listener(|this, _e, _w, cx| { this.prefs.editor_font_size = 14; cx.notify(); })))
                                            .child(seg_btn("fs-15", "15 px", self.prefs.editor_font_size == 15).on_click(cx.listener(|this, _e, _w, cx| { this.prefs.editor_font_size = 15; cx.notify(); }))),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .gap(px(6.0))
                                    .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_primary).child("Execute Mode"))
                                    .child(
                                        h_flex()
                                            .gap(px(4.0))
                                            .child(seg_btn("exec-cur", "Execute statement at cursor", self.prefs.execute_at_cursor_default).on_click(cx.listener(|this, _e, _w, cx| { this.prefs.execute_at_cursor_default = true; cx.notify(); })))
                                            .child(seg_btn("exec-all", "Execute all", !self.prefs.execute_at_cursor_default).on_click(cx.listener(|this, _e, _w, cx| { this.prefs.execute_at_cursor_default = false; cx.notify(); }))),
                                    ),
                            ),
                    )
                    .child(
                        toggle_row(
                            "ed-line-nums",
                            "Show line numbers",
                            "Display line gutter in SQL editor",
                            self.prefs.show_line_numbers,
                        )
                        .on_click(cx.listener(|this, _e, _w, cx| {
                            this.prefs.show_line_numbers = !this.prefs.show_line_numbers;
                            cx.notify();
                        })),
                    )
                    .child(
                        toggle_row(
                            "ed-autocommit",
                            "Auto commit transactions",
                            "Commit statements immediately upon execution",
                            self.prefs.auto_commit,
                        )
                        .on_click(cx.listener(|this, _e, _w, cx| {
                            this.prefs.auto_commit = !this.prefs.auto_commit;
                            cx.notify();
                        })),
                    )
                    .into_any_element()
            }

            SettingsSection::SqlFormatter => v_flex()
                .gap(px(14.0))
                .child(
                    v_flex()
                        .gap(px(6.0))
                        .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_primary).child("Keyword Case"))
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .child(seg_btn("fmt-upper", "UPPERCASE (SELECT)", self.prefs.sql_uppercase_keywords).on_click(cx.listener(|this, _e, _w, cx| { this.prefs.sql_uppercase_keywords = true; cx.notify(); })))
                                .child(seg_btn("fmt-lower", "lowercase (select)", !self.prefs.sql_uppercase_keywords).on_click(cx.listener(|this, _e, _w, cx| { this.prefs.sql_uppercase_keywords = false; cx.notify(); }))),
                        ),
                )
                .child(
                    v_flex()
                        .gap(px(6.0))
                        .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_primary).child("Indent Width"))
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .child(seg_btn("fmt-ind-2", "2 spaces", self.prefs.sql_indent_spaces == 2).on_click(cx.listener(|this, _e, _w, cx| { this.prefs.sql_indent_spaces = 2; cx.notify(); })))
                                .child(seg_btn("fmt-ind-4", "4 spaces", self.prefs.sql_indent_spaces == 4).on_click(cx.listener(|this, _e, _w, cx| { this.prefs.sql_indent_spaces = 4; cx.notify(); }))),
                        ),
                )
                .into_any_element(),

            SettingsSection::Navigation => v_flex()
                .gap(px(12.0))
                .child(
                    toggle_row(
                        "nav-dblclick",
                        "Double-click table opens Table Data tab",
                        "Open a dedicated full-height table data view when clicking tables in the sidebar",
                        self.prefs.double_click_opens_table,
                    )
                    .on_click(cx.listener(|this, _e, _w, cx| {
                        this.prefs.double_click_opens_table = !this.prefs.double_click_opens_table;
                        cx.notify();
                    })),
                )
                .child(
                    toggle_row(
                        "nav-welcome",
                        "Show Welcome Dashboard on startup",
                        "Open the DBX Workspace dashboard instead of an empty query tab",
                        self.prefs.show_welcome_on_start,
                    )
                    .on_click(cx.listener(|this, _e, _w, cx| {
                        this.prefs.show_welcome_on_start = !this.prefs.show_welcome_on_start;
                        cx.notify();
                    })),
                )
                .into_any_element(),

            SettingsSection::Data => {
                let limits = [100usize, 500, 1000, 5000, 10_000];
                let mut lim_row = h_flex().gap(px(6.0));
                for (idx, lim) in limits.into_iter().enumerate() {
                    let sel = self.prefs.default_max_rows == lim;
                    lim_row = lim_row.child(
                        div()
                            .id(("data-lim", idx))
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .bg(if sel { theme.bg_selected } else { theme.bg_surface })
                            .border_1()
                            .border_color(if sel { theme.accent } else { theme.border })
                            .text_xs()
                            .text_color(if sel { theme.accent } else { theme.text_primary })
                            .on_click(cx.listener(move |this, _e, _w, cx| {
                                this.prefs.default_max_rows = lim;
                                cx.notify();
                            }))
                            .child(format!("{lim}")),
                    );
                }
                v_flex()
                    .gap(px(16.0))
                    .child(
                        v_flex()
                            .gap(px(6.0))
                            .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_primary).child("Default fetch limit"))
                            .child(div().text_xs().text_color(theme.text_muted).child("Maximum rows fetched per table preview or SQL query execution."))
                            .child(lim_row),
                    )
                    .child(
                        toggle_row(
                            "data-color-code",
                            "Cell color coding",
                            "Highlight NULL, modified, and numeric cells distinctly in the Data Grid",
                            self.prefs.cell_color_coding,
                        )
                        .on_click(cx.listener(|this, _e, _w, cx| {
                            this.prefs.cell_color_coding = !this.prefs.cell_color_coding;
                            cx.notify();
                        })),
                    )
                    .into_any_element()
            }

            SettingsSection::DatabaseBackups => v_flex()
                .gap(px(12.0))
                .child(
                    v_flex()
                        .p(px(14.0))
                        .gap(px(6.0))
                        .rounded(px(8.0))
                        .bg(theme.bg_header)
                        .border_1()
                        .border_color(theme.border)
                        .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_primary).child("Backup & Metadata Cache Storage"))
                        .child(div().text_xs().text_color(theme.text_muted).child("Metadata cache memory budget (persisted in dbx.db DesktopSettings):"))
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .pt(px(4.0))
                                .child(seg_btn("cache-32", "32 MB", self.desktop.metadata_cache_max_memory_mb == 32).on_click(cx.listener(|this, _e, _w, cx| { this.desktop.metadata_cache_max_memory_mb = 32; cx.notify(); })))
                                .child(seg_btn("cache-64", "64 MB", self.desktop.metadata_cache_max_memory_mb == 64).on_click(cx.listener(|this, _e, _w, cx| { this.desktop.metadata_cache_max_memory_mb = 64; cx.notify(); })))
                                .child(seg_btn("cache-128", "128 MB", self.desktop.metadata_cache_max_memory_mb == 128).on_click(cx.listener(|this, _e, _w, cx| { this.desktop.metadata_cache_max_memory_mb = 128; cx.notify(); })))
                                .child(seg_btn("cache-256", "256 MB", self.desktop.metadata_cache_max_memory_mb == 256).on_click(cx.listener(|this, _e, _w, cx| { this.desktop.metadata_cache_max_memory_mb = 256; cx.notify(); }))),
                        ),
                )
                .into_any_element(),

            SettingsSection::Tunnels => v_flex()
                .gap(px(10.0))
                .child(
                    div()
                        .p(px(14.0))
                        .rounded(px(8.0))
                        .bg(theme.bg_header)
                        .border_1()
                        .border_color(theme.border)
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child("SSH Bastion Tunnels are configured per connection in the Connection Dialog → SSH Tunnel tab (Password, Private Key, or SSH Agent) using DBX's native Rust SSH transport layer."),
                )
                .into_any_element(),

            SettingsSection::Shortcuts => {
                let mut rows = v_flex().gap(px(2.0));
                for &(action, keys) in SHORTCUTS_LIST {
                    if !needle.is_empty() && !action.to_ascii_lowercase().contains(&needle) {
                        continue;
                    }
                    rows = rows.child(
                        h_flex()
                            .justify_between()
                            .py(px(7.0))
                            .px(px(6.0))
                            .border_b_1()
                            .border_color(theme.border_subtle)
                            .child(div().text_xs().text_color(theme.text_primary).child(action))
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_header)
                                    .border_1()
                                    .border_color(theme.border)
                                    .text_xs()
                                    .font_family("Menlo")
                                    .text_color(theme.text_secondary)
                                    .child(keys),
                            ),
                    );
                }
                rows.into_any_element()
            }

            SettingsSection::Snippets => {
                let mut tbl = v_flex()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(12.0))
                            .bg(theme.bg_header)
                            .border_b_1()
                            .border_color(theme.border)
                            .child(div().w(px(150.0)).text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_secondary).child("Label"))
                            .child(div().w(px(70.0)).text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_secondary).child("Prefix"))
                            .child(div().flex_1().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_secondary).child("SQL Body")),
                    );

                for &(label, prefix, sql_body) in BUILTIN_SNIPPETS {
                    if !needle.is_empty()
                        && !label.to_ascii_lowercase().contains(&needle)
                        && !sql_body.to_ascii_lowercase().contains(&needle)
                    {
                        continue;
                    }
                    tbl = tbl.child(
                        h_flex()
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(12.0))
                            .border_b_1()
                            .border_color(theme.border_subtle)
                            .child(div().w(px(150.0)).text_xs().text_color(theme.text_primary).child(label))
                            .child(div().w(px(70.0)).child(badge(prefix, &theme)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .text_xs()
                                    .font_family("Menlo")
                                    .text_color(theme.text_secondary)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(sql_body),
                            ),
                    );
                }
                tbl.into_any_element()
            }

            SettingsSection::About => {
                let support_info = format!(
                    "DBX Native Rust + GPUI\nVersion: {}\nArch: {}\nOS: macOS\nData Dir: {}",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::ARCH,
                    self.data_dir_display
                );
                v_flex()
                    .gap(px(14.0))
                    .child(
                        v_flex()
                            .p(px(14.0))
                            .gap(px(10.0))
                            .rounded(px(8.0))
                            .bg(theme.bg_header)
                            .border_1()
                            .border_color(theme.border)
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(div().text_xs().font_weight(gpui::FontWeight::BOLD).text_color(theme.text_primary).child("Support Information"))
                                    .child(
                                        toolbar_button("copy-support-info", "Copy support info", &theme)
                                            .on_click(cx.listener(move |this, _e, _w, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(support_info.clone()));
                                                this.status = Some((true, SharedString::from("Copied support info")));
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap(px(28.0))
                                    .child(
                                        v_flex()
                                            .child(div().text_xs().text_color(theme.text_muted).child("Version"))
                                            .child(div().text_xs().font_family("Menlo").text_color(theme.text_primary).child(env!("CARGO_PKG_VERSION"))),
                                    )
                                    .child(
                                        v_flex()
                                            .child(div().text_xs().text_color(theme.text_muted).child("Architecture"))
                                            .child(div().text_xs().font_family("Menlo").text_color(theme.text_primary).child(std::env::consts::ARCH)),
                                    )
                                    .child(
                                        v_flex()
                                            .child(div().text_xs().text_color(theme.text_muted).child("Renderer"))
                                            .child(div().text_xs().font_family("Menlo").text_color(theme.text_primary).child("Rust + GPUI Metal")),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .child(div().text_xs().text_color(theme.text_muted).child("Data Directory"))
                                    .child(div().text_xs().font_family("Menlo").text_color(theme.text_primary).child(self.data_dir_display.clone())),
                            ),
                    )
                    .child(
                        toggle_row(
                            "about-debug-logs",
                            "Enable debug logs",
                            "Record detailed local diagnostic logs in dbx-core",
                            self.desktop.debug_logging_enabled,
                        )
                        .on_click(cx.listener(|this, _e, _w, cx| {
                            this.desktop.debug_logging_enabled = !this.desktop.debug_logging_enabled;
                            cx.notify();
                        })),
                    )
                    .into_any_element()
            }
        };

        // Exact Video 1 Settings Shell: Top title + Search settings | Left 10-item nav + Scrollable Body | Bottom Reset Defaults / Close / Apply / Apply and Close
        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(
                h_flex()
                    .h(px(46.0))
                    .px(px(16.0))
                    .gap(px(14.0))
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .child(
                        h_flex()
                            .w(px(170.0))
                            .gap(px(7.0))
                            .child(icon(DbxIcon::Settings, 15.0, theme.text_primary))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Settings"),
                            ),
                    )
                    .child(div().flex_1().max_w(px(540.0)).child(self.search_input.clone()))
                    .when_some(self.status.clone(), |el, (ok, msg)| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(if ok { theme.success } else { theme.danger })
                                .child(msg),
                        )
                    }),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .items_stretch()
                    .child(nav_col)
                    .child(
                        div()
                            .id("settings-body-scroll")
                            .flex_1()
                            .min_h(px(0.0))
                            .h_full()
                            .overflow_y_scroll()
                            .p(px(22.0))
                            .child(v_flex().max_w(px(760.0)).child(body)),
                    ),
            )
            .child(
                h_flex()
                    .h(px(46.0))
                    .px(px(16.0))
                    .justify_between()
                    .border_t_1()
                    .border_color(theme.border)
                    .bg(theme.bg_surface)
                    .child(
                        toolbar_button("settings-reset", "Reset Defaults", &theme).on_click(
                            cx.listener(|this, _e, _w, cx| {
                                this.reset_defaults(cx);
                            }),
                        ),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .child(
                                toolbar_button("settings-close", "Close", &theme).on_click(
                                    cx.listener(|_this, _e, _w, cx| {
                                        cx.emit(SettingsEvent::Close);
                                    }),
                                ),
                            )
                            .child(
                                toolbar_button(
                                    "settings-apply",
                                    if self.saving { "Applying..." } else { "Apply" },
                                    &theme,
                                )
                                .on_click(cx.listener(|this, _e, _w, cx| {
                                    this.apply_and_persist(false, cx);
                                })),
                            )
                            .child(
                                primary_button("settings-apply-close", "Apply and Close", &theme)
                                    .on_click(cx.listener(|this, _e, _w, cx| {
                                        this.apply_and_persist(true, cx);
                                    })),
                            ),
                    ),
            )
    }
}
